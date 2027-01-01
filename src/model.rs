use chrono::{DateTime, Local};

#[derive(Clone)]
pub struct Snapshot {
    pub id: String,
    pub address: String,
    pub reply_aliases: Vec<String>,
    pub messages: Vec<Message>,
    pub events: Vec<Event>,
}

#[derive(Clone)]
pub struct Message {
    pub id: String,
    pub subject: String,
    pub name: String,
    pub from: String,
    pub sender: String,
    pub reply_to: Vec<String>,
    pub to_recipients: Vec<String>,
    pub cc_recipients: Vec<String>,
    pub time: String,
    pub preview: String,
    pub unread: bool,
    // Missing metadata must not be interpreted as permission to mark read.
    pub read_receipt_requested: Option<bool>,
    pub attachment: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attendance {
    Organizer,
    Accepted,
    Tentative,
    Declined,
    Pending,
    Unknown,
}

impl Attendance {
    pub fn label(self, lang: crate::language::Language) -> Option<&'static str> {
        Some(match self {
            Self::Organizer => lang.pick("Organizujete", "Organizer"),
            Self::Accepted => lang.pick("Přijato", "Accepted"),
            Self::Tentative => lang.pick("Předběžně", "Tentative"),
            Self::Declined => lang.pick("Odmítnuto", "Declined"),
            Self::Pending => lang.pick("Bez odpovědi", "Not responded"),
            Self::Unknown => return None,
        })
    }
}

#[derive(Clone)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub all_day: bool,
    pub location: String,
    pub organizer: String,
    pub attendance: Attendance,
    pub original_start_zone: Option<String>,
    pub original_end_zone: Option<String>,
}
