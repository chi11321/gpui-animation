//! Non-scaling directional-slide floating popover preset for GPUI 0.3.
//!
//! Unlike [`super::pop`] (which morphs a surface's size out of the exact
//! clicked button), a [`Popover`] keeps its full resting size at all times and
//! combines an opacity fade with a subtle vertical slide away from its trigger:
//!
//! - When placed **above** the anchor, it slides **bottom-to-top** on open
//!   (`+slide_distance -> 0`) and recedes downward on close.
//! - When placed **below** the anchor, it slides **top-to-bottom** on open
//!   (`-slide_distance -> 0`) and tucks upward on close.
//!
//! Lifecycle and exit-before-unmount are driven automatically by
//! [`crate::presence::Presence`], so callers don't need manual dismiss timers
//! or generation counters, and global [`crate::set_time_scale`] applies
//! automatically.
//!
//! # Example
//!
//! ```ignore
//! use gpui::{App, Bounds, ElementId, Pixels, Point, Size, Styled, Window, point, px, size};
//! use gpui_animation::prelude::*;
//!
//! let popover = Popover::new(
//!     "my-popover",
//!     self.open,
//!     self.anchor,
//!     PopoverConfig::above(size(px(320.0), px(240.0)))
//!         .align(PopoverAlign::Center),
//! )
//! .sample(window, cx);
//!
//! if !popover.is_mounted() {
//!     self.anchor = None;
//!     return div().into_any_element();
//! }
//!
//! div()
//!     .id("my-popover")
//!     .with_popover(popover)
//!     .child(...)
//! ```

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Bounds, ElementId, Pixels, Point, Size, Styled, Window, point, px, size};

use crate::presence::{Presence, PresencePhase};
use crate::transition::{IntoArcTransition, Transition, TransitionKind, shared_ease_out_cubic};

/// Preferred vertical side on which a [`Popover`] opens relative to its anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverSide {
    /// Prefer opening below the anchor; automatically flip above if it would
    /// overflow the bottom margin.
    Below,
    /// Prefer opening above the anchor; automatically flip below if it would
    /// overflow the top margin.
    Above,
}

/// Horizontal alignment of a [`Popover`] relative to its anchor's X coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverAlign {
    /// Align left edge at `anchor.x`; flip left (`anchor.x - width + align_offset`)
    /// when overflowing the right margin.
    Start,
    /// Center horizontally around `anchor.x + align_offset`.
    Center,
    /// Align right edge near `anchor.x + align_offset` (`anchor.x - width + align_offset`).
    End,
}

/// Layout and motion configuration for a non-scaling directional [`Popover`].
#[derive(Clone)]
pub struct PopoverConfig {
    /// Resting size of the popover (never scaled during enter/exit).
    pub size: Size<Pixels>,
    /// Preferred vertical placement relative to the anchor.
    pub side: PopoverSide,
    /// Horizontal alignment relative to the anchor.
    pub align: PopoverAlign,
    /// Fine horizontal nudge applied during alignment (or on right-edge flip
    /// for [`PopoverAlign::Start`]).
    pub align_offset: Pixels,
    /// Vertical gap between anchor and popover when opening below.
    pub gap_below: Pixels,
    /// Vertical gap between anchor and popover when opening above.
    pub gap_above: Pixels,
    /// Minimum padding kept from container/viewport edges when clamping.
    pub viewport_margin: Pixels,
    /// Vertical slide distance (px) traveled during enter/exit.
    pub slide_distance: Pixels,
    /// Enter/exit duration (scaled by global [`crate::set_time_scale`]).
    pub duration: Duration,
    /// Easing curve driving both opacity and vertical slide.
    pub transition: Arc<dyn Transition>,
}

