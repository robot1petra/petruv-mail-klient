use chrono::{DateTime, Local};

#[derive(Clone)]
pub struct Snapshot {
    pub id: String,
    pub address: String,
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
    pub attachment: bool,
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
}
