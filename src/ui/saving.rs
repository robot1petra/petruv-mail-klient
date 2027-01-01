//! Editor-local opt-in. A late timer, consent or write must never follow a
//! replacement draft. A read-only session never obtains write access on startup.
use super::*;
use crate::graph::drafts::{self, Failure, Version, Writer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(1);
fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub enum Job {
    Enable(u64, u64),
    Authorized(u64, Result<Arc<Writer>, Failure>),
    Due(u64),
    Done(
        u64,
        u64,
        Result<Version, Failure>,
        Option<Arc<drafts::Resume>>,
    ),
}

#[derive(Default)]
pub(super) struct State {
    revision: u64,
    operation: u64,
    deadline: u64,
    timer: Option<ComponentTimer>,
    task: Option<ComponentTask>,
    enabled: bool,
    version: Option<Version>,
    error: Option<Failure>,
    pub(super) comparison: Option<Rc<Item>>,
}

impl State {
    pub(super) fn resumed(version: Version) -> Self {
        Self {
            version: Some(version),
            ..Default::default()
        }
    }
    pub fn changed(&mut self, cx: &ComponentContext<Client>) {
        self.revision += 1;
        if self.enabled && matches!(self.error, None | Some(Failure::Invalid)) {
            self.error = None;
            self.schedule(cx, Duration::from_secs(3));
        }
    }

    fn schedule(&mut self, cx: &ComponentContext<Client>, delay: Duration) {
        let tag = next();
        self.deadline = tag;
        self.timer = Some(cx.set_local_timeout(delay, move || Command::Draft(Job::Due(tag))));
    }

    pub fn server_copy(&self) -> bool {
        self.version.is_some()
            || self.error == Some(Failure::Unknown)
            || self.task.is_some() && self.enabled
    }

    pub(super) fn idle(&self) -> bool {
        self.task.is_none() && self.timer.is_none()
    }
    fn can_start(&self) -> bool {
        self.task.is_none()
            && self.error != Some(Failure::Unknown)
            && (!self.enabled || self.error.is_some())
    }

    pub fn controls(
        &self,
        cx: &Ctx,
        options: &Options,
        epoch: u64,
        version: u64,
        protected: bool,
    ) -> View {
        let l = options.lang;
        let (id, caption) = if !protected {
            (
                "LocalDraftStatus",
                l.pick(
                    "Zavření okna není chráněno. Před zavřením si text zkopírujte.",
                    "Closing the window is unprotected. Copy your text before closing.",
                ),
            )
        } else if let Some(error) = self.error {
            ("DraftSaveError",match error {
                Failure::Conflict if self.comparison.is_some()=>l.pick("Neuloženo. Koncept se změnil v Outlooku. Porovnání najdete pod zprávou.","Unsaved. The draft changed in Outlook. Compare versions below the message."),
                Failure::Conflict=>l.pick("Neuloženo. Konflikt verzí. Zkontrolujte originál v Outlooku.","Unsaved. Version conflict. Check the original in Outlook."),
                Failure::Invalid=>l.pick("Neuloženo. Zkontrolujte adresáty, předmět a délku textu.","Unsaved. Check the recipients, subject and message length."),
                Failure::Unknown=>l.pick("Uložení nelze ověřit. Zkontrolujte Koncepty v Outlooku. Zápis se nebude opakovat.","Save unconfirmed. Check Drafts in Outlook. No automatic retry."),
                Failure::Account=>l.pick("Neuloženo. U Microsoftu byl zvolen jiný účet.","Unsaved. A different Microsoft account was selected."),
                Failure::Permission=>l.pick("Neuloženo. Zápis do schránky nebyl povolen.","Unsaved. Mailbox write access was not granted."),
                Failure::Unavailable=>l.pick("Neuloženo. Verzi konceptu nelze ověřit.","Unsaved. Cannot verify the draft version."),
            })
        } else if self.task.is_some() {
            if self.enabled {
                ("DraftSaving", l.pick("Ukládám…", "Saving…"))
            } else {
                (
                    "DraftAuthorizing",
                    l.pick(
                        "Ověřuji účet pro ukládání…",
                        "Checking the account for saving…",
                    ),
                )
            }
        } else if self.enabled && self.version.is_some() && self.timer.is_none() {
            (
                "DraftSaved",
                l.pick(
                    "Uloženo · Koncepty · Automatické ukládání je zapnuté.",
                    "Saved · Drafts · Autosave is on.",
                ),
            )
        } else if self.version.is_some() && !self.enabled && self.revision == 0 {
            (
                "DraftResumed",
                l.pick(
                    "Uloženo v Konceptech. Automatické ukládání je vypnuté.",
                    "Saved in Drafts. Autosave is off.",
                ),
            )
        } else if self.enabled {
            (
                "DraftPending",
                l.pick(
                    "Neuloženo · Čekám na dokončení úprav.",
                    "Unsaved · Waiting for edits to finish.",
                ),
            )
        } else {
            (
                "LocalDraftStatus",
                l.pick(
                    "Neuloženo · Jen v paměti. Odesílání není dostupné.",
                    "Unsaved · In memory only. Sending unavailable.",
                ),
            )
        };
        let mut rows: Vec<View> = vec![text(caption).automation_id(id).font_size(13.).into()];
        if !options.delivery && self.can_start() {
            let label = if self.error == Some(Failure::Conflict) {
                l.pick("Uložit jako nový koncept", "Save as a new draft")
            } else if self.error.is_some() {
                l.pick("Zkusit uložit znovu", "Try saving again")
            } else if options.offline_test {
                l.pick("Vyzkoušet ukládání nanečisto", "Simulate autosave")
            } else {
                l.pick("Automaticky ukládat do Outlooku", "Autosave to Outlook")
            };
            rows.push(
                Button::new()
                    .automation_id("EnableDraftSave")
                    .content(label)
                    .on_click(cx.message(Command::Draft(Job::Enable(epoch, version))))
                    .into(),
            );
        }
        StackPanel::new().spacing(4.).children(rows).into()
    }
}

impl connected::Connection {
    pub(super) fn save_job(&mut self, job: Job, cx: &ComponentContext<Client>) {
        if cx.input().delivery || cx.input().fixture.is_some() {
            return;
        }
        let (Some(account), Some(draft)) = (&self.account, &mut self.writing) else {
            return;
        };
        let state = &mut draft.sync;
        let id = &account.data.id;
        let address = &account.data.address;
        if !draft.item.mail.from.eq_ignore_ascii_case(address) {
            return;
        }
        match job {
            Job::Enable(_, version)
                if draft.visible
                    && draft.confirming.is_none()
                    && version == self.edit_version
                    && state.can_start() =>
            {
                if state.error == Some(Failure::Conflict) {
                    state.version = None;
                }
                state.error = None;
                state.enabled = false;
                if self.writer.is_none() {
                    let op = next();
                    state.operation = op;
                    let (owner, sender, local) = (id.clone(), address.clone(), !account.is_live());
                    state.task = Some(cx.spawn_background(move |stop| {
                        if stop.is_cancelled() {
                            return Command::Ignore;
                        }
                        Command::Draft(Job::Authorized(
                            op,
                            Writer::connect(owner, sender, local).map(Arc::new),
                        ))
                    }));
                    return;
                }
                state.enabled = true;
            }
            Job::Authorized(op, result) if state.operation == op && state.task.is_some() => {
                state.task = None;
                if draft.confirming.is_some() {
                    return;
                }
                match result {
                    Ok(writer) => {
                        self.writer = Some(writer);
                        state.enabled = true;
                    }
                    Err(error) => {
                        state.error = Some(error);
                        return;
                    }
                }
            }
            Job::Due(tag) if state.deadline == tag && state.timer.is_some() && state.enabled => {
                state.timer = None;
                if state.task.is_some() {
                    return;
                }
            }
            Job::Done(op, revision, result, remote)
                if state.operation == op && state.task.is_some() =>
            {
                state.task = None;
                match result {
                    Ok(version) => {
                        state.comparison = None;
                        state.version = Some(version);
                        if revision == state.revision {
                            draft.guard.dirty.set(false);
                        } else if state.timer.is_none() {
                            state.schedule(cx, Duration::from_millis(100));
                        }
                    }
                    Err(error) => {
                        if error == Failure::Conflict {
                            state.enabled = false;
                            if let Some(data) = remote {
                                let mut copy = draft.item.clone();
                                copy.quote.clear();
                                if data.apply(&mut copy).is_some() {
                                    state.comparison = Some(Rc::new(copy));
                                }
                            }
                        }
                        if error == Failure::Permission {
                            self.writer = None;
                        }
                        state.timer = None;
                        state.error = Some(error);
                    }
                }
                return;
            }
            _ => return,
        }
        if draft.confirming.is_some() {
            state.schedule(cx, Duration::from_secs(1));
            return;
        }
        let Some(writer) = self.writer.clone().filter(|w| w.matches(id, address)) else {
            state.error = Some(Failure::Account);
            return;
        };
        let Ok(payload) = drafts::content(&draft.item) else {
            state.error = Some(Failure::Invalid);
            return;
        };
        let op = next();
        state.operation = op;
        let revision = state.revision;
        let previous = state.version.clone();
        state.task = Some(cx.spawn_background(move |stop| {
            if stop.is_cancelled() {
                return Command::Ignore;
            }
            let result = writer.save(previous.clone(), payload);
            let comparison = if matches!(result, Err(Failure::Conflict)) && !stop.is_cancelled() {
                previous
                    .as_ref()
                    .and_then(|v| writer.conflict_copy(v))
                    .map(Arc::new)
            } else {
                None
            };
            Command::Draft(Job::Done(op, revision, result, comparison))
        }));
    }
}
