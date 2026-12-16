//! Paged view tests: synthetic messages only, anonymous addresses.

use serde_json::json;
use windows_native::core::store::Store;
use windows_native::query::{
    conversation_page, query_page, sim_options, view_counts, ViewFilter, ViewMode,
};

fn store_for(name: &str) -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "windows-native-query-{}-{}-{}",
        name,
        std::process::id(),
        windows_native::core::store::now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::new(&dir);
    (store, dir)
}

fn message(id: i64, address: &str, body: &str, date: i64, kind: &str) -> serde_json::Value {
    json!({
        "id": id,
        "address": address,
        "body": body,
        "date": date,
        "type": kind,
        "slot": 0,
        "subId": 0,
        "carrier": "",
        "simNumber": "13800000000",
        "read": false
    })
}

fn seed(store: &mut Store) {
    store.upsert_messages(
        "p1",
        &[
            message(1, "10086", "hello 账单", 100, "inbox"),
            message(2, "10086", "world", 200, "inbox"),
            message(3, "BANK", "balance", 300, "sent"),
            message(4, "10086", "draft", 400, "draft"),
        ],
    );
    store.upsert_messages("p2", &[message(5, "555", "other phone", 250, "inbox")]);
    // mark message 2 read: it must no longer count as unread
    let mut all = store.messages_of("p1");
    for row in &mut all {
        if row["id"] == 2 {
            row["read"] = json!(true);
        }
        if row["id"] == 3 {
            row["slot"] = json!(1);
        }
    }
    store.upsert_messages("p1", &all);
}

#[test]
fn query_page_filters_by_mode_phone_query_and_sim() {
    let (mut store, dir) = store_for("filters");
    seed(&mut store);

    let all = ViewFilter::default();
    assert_eq!(query_page(&store, &all, 0, 500).total, 4);
    assert_eq!(query_page(&store, &all, 0, 500).rows.len(), 4);

    let p1 = ViewFilter {
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    let page = query_page(&store, &p1, 0, 2);
    assert_eq!(page.total, 3, "drafts are excluded");
    assert_eq!(page.rows.len(), 2);
    assert_eq!(page.rows[0]["id"], 3);
    assert_eq!(page.rows[0]["phoneId"], "p1");
    let page2 = query_page(&store, &p1, 2, 2);
    assert_eq!(page2.rows.len(), 1);
    assert_eq!(page2.rows[0]["id"], 1);

    let unread = ViewFilter {
        mode: ViewMode::Unread,
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    assert_eq!(query_page(&store, &unread, 0, 50).total, 1);

    let search = ViewFilter {
        query: "账单".into(),
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    assert_eq!(query_page(&store, &search, 0, 50).rows[0]["id"], 1);

    let sim = ViewFilter {
        sim: Some("slot:0".into()),
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    assert_eq!(query_page(&store, &sim, 0, 50).total, 2);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn view_counts_follow_the_phone_and_sim_scope_but_not_the_mode() {
    let (mut store, dir) = store_for("counts");
    seed(&mut store);
    let filter = ViewFilter {
        phone_id: Some("p1".into()),
        mode: ViewMode::Sent,
        ..Default::default()
    };
    let counts = view_counts(&store, &filter);
    assert_eq!(
        (counts.all, counts.inbox, counts.sent, counts.unread),
        (3, 2, 1, 1)
    );
    assert_eq!(counts.for_mode(ViewMode::Inbox), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conversation_page_groups_by_address_with_last_body_and_unread() {
    let (mut store, dir) = store_for("conversations");
    seed(&mut store);
    let p1 = ViewFilter {
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    let page = conversation_page(&store, &p1, 0, 50);
    assert_eq!(page.total, 2);
    assert_eq!(page.rows[0].address, "BANK");
    assert_eq!(page.rows[1].address, "10086");
    assert_eq!(page.rows[1].count, 2);
    assert_eq!(page.rows[1].unread, 1);
    assert_eq!(page.rows[1].last_body, "world");

    let address = ViewFilter {
        phone_id: Some("p1".into()),
        address: Some("10086".into()),
        ..Default::default()
    };
    assert_eq!(query_page(&store, &address, 0, 50).total, 2);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sim_options_list_slots_and_counts_for_the_active_mode() {
    let (mut store, dir) = store_for("sims");
    seed(&mut store);
    let filter = ViewFilter {
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    let options = sim_options(&store, &filter);
    assert_eq!(options.len(), 2);
    assert_eq!(options[0].key, "slot:0");
    assert_eq!(options[0].count, 2);
    assert_eq!(options[1].key, "slot:1");
    assert_eq!(options[1].count, 1);

    let sent = ViewFilter {
        mode: ViewMode::Sent,
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    assert_eq!(sim_options(&store, &sent)[1].count, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn page_limit_is_capped_at_200_rows() {
    let (mut store, dir) = store_for("cap");
    let rows: Vec<_> = (1..=300)
        .map(|id| message(id, "10086", "body", id, "inbox"))
        .collect();
    store.upsert_messages("p1", &rows);
    let page = query_page(&store, &ViewFilter::default(), 0, 10_000);
    assert_eq!(page.total, 300);
    assert_eq!(page.rows.len(), 200);
    let _ = std::fs::remove_dir_all(dir);
}
