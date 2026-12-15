//! Sync engine — pulls SMS from paired phones into the local cache.
//!
//! Ported 1:1 from the Electron build's `src/core/sync.js`.
//!
//! Two modes:
//!   full        re-read the last N days (used on first sync / manual deep sync)
//!   incremental only messages with _id > lastSmsId (cheap, the default)
//!
//! The phone clamps `days`/`limit` server-side and allows 60 req/min per client,
//! so we page with limit=200 and stay well under that.

use serde_json::{json, Map, Value};

use crate::smsbridge::{BridgeClient, BridgeError, SmsQuery};
use crate::store::{now_ms, Store};
use crate::i18n::t;

pub const PAGE_SIZE: i64 = 200;
pub const MAX_PAGES: usize = 20;

/// Result of one successful sync. `new_inbox` holds the *fresh* inbox rows
/// that deserve a desktop toast; the first sync of a phone (and any phone that
/// never synced before) only establishes the notification watermark, so its
/// `new_inbox` is empty.
#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub added: u64,
    pub updated: u64,
    pub total: u64,
    pub fetched: u64,
    pub last_sms_id: i64,
    pub new_inbox: Vec<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct SyncOptions {
    pub full: bool,
    pub days: Option<i64>,
    pub since_id: Option<i64>,
}

/// `normalize(row)` from sync.js — the shape cached in `messages.json`.
pub fn normalize(row: &Value) -> Value {
    let get = |k: &str| row.get(k).cloned().unwrap_or(Value::Null);
    let truthy_string = |v: Value| match v {
        Value::String(s) => s,
        _ => String::new(),
    };
    let truthy_number = |v: Value| match v {
        Value::Number(n) => Value::Number(n),
        _ => json!(0),
    };

    let mut out = Map::new();
    out.insert("id".into(), get("id"));
    out.insert("address".into(), json!(truthy_string(get("address"))));
    out.insert("body".into(), json!(truthy_string(get("body"))));
    out.insert("date".into(), truthy_number(get("date")));
    out.insert(
        "type".into(),
        match get("type") {
            Value::String(s) if !s.is_empty() => json!(s),
            _ => json!("inbox"),
        },
    );
    out.insert(
        "slot".into(),
        match get("slot") {
            Value::Number(n) => json!(n),
            _ => json!(-1),
        },
    );
    out.insert(
        "subId".into(),
        match row.get("sub_id") {
            Some(Value::Null) | None => json!(0),
            Some(v) => v.clone(),
        },
    );
    out.insert("carrier".into(), json!(truthy_string(get("carrier"))));
    out.insert("simNumber".into(), json!(truthy_string(get("sim_number"))));
    out.insert(
        "read".into(),
        json!(match get("read") {
            Value::Bool(b) => b,
            Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
            Value::String(s) => !s.is_empty(),
            _ => false,
        }),
    );
    Value::Object(out)
}

fn row_id(row: &Value) -> i64 {
    row.get("id")
        .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)))
        .unwrap_or(0)
}

/// Notification watermark stored on a phone record (`notifySmsId`).
///
///  - `Some(mark)` — the phone has a watermark; only inbox rows with `id > mark`
///    are "new".
///  - `None` — this phone has never synced (fresh pairing / import): the next
///    sync is a baseline and must not notify about the backfilled history.
///
/// Phones upgraded from builds without `notifySmsId` already have a sync
/// history (`lastSyncAt > 0`), so their existing `lastSmsId` acts as the
/// watermark and only genuinely newer messages notify.
pub fn notify_baseline(phone: &Value, since_id: i64) -> Option<i64> {
    let mark = phone.get("notifySmsId").and_then(|v| v.as_i64());
    if mark.is_some() {
        return mark;
    }
    let synced_before = phone
        .get("lastSyncAt")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        > 0;
    if synced_before {
        Some(since_id)
    } else {
        None
    }
}

/// Inbox rows newer than the watermark. `baseline == None` means this sync is
/// the baseline, so nothing is considered new.
pub fn pick_new_inbox(normalized: &[Value], baseline: Option<i64>) -> Vec<Value> {
    let Some(mark) = baseline else {
        return Vec::new();
    };
    let mut fresh: Vec<Value> = normalized
        .iter()
        .filter(|row| row.get("type").and_then(|v| v.as_str()) == Some("inbox"))
        .filter(|row| row_id(row) > mark)
        .cloned()
        .collect();
    fresh.sort_by_key(row_id);
    fresh
}

/// Watermark after a successful sync: never moves backwards.
pub fn next_notify_mark(baseline: Option<i64>, max_id: i64) -> i64 {
    baseline.map(|mark| mark.max(max_id)).unwrap_or(max_id)
}

