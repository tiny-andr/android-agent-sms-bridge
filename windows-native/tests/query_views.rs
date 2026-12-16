//! Paged view tests: synthetic messages only, anonymous addresses.

use serde_json::json;
use windows_native::core::store::Store;
use windows_native::query::{
    conversation_page, query_page, sim_options, view_counts, visit_message_page, DateRange,
    ViewFilter, ViewMode,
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
fn typed_message_page_walk_matches_json_pagination() {
    let (mut store, dir) = store_for("walk");
    seed(&mut store);
    let filters = [
        ViewFilter::default(),
        ViewFilter {
            phone_id: Some("p1".into()),
            ..Default::default()
        },
        ViewFilter {
            mode: ViewMode::Unread,
            phone_id: Some("p1".into()),
            ..Default::default()
        },
        ViewFilter {
            query: "账单".into(),
            phone_id: Some("p1".into()),
            ..Default::default()
        },
        ViewFilter {
            sim: Some("slot:0".into()),
            phone_id: Some("p1".into()),
            ..Default::default()
        },
        ViewFilter {
            address: Some("10086".into()),
            phone_id: Some("p1".into()),
            ..Default::default()
        },
    ];
    for filter in &filters {
        for (offset, limit) in [(0, 0), (0, 1), (0, 2), (1, 2), (2, 2), (8, 4)] {
            let page = query_page(&store, filter, offset, limit);
            let mut walked = Vec::new();
            let total = visit_message_page(&store, filter, offset, limit, |index, row| {
                walked.push((index, row.to_value()));
            });
            assert_eq!(total, page.total);
            let newest_first: Vec<_> = page
                .rows
                .iter()
                .enumerate()
                .map(|(position, row)| {
                    let mut row = row.clone();
                    row.as_object_mut()
                        .expect("a message row is an object")
                        .remove("phoneId");
                    (offset + position, row)
                })
                .collect();
            assert_eq!(walked, newest_first);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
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

#[test]
fn date_range_bounds_are_local_calendar_days() {
    use chrono::{Local, TimeZone};

    let now = Local::now();
    assert_eq!(DateRange::All.bounds_ms(now), (None, None));
    let tomorrow = now.date_naive() + chrono::Duration::days(1);
    for (range, span_days) in [
        (DateRange::Today, 1),
        (DateRange::ThreeDays, 3),
        (DateRange::SevenDays, 7),
        (DateRange::ThirtyDays, 30),
    ] {
        let (Some(start), Some(end)) = range.bounds_ms(now) else {
            panic!("{range:?} must have finite bounds");
        };
        assert!(start < end, "{range:?}");
        let start_date = Local
            .timestamp_millis_opt(start)
            .single()
            .expect("local midnight")
            .date_naive();
        let end_date = Local
            .timestamp_millis_opt(end)
            .single()
            .expect("local midnight")
            .date_naive();
        let start_time = Local
            .timestamp_millis_opt(start)
            .single()
            .expect("local midnight")
            .time();
        assert_eq!(start_time, chrono::NaiveTime::MIN, "{range:?} starts at midnight");
        assert_eq!(end_date, tomorrow, "{range:?} ends at tomorrow's midnight");
        assert_eq!((end_date - start_date).num_days(), span_days, "{range:?}");
    }

    assert_eq!(DateRange::default(), DateRange::All);
    assert_eq!(DateRange::from_setting("all"), DateRange::All);
    assert_eq!(DateRange::from_setting("today"), DateRange::Today);
    assert_eq!(DateRange::from_setting("3d"), DateRange::ThreeDays);
    assert_eq!(DateRange::from_setting("7d"), DateRange::SevenDays);
    assert_eq!(DateRange::from_setting("30d"), DateRange::ThirtyDays);
    for missing_or_bad in ["", "forever", "TODAY"] {
        assert_eq!(
            DateRange::from_setting(missing_or_bad),
            DateRange::Today,
            "missing or malformed settings fall back to today"
        );
    }
}

#[test]
fn date_range_filters_pages_counts_conversations_and_sims() {
    use chrono::Local;

    let (mut store, dir) = store_for("date-range");
    let now = Local::now();
    let (today_start, today_end) = DateRange::Today.bounds_ms(now);
    let today_start = today_start.unwrap();
    let today_end = today_end.unwrap();
    let three_start = DateRange::ThreeDays.bounds_ms(now).0.unwrap();
    let week_start = DateRange::SevenDays.bounds_ms(now).0.unwrap();
    let month_start = DateRange::ThirtyDays.bounds_ms(now).0.unwrap();

    let rows = vec![
        message(1, "10086", "before three-day cutoff", three_start - 1, "inbox"),
        message(2, "10086", "exactly three-day cutoff", three_start, "inbox"),
        message(3, "10086", "yesterday last moment", today_start - 1, "inbox"),
        message(4, "10086", "today first moment", today_start, "inbox"),
        message(5, "10086", "today last moment", today_end - 1, "inbox"),
        message(6, "10086", "tomorrow starts", today_end, "inbox"),
        message(7, "10086", "before seven-day cutoff", week_start - 1, "inbox"),
        message(8, "10086", "exactly seven-day cutoff", week_start, "inbox"),
        message(9, "10086", "before thirty-day cutoff", month_start - 1, "inbox"),
        message(10, "10086", "exactly thirty-day cutoff", month_start, "inbox"),
    ];
    store.upsert_messages("p1", &rows);

    let listed_ids = |range: DateRange| -> Vec<i64> {
        let filter = ViewFilter {
            phone_id: Some("p1".into()),
            date_range: range,
            ..Default::default()
        };
        let mut ids: Vec<i64> = query_page(&store, &filter, 0, 100)
            .rows
            .iter()
            .map(|row| row["id"].as_i64().unwrap())
            .collect();
        ids.sort_unstable();
        ids
    };

    assert_eq!(listed_ids(DateRange::Today), vec![4, 5]);
    assert_eq!(listed_ids(DateRange::ThreeDays), vec![2, 3, 4, 5]);
    assert_eq!(listed_ids(DateRange::SevenDays), vec![1, 2, 3, 4, 5, 8]);
    assert_eq!(listed_ids(DateRange::ThirtyDays), vec![1, 2, 3, 4, 5, 7, 8, 10]);
    assert_eq!(listed_ids(DateRange::All), (1..=10).collect::<Vec<_>>());

    // Sidebar badges, conversation summaries, SIM facets and the raw typed
    // pagination walk all share the same local-day window.
    let today = ViewFilter {
        phone_id: Some("p1".into()),
        date_range: DateRange::Today,
        ..Default::default()
    };
    let counts = view_counts(&store, &today);
    assert_eq!((counts.all, counts.inbox, counts.sent), (2, 2, 0));
    let conversations = conversation_page(&store, &today, 0, 50);
    assert_eq!(conversations.total, 1);
    assert_eq!(conversations.rows[0].count, 2);
    assert_eq!(conversations.rows[0].last_date, today_end - 1);
    let sims = sim_options(&store, &today);
    assert_eq!(sims.len(), 1);
    assert_eq!(sims[0].count, 2);

    let mut walked = Vec::new();
    let total = visit_message_page(&store, &today, 0, 50, |index, row| {
        walked.push((index, row.id));
    });
    assert_eq!(total, 2);
    assert_eq!(walked, vec![(0, 5), (1, 4)]);

    // All dates ignores both cutoffs, including rows timestamped tomorrow.
    let all = ViewFilter {
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    assert_eq!(view_counts(&store, &all).all, 10);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sim_options_keep_cards_outside_the_date_window_with_zero_count() {
    use chrono::Local;

    let (mut store, dir) = store_for("sim-zero");
    let (today_start, _) = DateRange::Today.bounds_ms(Local::now());
    let today_start = today_start.unwrap();
    let mut old_sim = message(1, "10086", "yesterday on SIM 2", today_start - 1, "inbox");
    old_sim["slot"] = json!(2);
    old_sim["subId"] = json!(2);
    old_sim["simNumber"] = json!("13800000002");
    store.upsert_messages(
        "p1",
        &[
            message(2, "10086", "today on SIM 1", today_start, "inbox"),
            old_sim,
        ],
    );

    let today = ViewFilter {
        phone_id: Some("p1".into()),
        date_range: DateRange::Today,
        ..Default::default()
    };
    let options = sim_options(&store, &today);
    assert_eq!(options.len(), 2, "the old SIM card must stay visible");
    assert_eq!(options[0].key, "slot:0");
    assert_eq!(options[0].count, 1);
    assert_eq!(options[1].key, "slot:2");
    assert_eq!(options[1].count, 0, "no message in today's window");
    assert_eq!(options[1].number, "13800000002");

    let all = ViewFilter {
        phone_id: Some("p1".into()),
        ..Default::default()
    };
    let everything = sim_options(&store, &all);
    assert_eq!(everything.len(), 2);
    assert_eq!(everything[0].count, 1);
    assert_eq!(everything[1].count, 1);
    let _ = std::fs::remove_dir_all(dir);
}
