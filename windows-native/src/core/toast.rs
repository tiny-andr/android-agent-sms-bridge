//! Pure bottom-right toast card stack: ordering, ids, cap and geometry.
//! The window/rendering half lives in the UI; this is the unit-tested state.

use std::collections::VecDeque;

use serde::Serialize;

pub const WINDOW_LABEL: &str = "toast";
/// At most this many cards are kept; older ones drop off the bottom.
pub const MAX_CARDS: usize = 5;
/// Auto-dismiss time per card (animation pauses while hovered in the page).
pub const CARD_DURATION_MS: u64 = 9000;

/// Card geometry in logical pixels.
pub const CARD_W: f32 = 356.0;
/// Smallest card height for a short single-line notification. Cards with
/// measured title/body layouts grow past this floor.
pub const CARD_MIN_H: f32 = 92.0;
pub const CARD_INNER_PAD: f32 = 10.0;
pub const TITLE_ROW_MIN_H: f32 = 22.0;
pub const TITLE_BODY_GAP: f32 = 4.0;
/// Safety ceiling for the preview body; normal SMS fit without elision.
pub const BODY_MAX_ROWS: usize = 4;
pub const CARD_GAP: f32 = 10.0;
pub const PAD_X: f32 = 20.0;
pub const PAD_TOP: f32 = 14.0;
pub const PAD_BOTTOM: f32 = 24.0;
pub const WINDOW_W: f32 = CARD_W + PAD_X * 2.0;
pub const EDGE_RIGHT: f32 = 4.0;
pub const EDGE_BOTTOM: f32 = 0.0;

pub fn title_row_height(title_height: f32) -> f32 {
    title_height.max(TITLE_ROW_MIN_H)
}

/// Height of one card from its measured title row and body heights.
pub fn card_height(title_row_h: f32, body_h: f32) -> f32 {
    (CARD_INNER_PAD * 2.0 + title_row_h + TITLE_BODY_GAP + body_h).max(CARD_MIN_H)
}

/// Window height for a stack of cards with measured heights.
pub fn stack_height(card_heights: &[f32]) -> f32 {
    if card_heights.is_empty() {
        return 0.0;
    }
    PAD_TOP
        + PAD_BOTTOM
        + card_heights.iter().sum::<f32>()
        + CARD_GAP * (card_heights.len() as f32 - 1.0)
}

/// Number of newest cards (a prefix of `card_heights`) that fit in
/// `max_height` logical pixels. Always keeps at least one card when present.
pub fn visible_count(card_heights: &[f32], max_height: f32) -> usize {
    if card_heights.is_empty() {
        return 0;
    }
    let mut used = PAD_TOP + PAD_BOTTOM;
    let mut count = 0usize;
    for (index, height) in card_heights.iter().enumerate() {
        let needed = if index == 0 { *height } else { *height + CARD_GAP };
        if count > 0 && used + needed > max_height {
            break;
        }
        used += needed;
        count += 1;
    }
    count
}

