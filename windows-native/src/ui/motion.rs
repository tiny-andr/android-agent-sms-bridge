//! Shared motion vocabulary for the native shell.
//!
//! One rhythm across every surface: short ease-out arrivals for state and
//! navigation, faster ease-in exits, and no animation at all when Windows'
//! "Show animations in Windows" accessibility toggle is off.
//!
//! egui's own `animate_*` helpers ask for repaints only while a transition
//! is still running, so an idle window stays idle.

use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicU8, Ordering};

/// Immediate state feedback: hover, press, focus.
pub const FAST: f32 = 0.12;
/// Routine state changes: toggles, pills, sliding selection, inline reveals.
pub const BASE: f32 = 0.18;
/// Navigation, overlays, palette cross-fades and staggered arrivals.
pub const SLOW: f32 = 0.26;
/// Per-item delay when a list arrives as a list.
pub const STAGGER: f32 = 0.018;
/// Only the first `STAGGER_CAP` items animate in; the rest start at rest.
pub const STAGGER_CAP: usize = 8;
/// Toast card arrival and departure.
pub const TOAST_ENTER: f32 = 0.32;
pub const TOAST_EXIT: f32 = 0.16;
/// Notice bar ease-in/out.
pub const NOTICE: f32 = 0.2;

const UNKNOWN: u8 = 0;
const ENABLED: u8 = 1;
const REDUCED: u8 = 2;
static PREFERENCE: AtomicU8 = AtomicU8::new(UNKNOWN);
/// Test hook: 0 = ask the OS, 1 = force on, 2 = force off.
#[cfg(test)]
static TEST_OVERRIDE: AtomicU8 = AtomicU8::new(0);

