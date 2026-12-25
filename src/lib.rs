//! # gpui-animation
//!
//! A lightweight, VSync-driven declarative animation wrapper for GPUI 0.3.
//!
//! ## Highlights (0.3)
//! - **Zero external dependencies** beyond `gpui`.
//! - **Window-scoped & auto-GC'd**: state lives in GPUI's `window.use_keyed_state`,
//!   so unmounted elements are reclaimed automatically without leaking memory or
//!   colliding across windows.
//! - **VSync frame scheduling**: driven by `window.request_animation_frame()`,
//!   costing zero CPU when idle and refreshing only the animating view.
//! - **Non-animated style pass-through**: only properties actually targeted by a
//!   transition are interpolated, so live theme changes and dynamic layout updates
//!   always reflect immediately.
//! - **Springs & Presence**: analytical damped springs with velocity continuity
//!   on interruption (`transition::spring::Spring`) and exit-before-unmount
//!   lifecycle helpers (`presence::Presence`).

pub mod animation;
pub mod presence;
pub mod transition;

mod transform;

pub(crate) mod interpolate;

pub mod prelude {
    pub use crate::animation::{AnimationPriority, TransitionExt};
    pub use crate::presence::{Presence, PresencePhase, PresenceSample};
    pub use crate::transition::Transition;
    pub use crate::transition::general::{
        Delay, EaseInExpo, EaseInOutCubic, EaseInOutQuad, EaseInOutSine, EaseInQuad, EaseOutCubic,
        EaseOutExpo, EaseOutQuad, EaseOutQuart, EaseOutSine, Linear,
    };
    pub use crate::transition::spring::Spring;
}

/// Request that any mounted animation state for `id` reset on its next render.
///
/// With GPUI keyed state in 0.3, elements that unmount are already garbage
/// collected automatically — calling `reset_transition` is only needed when an
/// element **stays mounted** under the same ID and you want to snap away stale
/// in-flight/hover state before reusing it (e.g. a reused tooltip or menu).
pub fn reset_transition(id: &gpui::ElementId) {
    transition::reset_state(id);
}