impl PopoverConfig {
    /// Create a popover that prefers opening **below** its anchor (auto-flips
    /// above near the bottom edge).
    pub fn below(size: Size<Pixels>) -> Self {
        Self {
            size,
            side: PopoverSide::Below,
            align: PopoverAlign::Start,
            align_offset: px(0.0),
            gap_below: px(16.0),
            gap_above: px(14.0),
            viewport_margin: px(12.0),
            slide_distance: px(12.0),
            duration: Duration::from_millis(220),
            transition: shared_ease_out_cubic(),
        }
    }

    /// Create a popover that prefers opening **above** its anchor (auto-flips
    /// below near the top edge).
    pub fn above(size: Size<Pixels>) -> Self {
        Self {
            side: PopoverSide::Above,
            ..Self::below(size)
        }
    }

    pub fn side(mut self, side: PopoverSide) -> Self {
        self.side = side;
        self
    }

    pub fn align(mut self, align: PopoverAlign) -> Self {
        self.align = align;
        self
    }

    pub fn align_offset(mut self, offset: Pixels) -> Self {
        self.align_offset = offset;
        self
    }

    pub fn gap_below(mut self, gap: Pixels) -> Self {
        self.gap_below = gap;
        self
    }

    pub fn gap_above(mut self, gap: Pixels) -> Self {
        self.gap_above = gap;
        self
    }

    pub fn viewport_margin(mut self, margin: Pixels) -> Self {
        self.viewport_margin = margin;
        self
    }

    pub fn slide_distance(mut self, distance: Pixels) -> Self {
        self.slide_distance = distance;
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    pub fn transition<T, I>(mut self, transition: I) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.transition = transition.into_arc();
        self
    }

    /// Resolve container-local resting and animated coordinates for a given
    /// window-space `anchor` and `progress` in `[0.0, 1.0]`.
    pub fn resolve(
        &self,
        container_bounds: Bounds<Pixels>,
        anchor: Point<Pixels>,
        progress: f32,
    ) -> PopoverGeometry {
        let cw = f32::from(container_bounds.size.width).max(1.0);
        let ch = f32::from(container_bounds.size.height).max(1.0);
        let w = f32::from(self.size.width).min(cw);
        let h = f32::from(self.size.height).min(ch);
        let margin = f32::from(self.viewport_margin).max(0.0);
        let gap_below = f32::from(self.gap_below).max(0.0);
        let gap_above = f32::from(self.gap_above).max(0.0);
        let align_offset = f32::from(self.align_offset);

        let ax = f32::from(anchor.x - container_bounds.origin.x);
        let ay = f32::from(anchor.y - container_bounds.origin.y);

        let max_x = (cw - w - margin).max(margin);
        let max_y = (ch - h - margin).max(margin);

        let raw_x = match self.align {
            PopoverAlign::Start => {
                if ax + w + margin > cw {
                    ax - w + align_offset
                } else {
                    ax
                }
            }
            PopoverAlign::Center => ax - w * 0.5 + align_offset,
            PopoverAlign::End => ax - w + align_offset,
        };
        let rest_x = raw_x.clamp(margin, max_x);

        let raw_y = match self.side {
            PopoverSide::Below => {
                let below = ay + gap_below;
                if below + h + margin > ch {
                    ay - h - gap_above
                } else {
                    below
                }
            }
            PopoverSide::Above => {
                let above = ay - h - gap_above;
                if above < margin {
                    ay + gap_below
                } else {
                    above
                }
            }
        };
        let rest_y = raw_y.clamp(margin, max_y);

        let opens_above = rest_y + h * 0.5 < ay;
        let remaining = (1.0 - progress.clamp(0.0, 1.0)) * f32::from(self.slide_distance);
        let slide_y = if opens_above { remaining } else { -remaining };

        PopoverGeometry {
            rest: point(px(rest_x), px(rest_y)),
            position: point(px(rest_x), px(rest_y + slide_y)),
            size: size(px(w), px(h)),
            opens_above,
        }
    }
}

