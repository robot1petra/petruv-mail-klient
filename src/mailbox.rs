//! In-memory mailbox state. The Graph inbox only accepts navigation and filters.
use crate::{
    demo,
    language::Language,
    model::{Event, Message, Snapshot},
};
use std::rc::Rc;
pub(crate) mod origin;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folder {
    Inbox,
    Drafts,
    Sent,
    Archive,
    Junk,
    Deleted,
    Other,
}

impl Folder {
    pub const ALL: [Self; 6] = [
        Self::Inbox,
        Self::Drafts,
        Self::Sent,
        Self::Archive,
        Self::Junk,
        Self::Deleted,
    ];
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Self::Inbox => l.pick("Doručená", "Inbox"),
            Self::Drafts => l.pick("Koncepty", "Drafts"),
            Self::Sent => l.pick("Odeslaná", "Sent"),
            Self::Archive => l.pick("Archiv", "Archive"),
            Self::Junk => l.pick("Nevyžádaná", "Junk"),
            Self::Deleted => l.pick("Odstraněná", "Deleted"),
            Self::Other => l.pick("Další složka", "Other folder"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    To,
    Cc,
    Bcc,
    Subject,
    Body,
}

#[derive(Clone, Debug)]
pub enum Action {
    Folder(Folder),
    Search(String),
    Unread,
    Reverse,
    Open(usize),
    SetUnread(usize, bool),
    Close,
    Write,
    Reply(usize),
    ReplyAll(usize),
    ApproveRecipients(usize),
    Forward(usize),
    Edit(usize, Field, String),
    Send(usize),
    Move(usize, Folder),
    Report(usize),
    Confirm(usize, bool),
    Cancel,
    ClearNotice,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    Sent,
    Reported,
    Moved,
    Missing,
    Review,
    Changed,
    Saved,
}

#[derive(Clone)]
pub struct Item {
    pub mail: Message,
    pub(crate) origin: origin::Origin,
    pub folder: Folder,
    pub body: String,
    unverified_text: bool,
    pub(crate) plain_locations: crate::inspection::Locations,
    pub attachments: Option<Result<crate::graph::attachments::List, crate::graph::GraphError>>,
    pub html: Option<Rc<Vec<crate::html::Block>>>,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub review: bool,
    pub approved: bool,
    pub quote: String,
    pub source: Option<usize>,
    pub reply_all: bool,
    search: String,
}
impl Item {
    pub(crate) fn edit(&mut self, field: Field, text: String) {
        match field {
            Field::To | Field::Cc | Field::Bcc => {
                self.approved = false;
                let target = match field {
                    Field::To => &mut self.to,
                    Field::Cc => &mut self.cc,
                    _ => &mut self.bcc,
                };
                *target = text;
            }
            Field::Subject => self.mail.subject = text,
            Field::Body => {
                self.mail.preview = text.chars().take(100).collect();
                self.body = text;
            }
        }
    }