/// Physical work area of the primary monitor, excluding the taskbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Bottom-right anchor, clamped so the top-left corner never leaves the work area.
pub fn anchor_position(
    work: WorkArea,
    phys_w: u32,
    phys_h: u32,
    edge_right: i32,
    edge_bottom: i32,
) -> (i32, i32) {
    let x = work.right - phys_w as i32 - edge_right;
    let y = work.bottom - phys_h as i32 - edge_bottom;
    (x.max(work.left), y.max(work.top))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewToast {
    pub phone_id: String,
    pub address: String,
    pub title: String,
    pub body: String,
    pub date: i64,
}

/// A card as sent to the page (`camelCase` JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastCard {
    pub id: u64,
    pub phone_id: String,
    pub address: String,
    pub title: String,
    pub body: String,
    pub date: i64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastLabels {
    pub close: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastPayload {
    pub cards: Vec<ToastCard>,
    pub theme: String,
    pub labels: ToastLabels,
}

#[derive(Debug, Default)]
pub struct ToastStack {
    cards: VecDeque<ToastCard>,
    next_id: u64,
}

impl ToastStack {
    pub fn push(&mut self, toast: NewToast) -> ToastCard {
        self.push_with_duration(toast, CARD_DURATION_MS)
    }

    pub fn push_with_duration(&mut self, toast: NewToast, duration_ms: u64) -> ToastCard {
        self.next_id += 1;
        let card = ToastCard {
            id: self.next_id,
            phone_id: toast.phone_id,
            address: toast.address,
            title: toast.title,
            body: toast.body,
            date: toast.date,
            duration_ms,
        };
        self.cards.push_front(card.clone());
        while self.cards.len() > MAX_CARDS {
            self.cards.pop_back();
        }
        card
    }

    pub fn remove(&mut self, id: u64) -> Option<ToastCard> {
        let index = self.cards.iter().position(|card| card.id == id)?;
        self.cards.remove(index)
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn cards(&self) -> Vec<ToastCard> {
        self.cards.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(address: &str) -> NewToast {
        NewToast {
            phone_id: "p1".to_string(),
            address: address.to_string(),
            title: format!("新短信 · {address}"),
            body: format!("body for {address}"),
            date: 1_700_000_000_000,
        }
    }

    #[test]
    fn stack_is_newest_first_with_incremental_ids() {
        let mut stack = ToastStack::default();
        let a = stack.push(sample("A"));
        let b = stack.push(sample("B"));
        assert_eq!(a.id, 1);
        assert_eq!(b.id, 2);
        let cards = stack.cards();
        assert_eq!(cards.iter().map(|c| c.address.as_str()).collect::<Vec<_>>(), vec!["B", "A"]);
        assert_eq!(cards[0].duration_ms, CARD_DURATION_MS);
    }

    #[test]
    fn stack_keeps_only_the_newest_five() {
        let mut stack = ToastStack::default();
        for i in 0..8 {
            stack.push(sample(&format!("n{i}")));
        }
        assert_eq!(stack.len(), MAX_CARDS);
        let addresses: Vec<String> = stack.cards().into_iter().map(|c| c.address).collect();
        assert_eq!(addresses, vec!["n7", "n6", "n5", "n4", "n3"]);
    }

    #[test]
    fn remove_dismisses_by_id_only() {
        let mut stack = ToastStack::default();
        let a = stack.push(sample("A"));
        let b = stack.push(sample("B"));
        assert!(stack.remove(999).is_none());
        assert_eq!(stack.remove(a.id), Some(a));
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.remove(b.id).map(|c| c.address), Some("B".to_string()));
        assert!(stack.is_empty());
        let c = stack.push(sample("C"));
        assert_eq!(c.id, 3);
    }

    #[test]
    fn window_height_grows_with_the_stack() {
        assert_eq!(stack_height(&[]), 0.0);
        assert_eq!(
            stack_height(&[CARD_MIN_H]),
            PAD_TOP + PAD_BOTTOM + CARD_MIN_H
        );
        assert_eq!(
            stack_height(&[CARD_MIN_H, CARD_MIN_H]),
            PAD_TOP + PAD_BOTTOM + 2.0 * CARD_MIN_H + CARD_GAP
        );
        let max_cards = vec![CARD_MIN_H; MAX_CARDS];
        assert_eq!(
            stack_height(&max_cards),
            PAD_TOP + PAD_BOTTOM + MAX_CARDS as f32 * CARD_MIN_H
                + (MAX_CARDS - 1) as f32 * CARD_GAP
        );
        assert_eq!(
            stack_height(&[CARD_MIN_H; 4]) - stack_height(&[CARD_MIN_H; 3]),
            CARD_MIN_H + CARD_GAP
        );
    }

    #[test]
    fn card_height_follows_measured_rows_and_keeps_the_floor() {
        assert_eq!(card_height(TITLE_ROW_MIN_H, 20.0), CARD_MIN_H);
        let tall = card_height(TITLE_ROW_MIN_H, 80.0);
        assert!(tall > CARD_MIN_H);
        assert_eq!(
            tall,
            CARD_INNER_PAD * 2.0 + TITLE_ROW_MIN_H + TITLE_BODY_GAP + 80.0
        );
    }

    #[test]
    fn visible_count_keeps_newest_cards_within_the_work_area() {
        let tall = card_height(TITLE_ROW_MIN_H, 60.0);
        let heights = [tall, tall, tall];
        assert_eq!(
            visible_count(&heights, stack_height(&heights) + 1.0),
            3
        );
        assert_eq!(
            visible_count(&heights, stack_height(&[tall, tall]) + 1.0),
            2
        );
        assert_eq!(visible_count(&[], 100.0), 0);
        // A ridiculously short work area still keeps the newest card.
        assert_eq!(visible_count(&heights, 1.0), 1);
    }

    #[test]
    fn anchors_to_work_area_bottom_right() {
        let work = WorkArea { left: 0, top: 0, right: 1920, bottom: 1032 };
        let w = (WINDOW_W * 1.5) as u32;
        let h = (stack_height(&[CARD_MIN_H, CARD_MIN_H]) * 1.5) as u32;
        let edge_r = (EDGE_RIGHT * 1.5) as i32;
        let edge_b = (EDGE_BOTTOM * 1.5) as i32;
        let (x, y) = anchor_position(work, w, h, edge_r, edge_b);
        assert_eq!(x + w as i32 + edge_r, work.right);
        assert_eq!(y + h as i32, work.bottom);
    }

    #[test]
    fn anchor_respects_work_area_origin_and_clamps() {
        let work = WorkArea { left: -1920, top: 40, right: 0, bottom: 1120 };
        let (x, y) = anchor_position(work, 396, 200, 4, 0);
        assert_eq!((x, y), (-400, 920));
        let (x, y) = anchor_position(work, 396, 5000, 4, 0);
        assert_eq!((x, y), (-400, 40));
        let (x, _) = anchor_position(work, 9999, 200, 4, 0);
        assert_eq!(x, -1920);
    }
}
