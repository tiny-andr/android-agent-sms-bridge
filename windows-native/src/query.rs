//! Paged, filtered views over the message store.
//!
//! The old shell serialised up to 20,000 messages into every snapshot. The
//! native UI asks for one small page at a time instead and keeps counts in
//! Rust; the matching rules mirror `messageMatchesView` / `buildConversations`
//! in the old app.js.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::core::store::{MessageRow, Store};

/// Upper bound on one message page: the UI only ever renders a screenful.
pub const MAX_PAGE_LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    All,
    Inbox,
    Sent,
    Unread,
}

impl ViewMode {
    pub const ALL_MODES: [ViewMode; 4] = [
        ViewMode::All,
        ViewMode::Inbox,
        ViewMode::Sent,
        ViewMode::Unread,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ViewMode::All => "all",
            ViewMode::Inbox => "inbox",
            ViewMode::Sent => "sent",
            ViewMode::Unread => "unread",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ViewFilter {
    pub mode: ViewMode,
    pub phone_id: Option<String>,
    pub query: String,
    pub sim: Option<String>,
    /// Conversation drill-down: only rows for this address.
    pub address: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MessagePage {
    pub total: usize,
    pub rows: Vec<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewCounts {
    pub all: usize,
    pub inbox: usize,
    pub sent: usize,
    pub unread: usize,
}

impl ViewCounts {
    pub fn for_mode(&self, mode: ViewMode) -> usize {
        match mode {
            ViewMode::All => self.all,
            ViewMode::Inbox => self.inbox,
            ViewMode::Sent => self.sent,
            ViewMode::Unread => self.unread,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationSummary {
    pub address: String,
    pub last_body: String,
    pub last_date: i64,
    pub last_type: String,
    pub unread: usize,
    pub count: usize,
    pub phone_ids: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ConversationPage {
    pub total: usize,
    pub rows: Vec<ConversationSummary>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimOption {
    pub key: String,
    pub slot: i64,
    pub number: String,
    pub count: usize,
}

fn text<'a>(message: &'a MessageRow, key: &str) -> &'a str {
    message.text(key)
}

fn date_of(message: &MessageRow) -> i64 {
    message.date
}

fn sim_digits(number: &str) -> String {
    let digits: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix("86") {
        if rest.len() == 11 && rest.starts_with('1') {
            return rest.to_string();
        }
    }
    digits
}

/// Same key as `simKeyOf` in app.js: physical slot first, number fallback.
pub fn sim_key_of(message: &MessageRow) -> Option<String> {
    if message.slot >= 0 {
        return Some(format!("slot:{}", message.slot));
    }
    let number = text(message, "simNumber");
    if !number.is_empty() {
        return Some(format!("num:{}", sim_digits(number)));
    }
    None
}

pub fn is_unread(message: &MessageRow) -> bool {
    message.kind.as_ref() == "inbox" && !message.read && !message.seen
}

fn in_scope(phone_id: &str, message: &MessageRow, filter: &ViewFilter) -> bool {
    if text(message, "type") == "draft" {
        return false;
    }
    if let Some(wanted) = filter.phone_id.as_deref() {
        if phone_id != wanted {
            return false;
        }
    }
    if let Some(sim) = filter.sim.as_deref() {
        if sim_key_of(message).as_deref() != Some(sim) {
            return false;
        }
    }
    true
}

pub fn message_matches(phone_id: &str, message: &MessageRow, filter: &ViewFilter) -> bool {
    if !in_scope(phone_id, message, filter) {
        return false;
    }
    match filter.mode {
        ViewMode::All => {}
        ViewMode::Inbox if text(message, "type") != "inbox" => return false,
        ViewMode::Sent if text(message, "type") != "sent" => return false,
        ViewMode::Unread if !is_unread(message) => return false,
        _ => {}
    }
    if let Some(address) = filter.address.as_deref() {
        if text(message, "address") != address {
            return false;
        }
    }
    let needle = filter.query.trim().to_lowercase();
    if !needle.is_empty()
        && !text(message, "address").to_lowercase().contains(&needle)
        && !text(message, "body").to_lowercase().contains(&needle)
    {
        return false;
    }
    true
}

fn row_with_phone(phone_id: &str, message: &MessageRow) -> Value {
    let mut row = message.to_value();
    if let Some(obj) = row.as_object_mut() {
        obj.insert("phoneId".into(), json!(phone_id));
    }
    row
}

pub fn query_page(
    store: &Store,
    filter: &ViewFilter,
    offset: usize,
    limit: usize,
) -> MessagePage {
    let limit = limit.min(MAX_PAGE_LIMIT);
    let mut hits: Vec<(&str, &MessageRow)> = Vec::new();
    store.for_each_message(|phone_id, message| {
        if message_matches(phone_id, message, filter) {
            hits.push((phone_id, message));
        }
    });
    hits.sort_by(|a, b| date_of(b.1).cmp(&date_of(a.1)));
    let total = hits.len();
    let rows = if offset >= total || limit == 0 {
        Vec::new()
    } else {
        hits[offset..(offset + limit).min(total)]
            .iter()
            .map(|(phone_id, message)| row_with_phone(phone_id, message))
            .collect()
    };
    MessagePage { total, rows }
}

/// Sidebar badge numbers: current phone+SIM scope, ignoring search and mode.
pub fn view_counts(store: &Store, filter: &ViewFilter) -> ViewCounts {
    let mut counts = ViewCounts::default();
    store.for_each_message(|phone_id, message| {
        if !in_scope(phone_id, message, filter) {
            return;
        }
        counts.all += 1;
        if text(message, "type") == "inbox" {
            counts.inbox += 1;
        }
        if text(message, "type") == "sent" {
            counts.sent += 1;
        }
        if is_unread(message) {
            counts.unread += 1;
        }
    });
    counts
}

pub fn conversation_page(
    store: &Store,
    filter: &ViewFilter,
    offset: usize,
    limit: usize,
) -> ConversationPage {
    let limit = limit.min(MAX_PAGE_LIMIT);
    let mut map: HashMap<String, ConversationSummary> = HashMap::new();
    store.for_each_message(|phone_id, message| {
        if !message_matches(phone_id, message, filter) {
            return;
        }
        let address = match text(message, "address") {
            "" => "未知号码".to_string(),
            value => value.to_string(),
        };
        let summary = map.entry(address.clone()).or_insert_with(|| ConversationSummary {
            address,
            last_body: String::new(),
            last_date: i64::MIN,
            last_type: String::new(),
            unread: 0,
            count: 0,
            phone_ids: Vec::new(),
        });
        summary.count += 1;
        if is_unread(message) {
            summary.unread += 1;
        }
        let date = date_of(message);
        if date >= summary.last_date {
            summary.last_date = date;
            summary.last_body = text(message, "body").to_string();
            summary.last_type = text(message, "type").to_string();
        }
        if !summary.phone_ids.iter().any(|id| id == phone_id) {
            summary.phone_ids.push(phone_id.to_string());
        }
    });
    let mut rows: Vec<ConversationSummary> = map.into_values().collect();
    rows.sort_by(|a, b| b.last_date.cmp(&a.last_date));
    let total = rows.len();
    let rows = if offset >= total || limit == 0 {
        Vec::new()
    } else {
        rows[offset..(offset + limit).min(total)].to_vec()
    };
    ConversationPage { total, rows }
}

/// Distinct SIM filters for the current phone scope. Counts follow the active
/// mode, like the old `simOptions()`.
pub fn sim_options(store: &Store, filter: &ViewFilter) -> Vec<SimOption> {
    let mut map: HashMap<String, SimOption> = HashMap::new();
    store.for_each_message(|phone_id, message| {
        if let Some(wanted) = filter.phone_id.as_deref() {
            if phone_id != wanted {
                return;
            }
        }
        let Some(key) = sim_key_of(message) else {
            return;
        };
        if text(message, "type") == "draft" {
            return;
        }
        let slot = message.slot;
        let number = text(message, "simNumber").to_string();
        let entry = map.entry(key.clone()).or_insert_with(|| SimOption {
            key,
            slot,
            number: number.clone(),
            count: 0,
        });
        if entry.number.is_empty() && !number.is_empty() {
            entry.number = number;
        }
        let mode_ok = match filter.mode {
            ViewMode::All => true,
            ViewMode::Inbox => text(message, "type") == "inbox",
            ViewMode::Sent => text(message, "type") == "sent",
            ViewMode::Unread => is_unread(message),
        };
        if mode_ok {
            entry.count += 1;
        }
    });
    let mut options: Vec<SimOption> = map.into_values().collect();
    options.sort_by_key(|option| option.slot);
    options
}