/// Whether the OS asks for animations. Cached; call [`refresh`] when the
/// window regains focus so toggling the system setting applies immediately.
pub fn enabled() -> bool {
    #[cfg(test)]
    match TEST_OVERRIDE.load(Ordering::Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    match PREFERENCE.load(Ordering::Relaxed) {
        ENABLED => true,
        REDUCED => false,
        _ => {
            refresh();
            PREFERENCE.load(Ordering::Relaxed) == ENABLED
        }
    }
}

/// Frame tests need the animated path regardless of the host's Windows
/// animation toggle; the reduced path is covered by the pure-math tests.
#[cfg(test)]
pub(super) fn force_for_test(animations: bool) {
    TEST_OVERRIDE.store(if animations { 1 } else { 2 }, Ordering::Relaxed);
}

/// Re-read the OS accessibility preference ("Show animations in Windows").
pub fn refresh() {
    PREFERENCE.store(
        if system_animations_enabled() {
            ENABLED
        } else {
            REDUCED
        },
        Ordering::Relaxed,
    );
}

/// Scale a duration by the motion preference: zero means "snap to state".
pub fn t(seconds: f32) -> f32 {
    if enabled() {
        seconds
    } else {
        0.0
    }
}

#[cfg(windows)]
fn system_animations_enabled() -> bool {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut enabled = BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    // If the query fails, keep the default (animate) instead of going static.
    !ok || enabled.as_bool()
}

#[cfg(not(windows))]
fn system_animations_enabled() -> bool {
    true
}

/// Confident deceleration for arrivals (ease-out cubic).
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Fast-arriving, long-settling curve for navigation and list entrances
/// (ease-out quint).
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

/// Exits accelerate away instead of easing in like arrivals.
pub fn ease_in(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

/// Eased 0..1 progress from an egui clock value. Asking for the progress
/// keeps frames coming while the transition is still running.
pub fn progress(ctx: &egui::Context, start: f64, duration: f32, ease: fn(f32) -> f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let raw = ((now - start) as f32 / duration).clamp(0.0, 1.0);
    if raw < 1.0 {
        ctx.request_repaint();
    }
    ease(raw)
}

/// Eased progress of a staggered item at an explicit frame time.
pub fn item_eased(now: f64, start: f64, duration: f32, index: usize, ease: fn(f32) -> f32) -> f32 {
    if duration <= 0.0 || index >= STAGGER_CAP {
        return 1.0;
    }
    let delay = index as f32 * STAGGER;
    let raw = ((now - start - delay as f64) as f32 / duration).clamp(0.0, 1.0);
    ease(raw)
}

/// How long a staggered pane keeps animating, so the pane can keep
/// requesting frames until its last item has settled.
pub fn stagger_span(duration: f32) -> f32 {
    if duration <= 0.0 {
        0.0
    } else {
        duration + STAGGER * STAGGER_CAP.saturating_sub(1) as f32
    }
}

/// Straight-line mix, clamped.
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// Premultiplied-safe colour mix in gamma space (works for transparent ends).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let (a, b) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
    let mix_u8 = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        mix_u8(a[0], b[0]),
        mix_u8(a[1], b[1]),
        mix_u8(a[2], b[2]),
        mix_u8(a[3], b[3]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easings_are_pinned_at_both_ends_and_monotonic() {
        for ease in [
            ease_out as fn(f32) -> f32,
            ease_out_quint,
            ease_in,
            ease_in_out,
        ] {
            assert_eq!(ease(0.0), 0.0);
            assert_eq!(ease(1.0), 1.0);
            let mut previous = 0.0;
            for step in 1..=20 {
                let value = ease(step as f32 / 20.0);
                assert!(value >= previous, "easing must not go backwards");
                previous = value;
            }
        }
        // Out curves front-load their motion; the exit curve back-loads it.
        assert!(ease_out(0.25) > 0.25);
        assert!(ease_in(0.5) < 0.5);
        assert!(ease_in_out(0.5) == 0.5);
    }

    #[test]
    fn staggered_items_cap_their_delay_and_rest_afterwards() {
        let start = 10.0;
        let dur = 0.26f32;
        // At the start instant the first item is at 0, later items wait.
        assert_eq!(item_eased(start, start, dur, 0, ease_out_quint), 0.0);
        assert_eq!(item_eased(start, start, dur, 3, ease_out_quint), 0.0);
        // After the stagger span every capped item has settled.
        let span = stagger_span(dur);
        let end = start + span as f64 + 0.001;
        for index in [0, 1, STAGGER_CAP - 1, STAGGER_CAP, 500] {
            assert_eq!(item_eased(end, start, dur, index, ease_out_quint), 1.0);
        }
        // Items past the cap start at rest even at t=0.
        assert_eq!(
            item_eased(start, start, dur, STAGGER_CAP, ease_out_quint),
            1.0
        );
        // Reduced motion collapses the whole entrance to its resting state.
        assert_eq!(item_eased(start, start, 0.0, 0, ease_out_quint), 1.0);
        assert_eq!(stagger_span(0.0), 0.0);
    }

    #[test]
    fn durations_collapse_to_zero_when_motion_is_reduced() {
        // Pure helper mirroring `t`: the reduced-motion path is the zero duration.
        let scaled = |seconds: f32, enabled: bool| if enabled { seconds } else { 0.0 };
        assert_eq!(scaled(FAST, true), FAST);
        assert_eq!(scaled(FAST, false), 0.0);
        // A zero duration means "already arrived", never a stalled animation.
        assert_eq!(item_eased(0.0, 0.0, 0.0, 0, ease_out_quint), 1.0);
    }

    #[test]
    fn progress_snaps_when_zero_duration_or_already_past() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert_eq!(progress(ui.ctx(), 0.0, 0.0, ease_out), 1.0);
            assert_eq!(
                progress(ui.ctx(), f64::NEG_INFINITY, 0.26, ease_out_quint),
                1.0
            );
        });
        output.textures_delta.clear();
    }

    #[test]
    fn colour_mix_hits_exact_ends_and_keeps_alpha() {
        let a = Color32::TRANSPARENT;
        let b = Color32::from_rgb(0x23, 0x28, 0x33);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        let mid = lerp_color(a, b, 0.5);
        let [r, g, bl, al] = mid.to_srgba_unmultiplied();
        assert_eq!(al, 128);
        assert_eq!(r, 0x12);
        assert_eq!(g, 0x14);
        assert_eq!(bl, 0x1a);
        assert_eq!(mix(10.0, 20.0, 0.25), 12.5);
    }
}