/// Pure resolved layout geometry returned by [`PopoverConfig::resolve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverGeometry {
    /// Final resting container-local top-left coordinate.
    pub rest: Point<Pixels>,
    /// Animated container-local top-left coordinate for the current frame.
    pub position: Point<Pixels>,
    /// Constant resting size (never scaled).
    pub size: Size<Pixels>,
    /// `true` when placed above the anchor (slides bottom-to-top);
    /// `false` when placed below the anchor (slides top-to-bottom).
    pub opens_above: bool,
}

/// Sampled frame state returned by [`Popover::sample`] / [`Popover::sample_in`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverSample {
    pub phase: PresencePhase,
    /// Animated opacity / progress in `[0.0, 1.0]`.
    pub progress: f32,
    /// Final resting container-local top-left coordinate.
    pub rest: Point<Pixels>,
    /// Animated container-local top-left coordinate for this frame.
    pub position: Point<Pixels>,
    /// Constant resting size (never scaled).
    pub size: Size<Pixels>,
    /// `true` when placed above the anchor (slides bottom-to-top);
    /// `false` when placed below the anchor (slides top-to-bottom).
    pub opens_above: bool,
}

impl PopoverSample {
    /// An unmounted sample (`PresencePhase::Absent`, `progress = 0.0`).
    #[inline]
    pub const fn absent() -> Self {
        Self {
            phase: PresencePhase::Absent,
            progress: 0.0,
            rest: Point {
                x: Pixels::ZERO,
                y: Pixels::ZERO,
            },
            position: Point {
                x: Pixels::ZERO,
                y: Pixels::ZERO,
            },
            size: Size {
                width: Pixels::ZERO,
                height: Pixels::ZERO,
            },
            opens_above: false,
        }
    }

    /// Returns `true` while the popover should stay mounted in the tree.
    #[inline]
    pub const fn is_mounted(self) -> bool {
        !matches!(self.phase, PresencePhase::Absent)
    }
}

/// Non-scaling directional-slide floating popover controller.
///
/// Sample unconditionally at the top of `render()` via [`Self::sample`] (full
/// window viewport) or [`Self::sample_in`] (custom container bounds). When
/// [`PopoverSample::is_mounted`] is `true`, apply `.with_popover(sample)` to
/// the popover surface element.
pub struct Popover {
    id: ElementId,
    open: bool,
    anchor: Option<Point<Pixels>>,
    config: PopoverConfig,
}

impl Popover {
    pub fn new(
        id: impl Into<ElementId>,
        open: bool,
        anchor: Option<Point<Pixels>>,
        config: PopoverConfig,
    ) -> Self {
        Self {
            id: id.into(),
            open,
            anchor,
            config,
        }
    }

    /// Sample enter/exit presence and resolve animated placement within the
    /// full window viewport.
    pub fn sample(self, window: &mut Window, cx: &mut App) -> PopoverSample {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), window.viewport_size());
        self.sample_in(bounds, window, cx)
    }

    /// Sample enter/exit presence and resolve animated placement within
    /// `container_bounds` (in window coordinates).
    pub fn sample_in(
        self,
        container_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> PopoverSample {
        let present = self.open && self.anchor.is_some();
        let presence = Presence::with_transition_kind(
            self.id,
            present,
            self.config.duration,
            TransitionKind::from_arc_ref(&self.config.transition),
        )
        .sample(window, cx);

        let Some(anchor) = self.anchor else {
            return PopoverSample::absent();
        };
        if !presence.is_mounted() {
            return PopoverSample::absent();
        }

        let geom = self
            .config
            .resolve(container_bounds, anchor, presence.progress);

        PopoverSample {
            phase: presence.phase,
            progress: presence.progress,
            rest: geom.rest,
            position: geom.position,
            size: geom.size,
            opens_above: geom.opens_above,
        }
    }
}

