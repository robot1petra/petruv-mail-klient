//! A session-only inbox watch. No subjects, senders, bodies or URLs.
use super::*;
use crate::graph::Arrival;
use std::{
    collections::HashSet,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Cursor {
    started: bool,
    newest: Option<chrono::DateTime<chrono::Utc>>,
    ids: HashSet<String>,
}

impl Cursor {
    fn observe(&mut self, rows: Vec<Arrival>) -> bool {
        let notify = self.started;
        self.started = true;
        let Some(latest) = rows.iter().map(|r| r.received).max() else {
            return false;
        };
        if self.newest.is_some_and(|old| latest < old) {
            return false;
        }
        if self.newest != Some(latest) {
            self.newest = Some(latest);
            self.ids.clear();
        }
        let mut changed = false;
        for row in rows {
            if row.received == latest && self.ids.len() < 1000 {
                changed |= self.ids.insert(row.id);
            }
        }
        notify && changed
    }
}

pub(super) struct Watch {
    pub id: u64,
    cursor: Cursor,
    timer: Option<ComponentTimer>,
    task: Option<ComponentTask>,
    pub pending: bool,
    pub failed: bool,
    pub opening: bool,
}

impl Watch {
    pub fn start(cx: &ComponentContext<Client>, account: Account) -> Self {
        let mut watch = Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            cursor: Cursor::default(),
            timer: None,
            task: None,
            pending: false,
            failed: false,
            opening: false,
        };
        watch.poll(cx, account);
        watch
    }
    pub fn poll(&mut self, cx: &ComponentContext<Client>, account: Account) {
        if self.task.is_some() {
            return;
        }
        self.timer = None;
        let id = self.id;
        let first = !self.cursor.started;
        self.task = Some(cx.spawn_background(move |stop| {
            if stop.is_cancelled() {
                return Command::Ignore;
            }
            Command::Network(Request::Arrivals(id, account.arrivals(first)))
        }));
    }
    pub fn finish(
        &mut self,
        cx: &ComponentContext<Client>,
        result: Result<Vec<Arrival>, GraphError>,
        lang: Language,
    ) {
        if self.task.take().is_none() {
            return;
        }
        self.failed = result.is_err();
        let delay = match result {
            Ok(rows) => {
                if self.cursor.observe(rows) {
                    self.opening = false;
                    if !self.pending {
                        self.pending = true;
                        let _ = cx.root().request_notification(AutomationNotification::new(
                            lang.pick("Nová zpráva", "New message"),
                        ));
                    }
                }
                if cx.input().offline_test { 2 } else { 60 }
            }
            Err(GraphError::Access | GraphError::WrongAccount | GraphError::Unauthorized) => {
                self.pending = false;
                return;
            }
            Err(_) => 300,
        };
        let id = self.id;
        self.timer = Some(cx.set_local_timeout(Duration::from_secs(delay), move || {
            Command::Network(Request::PollInbox(id))
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: &str, t: i64) -> Arrival {
        Arrival {
            id: id.into(),
            received: chrono::DateTime::from_timestamp(t, 0).unwrap(),
        }
    }
    #[test]
    fn initial_messages_removals_reordering_and_repeated_pages_are_silent() {
        let mut cursor = Cursor::default();
        assert!(!cursor.observe(vec![row("a", 2), row("b", 2)]));
        assert!(!cursor.observe(vec![row("b", 2), row("a", 2)]));
        assert!(!cursor.observe(vec![]));
        assert!(!cursor.observe(vec![row("older", 1)]));
        assert!(!cursor.observe(vec![row("a", 2)]));
        assert!(cursor.observe(vec![row("c", 2), row("b", 2)]));
        assert!(!cursor.observe(vec![row("b", 2), row("c", 2)]));
        assert!(cursor.observe(vec![row("d", 3), row("e", 4)]));
        assert!(!cursor.observe(vec![row("d", 3)]));
    }
    #[test]
    fn first_arrival_after_empty_inbox_notifies_once() {
        let mut cursor = Cursor::default();
        assert!(!cursor.observe(vec![]));
        assert!(cursor.observe(vec![row("a", 1)]));
        assert!(!cursor.observe(vec![row("a", 1)]));
    }
}