fn fetch_pages(
    client: &BridgeClient,
    base: SyncOptions,
    mut on_page: impl FnMut(usize, &Value),
) -> Result<Vec<Value>, BridgeError> {
    let mut rows: Vec<Value> = Vec::new();
    for page in 0..MAX_PAGES {
        let mut query = SmsQuery::new(PAGE_SIZE);
        query.box_ = "all".into();
        query.days = base.days;
        query.since_id = base.since_id;
        query.offset = (page as i64) * PAGE_SIZE;
        let res = client.sms(&query)?;
        let list: Vec<Value> = res
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let short = (list.len() as i64) < PAGE_SIZE;
        rows.extend(list);
        on_page(rows.len(), &res);
        if short {
            break;
        }
    }
    Ok(rows)
}

#[derive(Debug, Clone)]
pub enum SyncProgress {
    Fetching {
        phone_id: String,
        mode: &'static str,
        count: usize,
    },
    Done {
        phone_id: String,
        added: u64,
        updated: u64,
        total: u64,
    },
}

/// The full one-phone sync. Progress callbacks mirror the `sync:progress`
/// event payload (`phase` = fetching|done) so the UI renders the same text.
pub fn sync_phone(
    store: &mut Store,
    phone_id: &str,
    opts: SyncOptions,
    mut on_progress: impl FnMut(SyncProgress),
) -> Result<SyncOutcome, BridgeError> {
    let phone = store
        .phone_raw(phone_id)
        .ok_or_else(|| BridgeError::new(t("手机不存在", &[])))?;
    let token = store.token_of(phone_id);
    if token.is_empty() {
        return Err(BridgeError::new(t("这台手机还没有配对凭据，请重新配对", &[])));
    }

    let url = phone.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let client_id = phone
        .get("clientId")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let cert_pem = phone.get("certPem").and_then(|v| v.as_str());
    let client = BridgeClient::new(url, client_id, &token, cert_pem)?;

    let since_id = phone
        .get("lastSmsId")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    // Rows cached before 1.1.0 have no simNumber, and an incremental sync would
    // never backfill them. Do one full pass per phone and remember it.
    let sim_backfilled = phone
        .get("simBackfilled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let needs_backfill = !sim_backfilled && store.message_count(phone_id) > 0;
    let mode = if opts.full || since_id == 0 || needs_backfill {
        "full"
    } else {
        "incremental"
    };

    let days = if mode == "full" {
        let fallback = store.setting_num("pullDays", 30.0) as i64;
        let value = opts.days.unwrap_or(fallback);
        if value == 0 {
            30
        } else {
            value
        }
    } else {
        0
    };

    let base = SyncOptions {
        full: mode == "full",
        days: if mode == "full" { Some(days) } else { None },
        ..Default::default()
    };

    on_progress(SyncProgress::Fetching {
        phone_id: phone_id.to_string(),
        mode,
        count: 0,
    });
    let rows = fetch_pages(&client, base, |n, _res| {
        on_progress(SyncProgress::Fetching {
            phone_id: phone_id.to_string(),
            mode,
            count: n,
        });
    })?;
    let normalized: Vec<Value> = rows.iter().map(normalize).collect();

    let result = store.upsert_messages(phone_id, &normalized);
    let max_id = normalized
        .iter()
        .map(row_id)
        .chain(std::iter::once(since_id))
        .max()
        .unwrap_or(since_id);

    // Desktop toast bookkeeping. `baseline == None` is the first successful
    // sync of this phone: remember the highest id, notify about nothing.
    // The watermark lives in the phone record, so even syncs that never reach
    // `after_sync` (pairing backfill, manual import) still establish it.
    let baseline = notify_baseline(&phone, since_id);
    let new_inbox = pick_new_inbox(&normalized, baseline);
    let notify_mark = next_notify_mark(baseline, max_id);

    let mut patch = Map::new();
    patch.insert("lastSmsId".into(), json!(max_id));
    patch.insert("notifySmsId".into(), json!(notify_mark));
    patch.insert("lastSyncAt".into(), json!(now_ms()));
    patch.insert("lastError".into(), json!(""));
    patch.insert("lastMode".into(), json!(mode));
    patch.insert("simBackfilled".into(), json!(true));
    let _ = store.update_phone(phone_id, &patch);

    on_progress(SyncProgress::Done {
        phone_id: phone_id.to_string(),
        added: result.added,
        updated: result.updated,
        total: result.total,
    });

    Ok(SyncOutcome {
        added: result.added,
        updated: result.updated,
        total: result.total,
        fetched: normalized.len() as u64,
        last_sms_id: max_id,
        new_inbox,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_matches_sync_js() {
        let raw = json!({
            "id": 7,
            "address": "10086",
            "body": "hi",
            "date": 1700000000000i64,
            "type": "inbox",
            "slot": 1,
            "sub_id": 2,
            "carrier": "中国电信",
            "sim_number": "+86138",
            "read": true,
            "date_iso": "2026-11-04 22:46:40",
            "extra": "dropped"
        });
        let row = normalize(&raw);
        let keys: Vec<&str> = row.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "id", "address", "body", "date", "type", "slot", "subId", "carrier", "simNumber",
                "read"
            ],
            "field order and dropped fields must match sync.js"
        );
        assert_eq!(row["subId"], json!(2));
        assert_eq!(row["simNumber"], json!("+86138"));

        let sparse = normalize(&json!({ "id": 8 }));
        assert_eq!(sparse["slot"], json!(-1), "non-numeric slot → -1");
        assert_eq!(sparse["subId"], json!(0), "missing sub_id → 0");
        assert_eq!(sparse["type"], json!("inbox"));
        assert_eq!(sparse["read"], json!(false));
    }

    fn inbox(id: i64, address: &str) -> Value {
        json!({ "id": id, "address": address, "body": format!("msg {id}"), "date": 1700000000000i64 + id, "type": "inbox", "slot": 0, "subId": 0, "carrier": "", "simNumber": "", "read": false })
    }

    #[test]
    fn fresh_phone_first_sync_is_baseline_only() {
        // No watermark, never synced: even a "full" history fetch is silent.
        let phone = json!({ "id": "p1", "lastSmsId": 0, "lastSyncAt": 0 });
        let baseline = notify_baseline(&phone, 0);
        assert_eq!(baseline, None);
        let rows = vec![inbox(105, "10086"), inbox(104, "10010")];
        assert!(pick_new_inbox(&rows, baseline).is_empty());
        assert_eq!(next_notify_mark(baseline, 105), 105);
    }

    #[test]
    fn empty_first_sync_still_establishes_watermark() {
        // First sync returns no rows at all: mark becomes 0 and must count as
        // "known", so the very first real SMS (id 1) notifies next time.
        let phone = json!({ "id": "p1", "lastSmsId": 0, "lastSyncAt": 0 });
        let baseline = notify_baseline(&phone, 0);
        assert_eq!(baseline, None);
        let mark = next_notify_mark(baseline, 0);
        let phone_after = json!({ "notifySmsId": mark, "lastSyncAt": 1700000001000i64, "lastSmsId": mark });
        let next = notify_baseline(&phone_after, 0);
        assert_eq!(next, Some(0));
        let fresh = pick_new_inbox(&[inbox(1, "10086")], next);
        assert_eq!(fresh.len(), 1);
        assert_eq!(row_id(&fresh[0]), 1);
    }

    #[test]
    fn later_sync_only_notifies_about_new_inbox_rows() {
        let phone = json!({ "id": "p1", "notifySmsId": 100, "lastSmsId": 100, "lastSyncAt": 1700000000000i64 });
        let baseline = notify_baseline(&phone, 100);
        assert_eq!(baseline, Some(100));
        let rows = vec![
            inbox(103, "10086"),
            json!({ "id": 102, "address": "10086", "body": "sent", "type": "sent" }),
            inbox(101, "10010"),
            inbox(100, "10086"), // already known before the watermark
            inbox(99, "10086"),
        ];
        let fresh = pick_new_inbox(&rows, baseline);
        let ids: Vec<i64> = fresh.iter().map(row_id).collect();
        assert_eq!(ids, vec![101, 103], "sorted ascending, inbox only, id > mark");
        assert_eq!(next_notify_mark(baseline, 103), 103);
    }

    #[test]
    fn full_resync_does_not_repeat_notifications() {
        // Manual deep sync re-reads 30 days: old rows are <= mark, silent.
        let phone = json!({ "id": "p1", "notifySmsId": 500, "lastSmsId": 500, "lastSyncAt": 1700000000000i64 });
        let baseline = notify_baseline(&phone, 500);
        let rows: Vec<Value> = (400..=500).map(|i| inbox(i, "10086")).collect();
        assert!(pick_new_inbox(&rows, baseline).is_empty());
        // A deep sync that finds something newer does notify, once; the mark
        // then moves up so an immediate resync stays quiet.
        let rows = vec![inbox(500, "10086"), inbox(501, "10086")];
        let fresh = pick_new_inbox(&rows, baseline);
        assert_eq!(fresh.len(), 1);
        assert_eq!(row_id(&fresh[0]), 501);
        let mark = next_notify_mark(baseline, 501);
        assert_eq!(mark, 501);
        let again = pick_new_inbox(&rows, Some(mark));
        assert!(again.is_empty());
        // Watermark never moves backwards even if the phone returns only old rows.
        assert_eq!(next_notify_mark(Some(501), 480), 501);
    }

    #[test]
    fn upgraded_phone_uses_existing_last_sms_id_as_watermark() {
        // Phone synced by an older build: no notifySmsId, but lastSyncAt > 0.
        let phone = json!({ "id": "p1", "lastSmsId": 100, "lastSyncAt": 1700000000000i64 });
        let baseline = notify_baseline(&phone, 100);
        assert_eq!(baseline, Some(100));
        assert!(pick_new_inbox(&[inbox(100, "10086")], baseline).is_empty());
        let fresh = pick_new_inbox(&[inbox(101, "10086")], baseline);
        assert_eq!(fresh.len(), 1);
        assert_eq!(next_notify_mark(baseline, 101), 101);
        // Explicit stored watermark wins over lastSmsId.
        let phone = json!({ "id": "p1", "notifySmsId": 100, "lastSmsId": 200, "lastSyncAt": 1700000000000i64 });
        assert_eq!(notify_baseline(&phone, 200), Some(100));
    }
}