/// Extension trait applying a sampled [`PopoverSample`]'s absolute position,
/// full resting size, and opacity onto any styled GPUI element.
pub trait PopoverExt: Styled + Sized {
    #[inline]
    fn with_popover(self, sample: PopoverSample) -> Self {
        let el = self
            .absolute()
            .left(sample.position.x)
            .top(sample.position.y)
            .w(sample.size.width)
            .h(sample.size.height);
        if sample.progress < 0.9999 {
            el.opacity(sample.progress)
        } else {
            el
        }
    }
}

impl<T: Styled + Sized> PopoverExt for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_below_slides_down_without_scaling_and_flips_above_near_bottom() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(1200.0), px(800.0)));
        let cfg = PopoverConfig::below(size(px(264.0), px(318.0)))
            .align(PopoverAlign::End)
            .align_offset(px(24.0))
            .gap_below(px(18.0))
            .gap_above(px(14.0))
            .slide_distance(px(12.0));

        // Near top: opens below and slides top-to-bottom (`position.y < rest.y`).
        let g0 = cfg.resolve(bounds, point(px(600.0), px(120.0)), 0.0);
        let g1 = cfg.resolve(bounds, point(px(600.0), px(120.0)), 1.0);
        assert!(!g0.opens_above);
        assert_eq!(g0.size, size(px(264.0), px(318.0)));
        assert_eq!(g1.size, g0.size, "popover must never scale its size");
        assert!((f32::from(g0.rest.y) - 138.0).abs() < 1e-3);
        assert!((f32::from(g0.position.y) - 126.0).abs() < 1e-3);
        assert_eq!(g1.position, g1.rest);

        // Near bottom: flips above and slides bottom-to-top (`position.y > rest.y`).
        let f0 = cfg.resolve(bounds, point(px(600.0), px(740.0)), 0.0);
        assert!(f0.opens_above);
        assert!((f32::from(f0.rest.y) - 408.0).abs() < 1e-3);
        assert!((f32::from(f0.position.y) - 420.0).abs() < 1e-3);
    }

    #[test]
    fn popover_above_slides_up_and_flips_below_near_top() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(1200.0), px(800.0)));
        let cfg = PopoverConfig::above(size(px(328.0), px(200.0)))
            .align(PopoverAlign::Center)
            .viewport_margin(px(10.0))
            .gap_above(px(14.0))
            .gap_below(px(18.0))
            .slide_distance(px(12.0));

        // Bottom toolbar chip: opens above, slides upward (`+12 -> 0`).
        let g0 = cfg.resolve(bounds, point(px(500.0), px(770.0)), 0.0);
        assert!(g0.opens_above);
        assert!((f32::from(g0.rest.x) - 336.0).abs() < 1e-3);
        assert!((f32::from(g0.rest.y) - 556.0).abs() < 1e-3);
        assert!((f32::from(g0.position.y) - 568.0).abs() < 1e-3);

        // Near top edge: flips below and slides downward (`-12 -> 0`).
        let f0 = cfg.resolve(bounds, point(px(500.0), px(40.0)), 0.0);
        assert!(!f0.opens_above);
        assert!((f32::from(f0.rest.y) - 58.0).abs() < 1e-3);
        assert!((f32::from(f0.position.y) - 46.0).abs() < 1e-3);
    }

    #[test]
    fn popover_start_align_flips_left_near_right_edge() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(700.0)));
        let cfg = PopoverConfig::below(size(px(340.0), px(360.0)))
            .align(PopoverAlign::Start)
            .align_offset(px(12.0))
            .viewport_margin(px(10.0));

        let left_side = cfg.resolve(bounds, point(px(100.0), px(60.0)), 1.0);
        assert!((f32::from(left_side.rest.x) - 100.0).abs() < 1e-3);

        let right_side = cfg.resolve(bounds, point(px(960.0), px(60.0)), 1.0);
        assert!((f32::from(right_side.rest.x) - 632.0).abs() < 1e-3);
    }
}
