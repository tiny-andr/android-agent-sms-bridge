//! Offline demo dataset for `windows-native.exe --demo`.
//!
//! Everything here goes through the production [`Store`] API into a disposable
//! directory supplied by the caller. The rows are unmistakably synthetic
//! ("演示"/"示例") and no pairing token or phone address from a real device is
//! involved. The UI then renders the real application shell from this store; it
//! is not a separate accessibility-only or mock interface.

use serde_json::{json, Map, Value};

use super::store::{now_ms, Store};

/// Fills a fresh store with deterministic settings, two demo phones and a
/// small bilingual-ready SMS sample. Returns the two generated phone ids.
pub fn seed_demo(store: &mut Store) -> Vec<String> {
    let mut settings = Map::new();
    settings.insert("theme".into(), json!("dark"));
    settings.insert("lang".into(), json!("zh"));
    settings.insert("uiScale".into(), json!(1.0));
    settings.insert("dateRange".into(), json!("all"));
    settings.insert("syncIntervalMin".into(), json!(0));
    settings.insert("syncOnStart".into(), json!(false));
    settings.insert("autoStart".into(), json!(false));
    settings.insert("startHidden".into(), json!(false));
    settings.insert("closeToTray".into(), json!(false));
    settings.insert("notifyNew".into(), json!(true));
    settings.insert("pullDays".into(), json!(30));
    settings.insert("keepDays".into(), json!(0));
    store.update_settings(&settings);

    // `.invalid` is reserved by RFC 2606 and is never resolved. Demo mode also
    // short-circuits the network in the controller, so these records exist only
    // to give the real sidebar/device cards representative content.
    let phone_a = store.add_phone(
        "演示主机 · Pixel",
        "https://demo-a.invalid:8787",
        "demo-client-a",
        "demo-token-not-a-secret-a",
        "demo",
        "",
        "",
    );
    let phone_b = store.add_phone(
        "备用机 · 工作号",
        "https://demo-b.invalid:8787",
        "demo-client-b",
        "demo-token-not-a-secret-b",
        "demo",
        "",
        "",
    );
    let a = phone_a["id"].as_str().unwrap_or("demo-a").to_string();
    let b = phone_b["id"].as_str().unwrap_or("demo-b").to_string();

    let now = now_ms();
    let minute = 60_000i64;
    let rows = |items: &[(&str, &str, &str, i64, i64, bool, bool, &str, &str)]| -> Vec<Value> {
        items
            .iter()
            .map(
                |(id, address, body, age_min, slot, read, outgoing, carrier, number)| {
                    json!({
                        "id": id.parse::<i64>().unwrap_or(0),
                        "address": address,
                        "body": body,
                        "date": now - age_min * minute,
                        "type": if *outgoing { "sent" } else { "inbox" },
                        "slot": slot,
                        "subId": slot + 1,
                        "carrier": carrier,
                        "simNumber": number,
                        "read": read,
                        "seen": read,
                    })
                },
            )
            .collect()
    };

    // Inbox 8, Sent 2, Unread 5 (across both phones / both SIM slots).
    let rows_a = rows(&[
        (
            "1001",
            "10086（演示）",
            "【演示短信】本月流量提醒：您已使用 80%，剩余 6.2GB。",
            2,
            0,
            false,
            false,
            "演示运营商 A",
            "13800000001",
        ),
        (
            "1002",
            "10086（演示）",
            "【演示短信】上月账单已出，详情请登录官方应用查看。",
            15,
            0,
            false,
            false,
            "演示运营商 A",
            "13800000001",
        ),
        (
            "1003",
            "10086（演示）",
            "【演示短信】感谢使用，回复 TD 可退订。",
            60,
            0,
            true,
            true,
            "演示运营商 A",
            "13800000001",
        ),
        (
            "1004",
            "快递通知（演示）",
            "您的演示包裹已到驿站，取件码 8888（示例数据，请勿当真）。",
            30,
            0,
            false,
            false,
            "演示运营商 A",
            "13800000001",
        ),
        (
            "1005",
            "Alice（演示）",
            "周末的演示会议改到下午三点，可以吗？",
            180,
            0,
            true,
            false,
            "演示运营商 A",
            "13800000001",
        ),
        (
            "1006",
            "验证码服务（演示）",
            "验证码 482913（仅供演示，请勿使用）。",
            26 * 60,
            0,
            true,
            false,
            "演示运营商 A",
            "13800000001",
        ),
    ]);
    let rows_b = rows(&[
        (
            "2001",
            "团队协作（演示）",
            "发布清单已更新，请查看演示条目。",
            5,
            1,
            false,
            false,
            "演示运营商 B",
            "13900000002",
        ),
        (
            "2002",
            "团队协作（演示）",
            "收到，演示版本已准备好。",
            45,
            1,
            true,
            true,
            "演示运营商 B",
            "13900000002",
        ),
        (
            "2003",
            "日历助手（演示）",
            "提醒：15:00 有演示评审。",
            120,
            1,
            true,
            false,
            "演示运营商 B",
            "13900000002",
        ),
        (
            "2004",
            "咖啡店（演示）",
            "您有新的演示优惠券已到账。",
            25 * 60,
            1,
            false,
            false,
            "演示运营商 B",
            "13900000002",
        ),
    ]);
    store.upsert_messages(&a, &rows_a);
    store.upsert_messages(&b, &rows_b);
    vec![a, b]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{ConversationPage, ViewCounts, ViewFilter, ViewMode};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "smsbridge-demo-test-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn demo_data_covers_every_view_without_touching_real_data() {
        let dir = scratch("counts");
        let mut store = Store::new(&dir);
        let ids = seed_demo(&mut store);
        assert_eq!(ids.len(), 2);
        assert_eq!(store.stats().0, 10);

        let filter = ViewFilter::default();
        let counts: ViewCounts = crate::query::view_counts(&store, &filter);
        assert_eq!(counts.for_mode(ViewMode::All), 10);
        assert_eq!(counts.for_mode(ViewMode::Inbox), 8);
        assert_eq!(counts.for_mode(ViewMode::Sent), 2);
        assert_eq!(counts.for_mode(ViewMode::Unread), 5);

        let conversations: ConversationPage =
            crate::query::conversation_page(&store, &filter, 0, 200);
        assert_eq!(conversations.total, 7);
        assert_eq!(crate::query::sim_options(&store, &filter).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