/// Request that all mounted animation states reset on their next render.
///
/// Useful when tearing down or re-mounting an entire view tree.
pub fn reset_all_transitions() {
    transition::reset_all_states();
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gpui::{BoxShadow, ElementId, Hsla, Length, StyleRefinement, point, px, rgb};

    use crate::interpolate::{FastInterpolatable, Interpolatable, StyleMask};
    use crate::transition::Transition;
    use crate::transition::general::{Delay, EaseOutCubic, Linear};
    use crate::transition::spring::Spring;

    #[test]
    fn spring_presets_start_at_zero_and_settle_at_one() {
        for spring in [Spring::snappy(), Spring::smooth(), Spring::bouncy()] {
            let (p0, _) = spring.sample_with_velocity(0.0, 0.0);
            assert!((p0 - 0.0).abs() < 1e-4, "expected 0 at t=0, got {p0}");

            let (p_mid, v_mid) = spring.sample_with_velocity(0.08, 0.0);
            assert!(p_mid > 0.05 && p_mid < 1.2, "unexpected mid pos {p_mid}");
            assert!(v_mid.abs() > 0.1, "expected non-zero mid velocity {v_mid}");

            assert!(
                spring.is_settled(1.5, 0.0),
                "spring {spring:?} failed to settle by 1.5s"
            );
            let (p_end, _) = spring.sample_with_velocity(1.5, 0.0);
            assert!((p_end - 1.0).abs() < 0.002, "expected ~1.0, got {p_end}");
        }
    }

    #[test]
    fn spring_preserves_initial_velocity_on_interruption() {
        let spring = Spring::smooth();
        let (p0, v0) = spring.sample_with_velocity(0.0, -4.0);
        assert_eq!(p0, 0.0);
        assert_eq!(v0, -4.0);
        // Negative velocity initially moves slightly below 0 before turning around.
        let (p_early, _) = spring.sample_with_velocity(0.01, -4.0);
        assert!(p_early < 0.0);
        assert!(spring.is_settled(2.0, -4.0));
    }

    #[test]
    fn style_mask_preserves_untargeted_static_fields() {
        let mut from = StyleRefinement::default();
        from.opacity = Some(0.0);
        from.size.height = Some(px(0.0).into());

        let mut to = from.clone();
        to.opacity = Some(1.0);
        // Note: height intentionally unchanged in this transition.

        let mask = StyleMask::diff(&from, &to);

        let mut fresh_resting = StyleRefinement::default();
        fresh_resting.opacity = Some(1.0);
        fresh_resting.size.height = Some(px(240.0).into());
        fresh_resting.border_color = Some(rgb(0x334455).into());

        let mut cur = from.clone();
        cur.opacity = Some(0.5);

        mask.apply(&cur, &mut fresh_resting);

        // Animated field takes interpolated value.
        assert_eq!(fresh_resting.opacity, Some(0.5));
        // Untargeted fields keep fresh resting values (no stale cache!).
        assert_eq!(fresh_resting.size.height, Some(px(240.0).into()));
        assert_eq!(fresh_resting.border_color, Some(rgb(0x334455).into()));
    }

    #[test]
    fn hsla_clamps_spring_overshoot_and_uses_shortest_hue_path() {
        let a = Hsla {
            h: 0.95,
            s: 0.8,
            l: 0.5,
            a: 0.2,
        };
        let b = Hsla {
            h: 0.05,
            s: 0.8,
            l: 0.5,
            a: 1.0,
        };
        let mid = a.interpolate(&b, 0.5);
        assert!(
            mid.h < 0.01 || mid.h > 0.99,
            "expected wrap across 0/1, got {}",
            mid.h
        );
        let over = a.interpolate(&b, 1.25);
        assert!(over.a <= 1.0 && over.a >= 0.0);
    }

    #[test]
    fn delay_holds_zero_and_cubic_reaches_one() {
        let d = Delay::new(Duration::from_millis(100), Linear);
        assert_eq!(d.run(Instant::now(), Duration::from_millis(100)), 0.0);
        assert!(!d.is_finished(Instant::now(), Duration::from_millis(100)));
        assert_eq!(EaseOutCubic.calculate(0.0), 0.0);
        assert_eq!(EaseOutCubic.calculate(1.0), 1.0);
    }

    #[test]
    fn reset_epochs_advance_cleanly() {
        let id = ElementId::Name("test-reset".into());
        let before = crate::transition::item_reset_epoch(&id);
        crate::reset_transition(&id);
        let after = crate::transition::item_reset_epoch(&id);
        assert!(after > before);

        let g_before = crate::transition::global_reset_epoch();
        crate::reset_all_transitions();
        let g_after = crate::transition::global_reset_epoch();
        assert!(g_after > g_before);
    }

    #[test]
    fn unset_edges_opacity_and_shadows_interpolate_from_zero_instead_of_snapping() {
        let from = StyleRefinement::default();
        let mut to = StyleRefinement::default();
        to.inset.top = Some(Length::Definite(px(-14.0).into()));
        to.opacity = Some(0.0);
        to.box_shadow = Some(vec![BoxShadow {
            color: Hsla {
                h: 0.6,
                s: 0.8,
                l: 0.5,
                a: 0.8,
            },
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(20.0),
            spread_radius: px(-2.0),
            inset: false,
        }]);

        let mut mid = from.clone();
        from.fast_interpolate(&to, 0.5, &mut mid);

        assert_eq!(mid.inset.top, Some(Length::Definite(px(-7.0).into())));
        assert_eq!(mid.opacity, Some(0.5));
        let shadows = mid.box_shadow.as_ref().expect("interpolated shadow");
        assert_eq!(shadows.len(), 1);
        assert!((shadows[0].color.a - 0.4).abs() < 1e-4);
        assert!((f32::from(shadows[0].blur_radius) - 10.0).abs() < 1e-4);
        assert!((f32::from(shadows[0].offset.y) - 4.0).abs() < 1e-4);

        // Reverse direction (Some -> None) should also interpolate toward zero.
        let mut mid_back = to.clone();
        to.fast_interpolate(&from, 0.5, &mut mid_back);
        assert_eq!(mid_back.inset.top, Some(Length::Definite(px(-7.0).into())));
        assert_eq!(mid_back.opacity, Some(0.5));
        let back_shadows = mid_back
            .box_shadow
            .as_ref()
            .expect("interpolated shadow back");
        assert_eq!(back_shadows.len(), 1);
        assert!((back_shadows[0].color.a - 0.4).abs() < 1e-4);
    }
}
