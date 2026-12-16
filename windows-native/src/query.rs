//! Paged, filtered views over the message store.
//!
//! The old shell serialised up to 20,000 messages into every snapshot. The
//! native UI asks for one small page at a time instead and keeps counts in
//! Rust; the matching rules mirror `messageMatchesView` / `buildConversations`
//! in the old app.js.

use std::collections::HashMap;

use chrono::{DateTime, Duration as ChronoDuration, Local, TimeZone};
use serde_json::{json, Value};

use crate::core::store::{MessageRow, Store};

/// Upper bound on one message page: the UI only ever renders a screenful.
pub const MAX_PAGE_LIMIT: usize = 200;

/// Date window offered in the conversation list toolbar. Bounds are local
/// calendar days; [`DateRange::default`] is [`DateRange::All`] so the query
/// API stays neutral, while the app reads its persisted setting with a
/// "today" fallback through [`DateRange::from_setting`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateRange {
    #[default]
    All,
    Today,
    ThreeDays,
    SevenDays,
    ThirtyDays,
}

impl DateRange {
    /// Dropdown order: broadest first, then the narrower defaults.
    pub const OPTIONS: [DateRange; 5] = [
        DateRange::All,
        DateRange::Today,
        DateRange::ThreeDays,
        DateRange::SevenDays,
        DateRange::ThirtyDays,
    ];

    pub fn key(self) -> &'static str {
        match self {
            DateRange::All => "all",
            DateRange::Today => "today",
            DateRange::ThreeDays => "3d",
            DateRange::SevenDays => "7d",
            DateRange::ThirtyDays => "30d",
        }
    }

    /// Chinese dictionary key and visible label in the default language.
    pub fn label(self) -> &'static str {
        match self {
            DateRange::All => "全部日期",
            DateRange::Today => "当天",
            DateRange::ThreeDays => "三天内",
            DateRange::SevenDays => "一周内",
            DateRange::ThirtyDays => "一个月内",
        }
    }

    /// Reads `settings.dateRange`. Missing, unknown or malformed values fall
    /// back to "today"; an explicit "all" stays "all" on every later launch.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "all" => DateRange::All,
            "today" => DateRange::Today,
            "3d" => DateRange::ThreeDays,
            "7d" => DateRange::SevenDays,
            "30d" => DateRange::ThirtyDays,
            _ => DateRange::Today,
        }
    }

    /// Inclusive lower / exclusive upper bounds in Unix milliseconds.
    /// `None` on both sides means every date is allowed.
    pub fn bounds_ms(self, now: DateTime<Local>) -> (Option<i64>, Option<i64>) {
        let days_back: i64 = match self {
            DateRange::All => return (None, None),
            DateRange::Today => 0,
            DateRange::ThreeDays => 2,
            DateRange::SevenDays => 6,
            DateRange::ThirtyDays => 29,
        };
        let today = now.date_naive();
        let start_day = today - ChronoDuration::days(days_back);
        let end_day = today + ChronoDuration::days(1);
        (Some(local_midnight_ms(start_day)), Some(local_midnight_ms(end_day)))
    }
}

fn local_midnight_ms(date: chrono::NaiveDate) -> i64 {
    let naive = date
        .and_hms_opt(0, 0, 0)
        .expect("midnight always exists on a valid date");
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|value| value.timestamp_millis())
        .unwrap_or_else(|| naive.and_utc().timestamp_millis())
}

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
    /// Local calendar-day window shared by counts, conversations and pages.
    pub date_range: DateRange,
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