    fn index(&mut self) {
        self.search = format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.mail.name,
            self.mail.from,
            self.mail.sender,
            self.to,
            self.cc,
            self.mail.subject,
            if self.unverified_text { "" } else { &self.body },
            self.quote
        )
        .to_lowercase();
    }
    pub fn different_reply(&self) -> bool {
        !self.mail.reply_to.is_empty()
            && (self.mail.reply_to.len() != 1
                || !self.mail.reply_to[0].eq_ignore_ascii_case(&self.mail.from))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    New,
    Reply,
    All,
    Forward,
}

pub(crate) fn address_ok(raw: &str) -> bool {
    let Some((user, domain)) = raw.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !user.starts_with('.')
        && !user.ends_with('.')
        && !user.contains("..")
        && raw.len() <= 254
        && user.len() <= 64
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+-/=?^_`{|}~".contains(c))
        && domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

fn recipients(item: &Item) -> Option<[Vec<String>; 3]> {
    draft_recipients(item).filter(|lists| lists.iter().any(|l| !l.is_empty()))
}

pub(crate) fn draft_recipients(item: &Item) -> Option<[Vec<String>; 3]> {
    let mut seen = std::collections::HashSet::new();
    let mut lists: [Vec<String>; 3] = Default::default();
    for (field, raw) in lists.iter_mut().zip([&item.to, &item.cc, &item.bcc]) {
        if raw.trim().is_empty() {
            continue;
        }
        if raw.chars().any(char::is_control) {
            return None;
        }
        for address in raw.split([';', ',']).map(str::trim) {
            if !address_ok(address) || !seen.insert(address.to_ascii_lowercase()) {
                return None;
            }
            field.push(address.to_owned());
        }
    }
    (seen.len() <= 500).then_some(lists)
}

fn reply_targets(item: &Item, me: &str, aliases: &[String], all: bool) -> (String, String, bool) {
    let m = &item.mail;
    let own = m.from.eq_ignore_ascii_case(me)
        || (item.folder == Folder::Sent && aliases.iter().any(|a| m.from.eq_ignore_ascii_case(a)));
    let primary = if !m.reply_to.is_empty() {
        m.reply_to.clone()
    } else if own {
        m.to_recipients.clone()
    } else {
        vec![m.from.clone()]
    };
    let domain = |v: &str| {
        v.rsplit_once('@')
            .map(|(_, host)| host.to_ascii_lowercase())
    };
    let review =
        item.different_reply() && (primary.len() != 1 || domain(&m.from) != domain(&primary[0]));
    let mut seen = std::collections::HashSet::new();
    if all {
        seen.insert(me.to_ascii_lowercase());
        seen.extend(aliases.iter().map(|a| a.to_ascii_lowercase()));
    }
    let mut collect = |list: &[String]| {
        list.iter()
            .filter(|v| seen.insert(v.to_ascii_lowercase()))
            .map(|v| {
                if address_ok(v) {
                    v.clone()
                } else {
                    format!("[{}]", crate::inspection::mark(v))
                }
            })
            .collect::<Vec<_>>()
    };
    let mut to = collect(&primary);
    let mut cc = Vec::new();
    if all {
        to.extend(collect(&m.to_recipients));
        cc = collect(&m.cc_recipients);
    }
    (to.join("; "), cc.join("; "), review)
}

fn safe_quote(original: &Item) -> String {
    if original.unverified_text {
        return String::new();
    }
    let body = original
        .html
        .as_ref()
        .map(|doc| crate::html::citation(doc))
        .unwrap_or_else(|| crate::inspection::mark(&original.body));
    if body.trim().is_empty() {
        return String::new();
    }
    format!(
        "{} · {}\n{}",
        crate::inspection::mark(&original.mail.from),
        crate::inspection::mark(&original.mail.subject),
        body.lines()
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

// Stop at the preview boundary instead of normalizing a whole newsletter.
fn preview(text: &str) -> String {
    let mut result = String::new();
    let mut pending = false;
    let mut left = 100;
    for c in text.chars() {
        if c.is_whitespace() {
            pending = !result.is_empty();
            continue;
        }
        if pending {
            result.push(' ');
            left -= 1;
            if left == 0 {
                break;
            }
            pending = false;
        }
        result.push(c);
        left -= 1;
        if left == 0 {
            break;
        }
    }
    result
}

pub struct Mailbox {
    pub address: String,
    reply_aliases: Vec<String>,
    pub events: Vec<Event>,
    // Slot numbers never change. Removing a message only changes its folder.
    pub items: Rc<Vec<Rc<Item>>>,
    pub visible: Rc<Vec<usize>>,
    pub folder: Folder,
    pub query: String,
    pub unread: bool,
    pub reverse: bool,
    pub selected: Option<usize>,
    pub confirmation: Option<usize>,
    pub notice: Option<Notice>,
    pub counts: [usize; Folder::ALL.len() + 1],
    incoming: usize,
    pub read_only: bool,
}
impl Mailbox {
    fn new(snapshot: Snapshot, lang: Language, read_only: bool) -> Self {
        let mut items: Vec<_> = snapshot
            .messages
            .into_iter()
            .enumerate()
            .map(|(index, mut mail)| {
                let html = index
                    .checked_sub(3)
                    .filter(|n| {
                        !read_only && snapshot.id == "work" && *n < crate::html::FIXTURES.len()
                    })
                    .map(|n| {
                        mail.subject = format!("HTML {} · {}", n + 1, crate::html::FIXTURES[n].0);
                        mail.name = "Ateliér HTML".into();
                        mail.from = "test@atelier.example".into();
                        if n == 8 {
                            mail.name = "Ateliér · ".repeat(24);
                            mail.from = "koordinace-vystav-a-vernisazi@atelier.example".into();
                            mail.sender = "asistent@atelier.example".into();
                            mail.reply_to = vec!["rezervace@galerie.example".into()];
                            mail.to_recipients =
                                vec![snapshot.address.clone(), "host@atelier.example".into()];
                            mail.cc_recipients = vec!["tym@atelier.example".into()];
                        }
                        Rc::new(crate::html::document(n, lang))
                    });
                let body = if let Some(blocks) = &html {
                    let plain = crate::html::citation(blocks);
                    mail.preview = preview(&plain);
                    plain
                } else if read_only {
                    String::new()
                } else {
                    demo::body(&snapshot.id, &mail.id)
                };
                if !read_only && mail.to_recipients.is_empty() {
                    mail.to_recipients.push(snapshot.address.clone());
                }
                // The multilingual demo uses the same Graph metadata projection
                // as the live reader. Never inject sample data into a real account.
                let unicode = html.is_some() && index == 3 + 5;
                mail.attachment |= unicode;
                let attachments = (!read_only && mail.attachment).then(|| {
                    if unicode {
                        crate::graph::attachments::sample(true)
                    } else {
                        crate::graph::attachments::mixed_sample()
                    }
                });
                let mut item = Item {
                    origin: origin::Origin::Unknown,
                    attachments,
                    unverified_text: read_only,
                    plain_locations: Default::default(),
                    body,
                    html,
                    to: mail.to_recipients.join("; "),
                    cc: mail.cc_recipients.join("; "),
                    bcc: String::new(),
                    review: false,
                    approved: false,
                    mail,
                    folder: Folder::Inbox,
                    quote: String::new(),
                    source: None,
                    reply_all: false,
                    search: String::new(),
                };
                item.index();
                Rc::new(item)
            })
            .collect();
        if !read_only && snapshot.id == "work" {
            origin::classify_demo(&mut items, &snapshot.address);
        }
        let mut state = Self {
            address: snapshot.address,
            reply_aliases: snapshot.reply_aliases,
            events: snapshot.events,
            incoming: items.len(),
            read_only,
            items: Rc::new(items),
            visible: Rc::default(),
            folder: Folder::Inbox,
            query: String::new(),
            unread: false,
            reverse: false,
            selected: None,
            confirmation: None,
            notice: None,
            counts: [0; Folder::ALL.len() + 1],
        };
        state.refresh();
        state
    }

    fn item_mut(&mut self, id: usize) -> &mut Item {
        Rc::make_mut(&mut Rc::make_mut(&mut self.items)[id])
    }
    fn refresh(&mut self) {
        let query = self.query.trim().to_lowercase();
        let mut rows = Vec::new();
        self.counts.fill(0);
        for i in (self.incoming..self.items.len())
            .rev()
            .chain(0..self.incoming)
        {
            let item = &self.items[i];
            if item.folder == Folder::Drafts || item.mail.unread {
                self.counts[item.folder as usize] += 1;
            }
            let matches = if query.is_empty() {
                item.folder == self.folder
            } else {
                item.search.contains(&query)
            };
            if matches && (!self.unread || item.mail.unread) {
                rows.push(i);
            }
        }
        if self.reverse {
            rows.reverse()
        }
        self.visible = Rc::new(rows);
    }
    // Prepare a separate item without inserting it among server messages.
    // Only the currently open inspected message may supply a quotation.
    #[cfg(any(windows, test))]
    pub(crate) fn prepare(&self, action: &Action) -> Option<Item> {
        if !self.read_only {
            return None;
        }
        let (i, mode) = match *action {
            Action::Write => return Some(self.make_draft(None, Mode::New)),
            Action::Reply(i) => (i, Mode::Reply),
            Action::ReplyAll(i) => (i, Mode::All),
            Action::Forward(i) => (i, Mode::Forward),
            _ => return None,
        };
        let original = self.items.get(i)?;
        if self.selected != Some(i) || original.folder == Folder::Drafts {
            return None;
        }
        Some(self.make_draft(Some(i), mode))
    }
    fn make_draft(&self, source: Option<usize>, mode: Mode) -> Item {
        let forward = mode == Mode::Forward;
        let mut cc = String::new();
        let mut review = false;
        let id = self.items.len();
        let mut to = String::new();
        let mut subject = String::new();
        let mut quote = String::new();
        if let Some(i) = source {
            let original = &self.items[i];
            let m = &original.mail;
            if !forward {
                (to, cc, review) = reply_targets(
                    original,
                    &self.address,
                    &self.reply_aliases,
                    mode == Mode::All,
                );
            }
            subject = format!("{} {}", if forward { "Fwd:" } else { "Re:" }, m.subject);
            quote = safe_quote(original);
        }
        let mail = Message {
            id: format!("draft-{id}"),
            name: self.address.clone(),
            from: self.address.clone(),
            subject,
            sender: String::new(),
            reply_to: vec![],
            to_recipients: vec![],
            cc_recipients: vec![],
            preview: String::new(),
            time: chrono::Local::now().format("%H:%M").to_string(),
            unread: false,
            read_receipt_requested: Some(false),
            attachment: false,
        };
        Item {
            origin: origin::Origin::Unknown,
            mail,
            folder: Folder::Drafts,
            body: String::new(),
            unverified_text: false,
            plain_locations: Default::default(),
            html: None,
            attachments: None,
            to,
            cc,
            bcc: String::new(),
            review,
            approved: false,
            quote,
            source,
            reply_all: mode == Mode::All,
            search: String::new(),
        }
    }
    fn compose(&mut self, source: Option<usize>, mode: Mode) {
        let id = self.items.len();
        let mut item = self.make_draft(source, mode);
        item.index();
        Rc::make_mut(&mut self.items).push(Rc::new(item));
        self.selected = Some(id);
    }
    fn apply(&mut self, action: Action) {
        use crate::mailbox::Folder as F;
        use Action::*;
        if self.read_only && !matches!(action, Search(_) | Unread | Reverse | Open(_) | Close) {
            return;
        }
        let active = |i| self.selected == Some(i);
        let draft = |i: usize| active(i) && self.items[i].folder == F::Drafts;
        if self.confirmation.is_some() && !matches!(action, Cancel | Confirm(..)) {
            return;
        }
        self.notice = None;
        match action {
            Search(q) if q != self.query => {
                self.query = q;
                self.selected = None;
            }
            Folder(f) => {
                self.folder = f;
                self.query.clear();
                self.unread = false;
                self.selected = None;
            }
            Unread => {
                self.unread = !self.unread;
            }
            Reverse => self.reverse = !self.reverse,
            Open(i) if self.visible.contains(&i) => {
                self.selected = Some(i);
                if !self.read_only
                    && self.items[i].mail.unread
                    && self.items[i].mail.read_receipt_requested == Some(false)
                {
                    let folder = self.items[i].folder;
                    self.item_mut(i).mail.unread = false;
                    if folder != F::Drafts {
                        self.counts[folder as usize] -= 1;
                    }
                    if self.unread {
                        Rc::make_mut(&mut self.visible).retain(|&id| id != i);
                    }
                }
                // Reading never changes sorting, folder membership or search text.
                return;
            }
            SetUnread(i, value) if active(i) && !draft(i) => {
                self.item_mut(i).mail.unread = value;
            }
            Close => {
                if self.selected.is_some_and(draft) {
                    self.notice = Some(Notice::Saved);
                }
                self.selected = None;
                return;
            }
            Write => self.compose(None, Mode::New),
            Reply(i) if active(i) && !draft(i) => self.compose(Some(i), Mode::Reply),
            ReplyAll(i) if active(i) && !draft(i) => self.compose(Some(i), Mode::All),
            ApproveRecipients(i) if draft(i) && self.items[i].review => {
                self.item_mut(i).approved = true;
            }
            Forward(i) if active(i) && !draft(i) => self.compose(Some(i), Mode::Forward),
            Edit(i, field, text) if draft(i) => {
                let item = self.item_mut(i);
                item.edit(field, text);
                item.index();
                if self.folder != F::Drafts && self.query.is_empty() {
                    return;
                }
            }
            Send(i) if draft(i) => {
                let item = &self.items[i];
                let Some([to, cc, _bcc]) =
                    recipients(item).filter(|_| !item.body.trim().is_empty())
                else {
                    self.notice = Some(Notice::Missing);
                    return;
                };
                if item.review && !item.approved {
                    self.notice = Some(Notice::Review);
                    return;
                }
                let expected = item
                    .source
                    .map(|src| safe_quote(&self.items[src]))
                    .unwrap_or_default();
                if item.quote != expected
                    || item.mail.from != self.address
                    || item.mail.attachment
                    || item.html.is_some()
                    || crate::inspection::mark(&item.body) != item.body
                    || crate::inspection::mark(&item.mail.subject) != item.mail.subject
                {
                    self.notice = Some(Notice::Changed);
                    return;
                }
                let item = self.item_mut(i);
                item.mail.to_recipients = to;
                item.mail.cc_recipients = cc;
                item.folder = F::Sent;
                self.selected = None;
                self.notice = Some(Notice::Sent);
            }
            Move(i, folder)
                if active(i) && matches!(folder, F::Archive | F::Deleted | F::Inbox) =>
            {
                self.item_mut(i).folder = folder;
                self.selected = None;
                self.notice = Some(Notice::Moved);
            }
            Report(i)
                if (active(i) || self.visible.contains(&i))
                    && matches!(self.items[i].folder, F::Inbox | F::Archive) =>
            {
                self.confirmation = Some(i);
                return;
            }
            Confirm(i, report) if self.confirmation == Some(i) => {
                self.confirmation = None;
                if !matches!(
                    self.items.get(i).map(|v| v.folder),
                    Some(F::Inbox | F::Archive)
                ) {
                    return;
                }
                if active(i) {
                    self.selected = None
                }
                self.item_mut(i).folder = F::Junk;
                self.notice = Some(if report {
                    Notice::Reported
                } else {
                    Notice::Moved
                });
            }
            Cancel => {
                self.confirmation = None;
                return;
            }
            _ => return,
        }
        self.refresh()
    }
}

#[derive(Default)]
pub struct Session {
    pub accounts: Vec<Mailbox>,
    pub current: usize,
    // Stamp callbacks with the active session, including switches back to the same account.
    pub epoch: u64,
    pub revision: u64,
}
impl Session {
    // A keyboard move concerns the focused row, which need not be open.
    // Return the successor in display order, or the predecessor at the end.
    pub fn move_focused(
        &mut self,
        epoch: u64,
        revision: u64,
        index: usize,
        target: Folder,
    ) -> Option<usize> {
        if self.epoch != epoch || self.revision != revision {
            return None;
        }
        let a = self.accounts.get_mut(self.current)?;
        if a.read_only || a.confirmation.is_some() {
            return None;
        }
        let position = a.visible.iter().position(|&id| id == index)?;
        let source = a.items[index].folder;
        if !matches!(
            (source, target),
            (Folder::Inbox, Folder::Archive) | (_, Folder::Deleted)
        ) || source == target
        {
            return None;
        }
        let next = a
            .visible
            .get(position + 1)
            .or_else(|| position.checked_sub(1).and_then(|p| a.visible.get(p)))
            .copied();
        a.item_mut(index).folder = target;
        if a.selected == Some(index) {
            a.selected = None;
        }
        a.notice = Some(Notice::Moved);
        a.refresh();
        self.revision += 1;
        next.filter(|id| a.visible.contains(id))
    }

    pub fn replace_inbox(&mut self, snapshot: Snapshot, language: Language) {
        self.accounts = vec![Mailbox::new(snapshot, language, true)];
        self.current = 0;
        self.epoch += 1;
        self.revision += 1;
    }
    /// Called only after Graph has verified the same immutable account ID.
    pub fn refresh_loaded(
        &mut self,
        snapshot: Snapshot,
        folder: Folder,
        language: Language,
    ) -> Option<usize> {
        let prev = self
            .accounts
            .get(self.current)
            .filter(|a| {
                a.read_only
                    && a.folder == folder
                    && a.address.eq_ignore_ascii_case(&snapshot.address)
            })
            .map(|a| {
                (
                    a.query.clone(),
                    a.reverse,
                    a.unread,
                    a.selected
                        .and_then(|i| a.items.get(i))
                        .map(|row| row.mail.id.clone()),
                )
            });
        self.replace_inbox(snapshot, language);
        self.select_loaded_folder(folder);
        let (query, reverse, unread, selected) = prev?;
        let a = &mut self.accounts[self.current];
        a.query = query;
        a.reverse = reverse;
        a.unread = unread;
        a.refresh();
        let id = selected?;
        a.selected = a
            .visible
            .iter()
            .copied()
            .find(|&i| a.items[i].mail.id == id);
        a.selected
    }
    pub fn select_loaded_folder(&mut self, folder: Folder) {
        let a = &mut self.accounts[self.current];
        if !a.read_only || a.folder == folder {
            return;
        }
        a.folder = folder;
        for row in Rc::make_mut(&mut a.items).iter_mut() {
            Rc::make_mut(row).folder = folder;
        }
        a.refresh();
    }
    pub fn set_attachments(
        &mut self,
        epoch: u64,
        index: usize,
        value: Result<crate::graph::attachments::List, crate::graph::GraphError>,
    ) {
        if self.epoch != epoch {
            return;
        }
        let a = &mut self.accounts[self.current];
        if a.read_only
            && a.selected == Some(index)
            && a.items.get(index).is_some_and(|item| item.mail.attachment)
        {
            a.item_mut(index).attachments = Some(value);
        }
    }
    pub fn has_document(&self, index: usize) -> bool {
        let a = self.active();
        a.read_only
            && a.selected == Some(index)
            && a.items.get(index).is_some_and(|item| item.html.is_some())
    }
    pub fn needs_attachments(&self, index: usize) -> bool {
        let a = self.active();
        a.read_only
            && a.selected == Some(index)
            && a.items.get(index).is_some_and(|item| {
                item.mail.attachment && !matches!(&item.attachments, Some(Ok(list)) if !list.more)
            })
    }
    pub fn set_document(&mut self, index: usize, doc: Vec<crate::html::Block>) {
        let a = &mut self.accounts[self.current];
        if a.read_only && a.selected == Some(index) {
            let item = a.item_mut(index);
            item.body.clear();
            item.unverified_text = false;
            item.plain_locations = Default::default();
            item.mail.preview = preview(&crate::html::citation(&doc));
            item.html = Some(Rc::new(doc));
        }
    }
    pub fn set_body(&mut self, index: usize, body: crate::inspection::PlainText) {
        let a = &mut self.accounts[self.current];
        if a.read_only && a.selected == Some(index) {
            let item = a.item_mut(index);
            item.html = None;
            // Graph may have generated this text from an HTML body which
            // could not be inspected. It is for the open reader only.
            item.unverified_text = true;
            item.mail.preview.clear();
            item.body = body.text;
            item.plain_locations = body.locations;
            item.index();
        }
    }
    pub fn local() -> Self {
        Self::localized(Language::Cs)
    }
    pub fn localized(lang: Language) -> Self {
        Self {
            accounts: demo::accounts()
                .into_iter()
                .map(|s| Mailbox::new(s, lang, false))
                .collect(),
            current: 0,
            epoch: 0,
            revision: 0,
        }
    }
    // The mailbox itself stays connected. Keep its folder, query, sort and
    // filter, but remove every slot that belonged to the old UID namespace.
    #[cfg(any(windows, test))]
    pub(crate) fn discard_page(&mut self) {
        let account = &mut self.accounts[self.current];
        account.items = Rc::default();
        account.incoming = 0;
        account.selected = None;
        account.confirmation = None;
        account.notice = None;
        account.refresh();
        self.revision += 1;
    }

    pub fn active(&self) -> &Mailbox {
        &self.accounts[self.current]
    }
    pub fn switch(&mut self, index: usize) {
        if index >= self.accounts.len() || index == self.current {
            return;
        }
        self.accounts[self.current].confirmation = None;
        self.current = index;
        self.epoch += 1;
        self.revision += 1;
    }
    pub fn dispatch(&mut self, epoch: u64, action: Action) {
        if self.epoch != epoch {
            return;
        }
        let a = &mut self.accounts[self.current];
        let before = a.visible.clone();
        a.apply(action);
        if !Rc::ptr_eq(&before, &a.visible) && *before != *a.visible {
            self.revision += 1
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub nav: f64,
    pub list: f64,
    pub reader: f64,
}
impl Layout {
    pub fn new(w: f64, folded: bool) -> Self {
        if w <= 680. {
            return Self {
                nav: 0.,
                list: w,
                reader: w,
            };
        }
        let wide = w >= 886.;
        let nav = if w < 780. || folded {
            56.
        } else if wide {
            182.
        } else {
            155.
        };
        let free = w - nav - 10.;
        let (min, max) = if wide { (253., 385.) } else { (230., 310.) };
        let list = (free * 0.37).round().clamp(min, max);
        Self {
            nav,
            list,
            reader: free - list - 1.,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn discarded_page_leaves_no_rows_or_selection_and_keeps_other_mailbox() {
        let mut session = Session::local();
        let other = session.accounts[1].items.clone();
        let old = session.revision;
        let active = &mut session.accounts[0];
        active.selected = Some(0);
        active.query = "test".into();
        active.unread = true;
        active.reverse = true;
        session.discard_page();
        let active = session.active();
        assert_eq!(session.revision, old + 1);
        assert!(active.items.is_empty() && active.visible.is_empty() && active.selected.is_none());
        assert_eq!(active.query, "test");
        assert!(active.unread && active.reverse && active.counts.iter().all(|n| *n == 0));
        assert!(Rc::ptr_eq(&session.accounts[1].items, &other));
    }
    use super::*;
    use Action::{Cancel, Confirm, Edit, Open, Reply, Report, Search, Send};
    #[test]
    fn preview_matches_normalization_at_unicode_boundaries() {
        for value in [
            "  a\tb \n c  ".to_owned(),
            " ".repeat(120),
            format!("{}  xyz", "ě".repeat(99)),
            "🦋 \n".repeat(10000),
        ] {
            assert_eq!(
                preview(&value),
                value
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(100)
                    .collect::<String>()
            );
        }
    }

    #[test]
    fn selection_preserves_large_list_and_matches_full_filter_rebuild() {
        let mut s = Session::local();
        let initial = s.active().visible.clone();
        assert!(initial.len() >= 10000);
        for &i in initial.iter().step_by(101) {
            s.dispatch(0, Open(i));
            assert_eq!(s.active().selected, Some(i));
            s.dispatch(0, Action::Close);
            assert!(Rc::ptr_eq(&initial, &s.active().visible));
        }
        assert_eq!(s.revision, 0);
        let counts = s.active().counts;
        s.accounts[0].refresh();
        assert_eq!(counts, s.active().counts);
        assert_eq!(initial, s.active().visible);
        s.dispatch(0, Action::Reverse);
        s.dispatch(0, Action::Unread);
        let i = *s
            .active()
            .visible
            .iter()
            .find(|&&id| s.active().items[id].mail.read_receipt_requested == Some(false))
            .unwrap();
        let revision = s.revision;
        s.dispatch(0, Open(i));
        assert_eq!(s.revision, revision + 1);
        let filtered = s.active().visible.clone();
        assert!(!filtered.contains(&i));
        let counts = s.active().counts;
        s.accounts[0].refresh();
        assert_eq!(counts, s.active().counts);
        assert_eq!(filtered, s.active().visible);
    }

    #[test]
    fn attachment_reuse_is_limited_to_complete_results_in_this_snapshot() {
        let mut s = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(2);
        snapshot.messages[0].attachment = true;
        s.replace_inbox(snapshot.clone(), Language::En);
        let epoch = s.epoch;
        s.dispatch(epoch, Open(0));
        assert!(s.needs_attachments(0));
        s.set_attachments(epoch, 0, Err(crate::graph::GraphError::Network));
        assert!(s.needs_attachments(0));
        let mut list = crate::graph::attachments::sample(false).unwrap();
        list.more = true;
        s.set_attachments(epoch, 0, Ok(list));
        assert!(s.needs_attachments(0));
        s.set_attachments(epoch, 0, crate::graph::attachments::sample(false));
        s.dispatch(epoch, Open(1));
        s.dispatch(epoch, Open(0));
        assert!(!s.needs_attachments(0));
        assert_eq!(
            s.refresh_loaded(snapshot, Folder::Inbox, Language::En),
            Some(0)
        );
        assert!(s.needs_attachments(0));
    }
    #[test]
    fn focused_moves_preserve_identity_and_follow_display_order() {
        let mut s = Session::local();
        s.dispatch(0, Open(3));
        let id = s.active().items[1].mail.id.clone();
        assert_eq!(s.move_focused(0, s.revision, 1, Folder::Archive), Some(2));
        assert_eq!(s.active().selected, Some(3));
        assert!(!s.active().visible.contains(&1));
        s.dispatch(0, Action::Folder(Folder::Archive));
        assert_eq!(s.active().visible.as_slice(), [1]);
        assert_eq!(s.active().items[1].mail.id, id);
        assert_eq!(s.move_focused(0, s.revision, 1, Folder::Deleted), None);
        assert!(s.active().visible.is_empty());
        s.dispatch(0, Action::Folder(Folder::Deleted));
        s.move_focused(0, s.revision, 1, Folder::Deleted);
        assert_eq!(s.active().visible.as_slice(), [1]);
        assert_eq!(
            s.active().items.iter().filter(|v| v.mail.id == id).count(),
            1
        );
    }
    #[test]
    fn shortcuts_skip_hidden_rows_and_ignore_stale_or_read_only_targets() {
        let mut s = Session::local();
        s.dispatch(0, Action::Unread);
        let revision = s.revision;
        s.dispatch(0, Action::Reverse);
        let rows = s.active().visible.clone();
        let last = *rows.last().unwrap();
        s.move_focused(0, revision, last, Folder::Deleted);
        s.move_focused(0, s.revision, 0, Folder::Deleted);
        assert_eq!(s.active().visible, rows);
        assert_eq!(
            s.move_focused(0, s.revision, last, Folder::Deleted),
            Some(rows[rows.len() - 2])
        );
        s.replace_inbox(demo::accounts().remove(0), Language::En);
        s.move_focused(s.epoch, s.revision, 0, Folder::Deleted);
        assert_eq!(s.active().items[0].folder, Folder::Inbox);
    }
    #[test]
    fn sent_alias_replies_to_original_recipients_but_an_inbox_header_does_not_redirect() {
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.reply_aliases = vec!["alias@work.example".into()];
        let m = &mut snapshot.messages[0];
        m.from = "ALIAS@work.example".into();
        m.reply_to.clear();
        m.to_recipients = vec!["client@outside.example".into()];
        session.replace_inbox(snapshot, Language::En);
        session.dispatch(session.epoch, Open(0));
        let a = session.active();
        let mut original = (*a.items[0]).clone();
        assert_eq!(
            reply_targets(&original, &a.address, &a.reply_aliases, false).0,
            "ALIAS@work.example"
        );
        original.folder = Folder::Sent;
        assert_eq!(
            reply_targets(&original, &a.address, &a.reply_aliases, false).0,
            "client@outside.example"
        );
    }
    #[test]
    fn reply_all_uses_current_aliases_only_and_preserves_original_addresses() {
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(1);
        snapshot.reply_aliases = vec!["alias@example.test".into(), "login@example.test".into()];
        let m = &mut snapshot.messages[0];
        m.from = "writer@outside.test".into();
        m.reply_to = vec!["Alias@example.test".into(), "contact@outside.test".into()];
        m.to_recipients = vec![
            snapshot.address.clone(),
            "ALIAS@example.test".into(),
            "alias+tag@example.test".into(),
        ];
        m.cc_recipients = vec![
            "LOGIN@example.test".into(),
            "CONTACT@outside.test".into(),
            "team@outside.test".into(),
        ];
        session.replace_inbox(snapshot.clone(), Language::En);
        session.dispatch(session.epoch, Open(0));
        let a = session.active();
        let draft = a.prepare(&Action::ReplyAll(0)).unwrap();
        assert_eq!(draft.mail.from, snapshot.address);
        assert_eq!(draft.to, "contact@outside.test; alias+tag@example.test");
        assert_eq!(draft.cc, "team@outside.test");
        assert!(draft.review && draft.bcc.is_empty());
        assert_eq!(
            a.prepare(&Reply(0)).unwrap().to,
            "Alias@example.test; contact@outside.test"
        );
        snapshot.reply_aliases.clear();
        session.replace_inbox(snapshot, Language::En);
        session.dispatch(session.epoch, Open(0));
        let refreshed = session.active().prepare(&Action::ReplyAll(0)).unwrap();
        assert_eq!(
            refreshed.to,
            "Alias@example.test; contact@outside.test; alias+tag@example.test"
        );
        assert_eq!(refreshed.cc, "LOGIN@example.test; team@outside.test");
    }

    #[test]
    fn connected_preparation_keeps_drafts_out_of_server_rows() {
        use Action::{Forward, ReplyAll, Write};
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(2);
        let me = snapshot.address.clone();
        let m = &mut snapshot.messages[0];
        m.from = "from@example.test".into();
        m.reply_to = vec!["reply@elsewhere.test".into()];
        m.to_recipients = vec![me.clone(), "other@example.test".into()];
        m.cc_recipients = vec!["OTHER@example.test".into(), "third@example.test".into()];
        session.replace_inbox(snapshot, Language::En);
        assert!(session.active().prepare(&Reply(0)).is_none());
        session.dispatch(session.epoch, Open(0));
        session.set_document(
            0,
            crate::html::convert(
                "<p>VISIBLE</p><p hidden>PRIVATE</p><img src='cid:test'>",
                Language::En,
            ),
        );
        let a = session.active();
        let mut draft = a.prepare(&ReplyAll(0)).unwrap();
        assert_eq!(draft.mail.from, me);
        assert_eq!(draft.to, "reply@elsewhere.test; other@example.test");
        assert_eq!(draft.cc, "third@example.test");
        assert!(draft.review && draft.bcc.is_empty() && !draft.mail.attachment);
        assert!(draft.quote.contains("VISIBLE") && !draft.quote.contains("PRIVATE"));
        draft.approved = true;
        draft.edit(Field::To, "changed@example.test".into());
        assert!(!draft.approved);
        let f = a.prepare(&Forward(0)).unwrap();
        assert!(f.to.is_empty() && f.cc.is_empty() && f.bcc.is_empty() && f.attachments.is_none());
        assert_eq!(f.quote, draft.quote);
        assert_eq!(a.prepare(&Reply(0)).unwrap().to, "reply@elsewhere.test");
        assert!(a.prepare(&Reply(1)).is_none() && a.prepare(&Send(0)).is_none());
        assert!(a.prepare(&Write).unwrap().quote.is_empty());
        assert_eq!(a.items.len(), 2);
        assert_eq!(a.selected, Some(0));
        session.set_body(0, "UNVERIFIED".into());
        assert!(
            session
                .active()
                .prepare(&Forward(0))
                .unwrap()
                .quote
                .is_empty()
        );
    }

    #[test]
    fn unverified_text_cannot_leak_into_previews_search_or_quotes() {
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(1);
        session.replace_inbox(snapshot, Language::Cs);
        session.dispatch(session.epoch, Open(0));
        session.set_document(0, crate::html::convert("<p>VISIBLE-OLD</p>", Language::Cs));
        assert!(safe_quote(&session.active().items[0]).contains("VISIBLE-OLD"));
        session.set_body(0, "UNVERIFIED-\u{200b}TEXT".into());
        let item = &session.active().items[0];
        assert_eq!(item.body, "UNVERIFIED-[U+200B]TEXT");
        assert_eq!(item.plain_locations.entries, [(1, 12, 0x200b)]);
        assert!(item.html.is_none() && item.mail.preview.is_empty());
        assert!(!item.search.contains("unverified"));
        assert!(safe_quote(item).is_empty());
        session.set_document(0, crate::html::convert("<p>VISIBLE-NEW</p>", Language::Cs));
        let item = &session.active().items[0];
        assert_eq!(item.mail.preview, "VISIBLE-NEW");
        assert_eq!(item.plain_locations.total, 0);
        assert!(safe_quote(item).contains("VISIBLE-NEW"));
    }

    #[test]
    fn attachment_metadata_stays_with_its_message_and_account() {
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(9);
        snapshot.messages[8].attachment = true;
        session.replace_inbox(snapshot.clone(), Language::Cs);
        let epoch = session.epoch;
        session.dispatch(epoch, Open(8));
        assert!(session.active().items[8].attachments.is_none());
        session.dispatch(epoch, Open(0));
        session.set_attachments(epoch, 8, crate::graph::attachments::sample(true));
        assert!(session.active().items[8].attachments.is_none());
        session.set_attachments(epoch, 0, crate::graph::attachments::sample(false));
        assert!(matches!(session.active().items[0].attachments, Some(Ok(_))));
        session.replace_inbox(snapshot, Language::En);
        session.dispatch(session.epoch, Open(0));
        session.set_attachments(epoch, 0, crate::graph::attachments::sample(true));
        assert!(session.active().items[0].attachments.is_none());
    }
    #[test]
    fn read_only_inbox_never_receives_fixture_markup_or_simulates_writes() {
        let mut session = Session::default();
        let mut snapshot = demo::accounts().remove(0);
        snapshot.messages.truncate(4);
        snapshot.messages[3].unread = true;
        session.replace_inbox(snapshot, Language::Cs);
        let epoch = session.epoch;
        for action in [
            Open(3),
            Action::SetUnread(3, false),
            Reply(3),
            Report(3),
            Action::Write,
        ] {
            session.dispatch(epoch, action);
        }
        assert_eq!(session.active().selected, Some(3));
        assert_eq!(session.active().confirmation, None);
        let item = &session.active().items[3];
        assert!(item.mail.unread && item.html.is_none() && item.body.is_empty());
        session.set_body(3, "live".into());
        assert_eq!(session.active().items[3].body, "live");
    }

    #[test]
    fn receipt_or_unknown_status_defers_read_until_explicit_choice() {
        let mut s = Session::local();
        s.dispatch(0, Action::Unread);
        let initial = s.active().counts[Folder::Inbox as usize];
        for request in [Some(true), None] {
            s.accounts[0].item_mut(1).mail.read_receipt_requested = request;
            s.dispatch(0, Open(1));
            assert_eq!(s.active().selected, Some(1));
            assert!(s.active().items[1].mail.unread);
            assert!(s.active().visible.contains(&1));
            s.dispatch(1, Action::SetUnread(1, false));
            s.dispatch(0, Action::SetUnread(6, false));
            assert_eq!(s.active().counts[Folder::Inbox as usize], initial);
            s.dispatch(0, Action::SetUnread(1, false));
            assert!(!s.active().visible.contains(&1));
            assert_eq!(s.active().counts[Folder::Inbox as usize], initial - 1);
            s.dispatch(0, Action::SetUnread(1, true));
            assert!(s.active().visible.contains(&1));
            assert_eq!(s.active().counts[Folder::Inbox as usize], initial);
            s.dispatch(0, Action::Close);
            s.dispatch(0, Action::SetUnread(1, false));
            assert!(s.active().items[1].mail.unread);
        }
        s.dispatch(0, Open(6));
        assert!(!s.active().items[6].mail.unread);
    }

    #[test]
    fn reuse_only_selected_inspected_html_until_refresh() {
        let snapshot = demo::accounts().remove(0);
        let mut s = Session::default();
        s.replace_inbox(snapshot.clone(), Language::En);
        s.dispatch(s.epoch, Open(0));
        assert!(!s.has_document(0));
        s.set_document(0, crate::html::document(0, Language::En));
        assert!(s.has_document(0));
        s.dispatch(s.epoch, Open(1));
        s.set_body(1, "fallback".into());
        assert!(!s.has_document(1));
        assert!(!s.has_document(0));
        s.dispatch(s.epoch, Open(0));
        assert!(s.has_document(0));
        assert_eq!(
            s.refresh_loaded(snapshot, Folder::Inbox, Language::En),
            Some(0)
        );
        assert!(!s.has_document(0));
    }

    #[test]
    fn refresh_tracks_identity_across_large_filtered_lists() {
        let mut snapshot = demo::accounts().remove(0);
        let sample = snapshot.messages[0].clone();
        snapshot.messages = (0..10000)
            .map(|id| {
                let mut msg = sample.clone();
                msg.id = id.to_string();
                msg.subject = format!("notice {id}");
                msg
            })
            .collect();
        let mut session = Session::default();
        session.replace_inbox(snapshot.clone(), Language::En);
        let old = session.epoch;
        session.dispatch(old, Search("notice".into()));
        session.dispatch(old, Action::Reverse);
        session.dispatch(old, Open(4200));
        snapshot.messages.insert(0, sample);
        assert_eq!(
            session.refresh_loaded(snapshot.clone(), Folder::Inbox, Language::En),
            Some(4201)
        );
        assert_eq!(session.active().query, "notice");
        assert!(session.active().reverse);
        session.dispatch(old, Open(4200));
        assert_eq!(session.active().selected, Some(4201));
        snapshot.messages.remove(4201);
        assert_eq!(
            session.refresh_loaded(snapshot.clone(), Folder::Inbox, Language::En),
            None
        );
        session.dispatch(session.epoch, Open(4201));
        snapshot.address = "another@outlook.com".into();
        assert_eq!(
            session.refresh_loaded(snapshot, Folder::Inbox, Language::En),
            None
        );
        assert!(session.active().query.is_empty());
    }
    #[test]
    fn widths_match_reference() {
        for (w, nav, list, reader) in [
            (1280., 182., 385., 702.),
            (1024., 182., 308., 523.),
            (800., 155., 235., 399.),
            (720., 56., 242., 411.),
            (680., 0., 680., 680.),
            (465., 0., 465., 465.),
        ] {
            assert_eq!(Layout::new(w, false), Layout { nav, list, reader });
        }
        for (w, n) in [
            (681., 56.),
            (779., 56.),
            (780., 155.),
            (885., 155.),
            (886., 182.),
        ] {
            assert_eq!(Layout::new(w, false).nav, n)
        }
    }
    #[test]
    fn delayed_commands_cannot_cross_accounts_or_change_saved_drafts() {
        let mut s = Session::local();
        assert_eq!(s.active().selected, None);
        s.dispatch(0, Open(0));
        s.dispatch(0, Reply(0));
        let id = s.active().selected.unwrap();
        s.dispatch(0, Edit(id, Field::Body, "private".into()));
        s.switch(1);
        s.dispatch(1, Open(0));
        s.dispatch(0, Report(0));
        s.dispatch(0, Reply(0));
        assert_eq!(s.active().selected, Some(0));
        assert_eq!(s.active().confirmation, None);
        s.switch(0);
        s.dispatch(0, Edit(id, Field::Body, "stale".into()));
        assert_eq!(s.active().items[id].body, "private");
        assert_eq!(s.active().items[id].to, "jana.mala@studio.example");
        s.dispatch(2, Send(id));
        s.dispatch(2, Send(id));
        assert_eq!(s.active().items[id].folder, Folder::Sent);
        assert_eq!(s.active().items.len(), 10_001);
    }
    #[test]
    fn reporting_does_not_open_or_mark_read_and_requires_current_target() {
        let mut s = Session::local();
        s.dispatch(0, Report(1));
        s.dispatch(0, Cancel);
        assert_eq!(s.active().selected, None);
        assert!(s.active().items[1].mail.unread);
        s.dispatch(0, Confirm(1, true));
        assert_eq!(s.active().items[1].folder, Folder::Inbox);
        s.dispatch(0, Report(1));
        s.dispatch(0, Confirm(0, true));
        assert_eq!(s.active().items[0].folder, Folder::Inbox);
        s.dispatch(0, Confirm(1, false));
        assert_eq!(s.active().items[1].folder, Folder::Junk);
        assert_eq!(s.active().notice, Some(Notice::Moved));
        assert!(s.active().items[1].mail.unread);
    }
    #[test]
    fn reply_all_removes_self_duplicates_and_preserves_cc_without_bcc() {
        let mut s = Session::local();
        let a = &mut s.accounts[0];
        let own = a.address.to_uppercase();
        let item = a.item_mut(0);
        item.mail.to_recipients = vec![own.clone(), "a@example.test".into()];
        item.mail.cc_recipients = vec!["A@example.test".into(), own, "b@example.test".into()];
        item.mail.reply_to = vec!["service@example.test".into(), "SUPPORT@example.test".into()];
        item.bcc = "hidden@example.test".into();
        s.dispatch(0, Open(0));
        s.dispatch(0, Action::ReplyAll(0));
        let id = s.active().selected.unwrap();
        let draft = &s.active().items[id];
        assert!(draft.reply_all);
        assert_eq!(
            draft.to,
            "service@example.test; SUPPORT@example.test; a@example.test"
        );
        assert_eq!(draft.cc, "b@example.test");
        assert!(draft.bcc.is_empty() && !draft.mail.attachment);
        s.dispatch(0, Edit(id, Field::Body, "OK".into()));
        s.dispatch(0, Send(id));
        assert_eq!(s.active().notice, Some(Notice::Review));
        s.dispatch(0, Action::ApproveRecipients(id));
        s.dispatch(0, Edit(id, Field::Bcc, "other@example.test".into()));
        s.dispatch(0, Send(id));
        assert_eq!(s.active().notice, Some(Notice::Review));
        s.dispatch(0, Action::ApproveRecipients(id));
        s.dispatch(0, Send(id));
        assert_eq!(s.active().items[id].folder, Folder::Sent);
    }
    #[test]
    fn replies_and_forward_rebuild_visible_text_and_stop_on_quote_change() {
        for operation in [Reply(7), Action::ReplyAll(7), Action::Forward(7)] {
            let mut s = Session::local();
            let original = s.accounts[0].item_mut(7);
            original.body = "PRIVATE-CACHE".into();
            original.html = Some(Rc::new(crate::html::convert(
                "<p>Left<span hidden>PRIVATE</span>Right</p><a href='https://example.test/hidden'>Label</a>",
                Language::Cs,
            )));
            let forward = matches!(operation, Action::Forward(_));
            s.dispatch(0, Open(7));
            s.dispatch(0, operation);
            let id = s.active().selected.unwrap();
            let draft = &s.active().items[id];
            assert_eq!(draft.to.is_empty(), forward);
            assert!(!draft.quote.contains("PRIVATE") && !draft.quote.contains("https://"));
            assert!(draft.quote.contains("> Left\n> Right\n> Label"));
            if forward {
                s.dispatch(0, Edit(id, Field::To, "test@example.test".into()));
            }
            s.dispatch(0, Edit(id, Field::Body, "OK".into()));
            s.accounts[0].item_mut(id).quote.push_str("PRIVATE");
            s.dispatch(0, Send(id));
            assert_eq!(s.active().notice, Some(Notice::Changed));
            assert_eq!(s.active().items[id].folder, Folder::Drafts);
        }
    }
    #[test]
    fn reject_ambiguous_destinations_and_invisible_edits() {
        let mut s = Session::local();
        s.dispatch(0, Action::Write);
        let id = s.active().selected.unwrap();
        s.dispatch(0, Edit(id, Field::Body, "OK".into()));
        for addr in [
            "a@b,not-an-address",
            "a@b.test;A@b.test",
            "a@b.test\r\nBcc: other@c.test",
            "x@-abc.test",
            "a..b@test.example",
        ] {
            s.dispatch(0, Edit(id, Field::To, addr.into()));
            s.dispatch(0, Send(id));
            assert_eq!(s.active().notice, Some(Notice::Missing));
        }
        s.dispatch(0, Edit(id, Field::To, "test@example.test".into()));
        s.dispatch(0, Edit(id, Field::Body, "A\u{200b}B".into()));
        s.dispatch(0, Send(id));
        assert_eq!(s.active().notice, Some(Notice::Changed));
    }
    #[test]
    fn search_and_sort_do_not_retarget_a_reply() {
        let mut s = Session::local();
        s.dispatch(0, Search("ÚČTÁRNA".into()));
        assert_eq!(s.active().visible.as_slice(), [1]);
        s.dispatch(0, Open(1));
        s.dispatch(0, Action::Reverse);
        s.dispatch(0, Reply(1));
        let i = s.active().selected.unwrap();
        assert_eq!(s.active().items[i].to, "kontrola@jina-domena.example");
        s.dispatch(0, Send(i));
        assert_eq!(s.active().notice, Some(Notice::Missing));
    }
}