/// Newest first: later date first, and equal timestamps break by the larger
/// message id first so every paged view shares one total order.
fn newer_first(a: &MessageRow, b: &MessageRow) -> std::cmp::Ordering {
    date_of(b)
        .cmp(&date_of(a))
        .then_with(|| b.id.cmp(&a.id))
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

/// Resolved local-day window for one query call. Resolving once per call keeps
/// a scan consistent even if the clock crosses midnight halfway through it.
#[derive(Clone, Copy, Debug)]
struct DateBounds {
    start_ms: Option<i64>,
    end_ms: Option<i64>,
}

impl DateBounds {
    fn for_filter(filter: &ViewFilter) -> Self {
        let (start_ms, end_ms) = filter.date_range.bounds_ms(Local::now());
        Self { start_ms, end_ms }
    }

    fn contains(&self, date_ms: i64) -> bool {
        self.start_ms.is_none_or(|start| date_ms >= start)
            && self.end_ms.is_none_or(|end| date_ms < end)
    }
}

fn in_scope(
    phone_id: &str,
    message: &MessageRow,
    filter: &ViewFilter,
    bounds: DateBounds,
) -> bool {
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
    bounds.contains(date_of(message))
}

fn message_matches_at(
    phone_id: &str,
    message: &MessageRow,
    filter: &ViewFilter,
    bounds: DateBounds,
) -> bool {
    if !in_scope(phone_id, message, filter, bounds) {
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

pub fn message_matches(phone_id: &str, message: &MessageRow, filter: &ViewFilter) -> bool {
    message_matches_at(phone_id, message, filter, DateBounds::for_filter(filter))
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
    let bounds = DateBounds::for_filter(filter);
    let mut hits: Vec<(&str, &MessageRow)> = Vec::new();
    store.for_each_message_ref(|phone_id, message| {
        if message_matches_at(phone_id, message, filter, bounds) {
            hits.push((phone_id, message));
        }
    });
    hits.sort_by(|a, b| newer_first(a.1, b.1));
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

/// Visits a page of matching messages without building JSON rows.
///
/// `offset` counts from the newest message at the top, exactly like
/// [`query_page`]. Rows are visited in display order (newest first) and the
/// visitor receives each row's zero-based display index plus the typed row,
/// which keeps a 20,000 message pre-measure pass free of the JSON
/// allocations that `query_page` would need. Returns the total row count.
pub fn visit_message_page(
    store: &Store,
    filter: &ViewFilter,
    offset: usize,
    limit: usize,
    mut visit: impl FnMut(usize, &MessageRow),
) -> usize {
    let bounds = DateBounds::for_filter(filter);
    let mut hits: Vec<&MessageRow> = Vec::new();
    store.for_each_message_ref(|phone_id, message| {
        if message_matches_at(phone_id, message, filter, bounds) {
            hits.push(message);
        }
    });
    hits.sort_by(|a, b| newer_first(a, b));
    let total = hits.len();
    if offset < total && limit > 0 {
        let end = (offset + limit).min(total);
        for (position, message) in hits[offset..end].iter().enumerate() {
            visit(offset + position, message);
        }
    }
    total
}

/// Sidebar badge numbers: current phone+SIM+date scope, ignoring search and
/// mode.
pub fn view_counts(store: &Store, filter: &ViewFilter) -> ViewCounts {
    let bounds = DateBounds::for_filter(filter);
    let mut counts = ViewCounts::default();
    store.for_each_message(|phone_id, message| {
        if !in_scope(phone_id, message, filter, bounds) {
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
    let bounds = DateBounds::for_filter(filter);
    let mut map: HashMap<String, ConversationSummary> = HashMap::new();
    store.for_each_message(|phone_id, message| {
        if !message_matches_at(phone_id, message, filter, bounds) {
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

/// Distinct SIM filters for the current phone scope. Every card seen in that
/// scope stays listed even when the active date window or mode gives it a
/// zero count: hiding a slot would look like the phone lost the card.
pub fn sim_options(store: &Store, filter: &ViewFilter) -> Vec<SimOption> {
    let bounds = DateBounds::for_filter(filter);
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
        if mode_ok && bounds.contains(date_of(message)) {
            entry.count += 1;
        }
    });
    let mut options: Vec<SimOption> = map.into_values().collect();
    options.sort_by_key(|option| option.slot);
    options
}
