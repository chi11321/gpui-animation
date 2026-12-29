//! Origin-anchored pop transitions for GPUI 0.3.
//!
//! Lets **any** interactive element act as the physical launch origin for a
//! modal, popover, or edit sheet via [`PopOriginExt::pop_origin`] /
//! [`PopOriginExt::pop_origin_to`], and lets the target surface grow out from
//! (and shrink back into) the exact clicked coordinates via
//! [`PopTransitionExt::with_pop_origin`] or
//! [`PopTransitionExt::with_pop_origin_in`].
//!
//! # Example
//!
//! ```ignore
//! use gpui::*;
//! use gpui_animation::prelude::*;
//!
//! // 1. Tag any trigger element (button, card icon, row) with `.pop_origin(...)`
//! //    or override the destination per trigger with `.pop_origin_to(...)`:
//! div()
//!     .id("new-btn")
//!     .pop_origin_to("item-modal", PopTarget::Center)
//!     .on_click(|_, _, cx| { /* open create modal */ });
//!
//! div()
//!     .id("edit-btn")
//!     .pop_origin_to("item-modal", PopTarget::NearOrigin)
//!     .on_click(|_, _, cx| { /* open edit modal */ });
//!
//! // 2. Attach `.with_pop_origin(...)` to the floating surface:
//! div()
//!     .id("item-modal")
//!     .with_pop_origin(
//!         "item-modal",
//!         modal_open,
//!         window,
//!         PopConfig::new(size(px(420.0), px(360.0))),
//!     );
//! ```

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use gpui::{prelude::FluentBuilder, *};

use crate::animation::{AnimatedWrapper, TransitionExt};
use crate::transition::spring::Spring;

/// Recorded launch metadata for a keyed pop surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopLaunch {
    /// Window-space click coordinate where the surface emerges from.
    pub origin: Point<Pixels>,
    /// Optional per-trigger destination override (e.g. `PopTarget::Center`
    /// for a "+ New" header button vs `PopTarget::NearOrigin` for a card's
    /// "Edit" icon sharing the same modal).
    pub target: Option<PopTarget>,
}

const MAX_POP_LAUNCHES: usize = 128;

static POP_LAUNCH_COUNT: AtomicUsize = AtomicUsize::new(0);

static POP_LAUNCHES: LazyLock<Mutex<VecDeque<(ElementId, PopLaunch)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(16)));

/// Record a window-space pointer coordinate as the launch origin for `key`,
/// using the modal's default [`PopConfig::target`].
///
/// Automatically resets any settled transition state for `key` so the next
/// open always emerges freshly from this newly clicked point instead of
/// flying across the screen from a previously closed trigger.
pub fn record_pop_origin(key: impl Into<ElementId>, position: Point<Pixels>) {
    record_pop_launch(key, position, None);
}

/// Record both a window-space click origin and an explicit resting
/// [`PopTarget`] destination for `key`.
pub fn record_pop_origin_to(
    key: impl Into<ElementId>,
    position: Point<Pixels>,
    target: PopTarget,
) {
    record_pop_launch(key, position, Some(target));
}

fn record_pop_launch(
    key: impl Into<ElementId>,
    position: Point<Pixels>,
    target: Option<PopTarget>,
) {
    let key = key.into();
    if let Ok(mut queue) = POP_LAUNCHES.lock() {
        if let Some(pos) = queue.iter().position(|(k, _)| k == &key) {
            queue.remove(pos);
        }
        if queue.len() >= MAX_POP_LAUNCHES {
            queue.pop_front();
        }
        queue.push_back((
            key.clone(),
            PopLaunch {
                origin: position,
                target,
            },
        ));
        POP_LAUNCH_COUNT.store(queue.len(), Ordering::Relaxed);
    }
    crate::reset_transition(&key);
}

/// Clear any previously recorded launch origin for `key`.
///
/// Useful when opening a surface via a keyboard shortcut so it falls back
/// cleanly to centered presentation instead of emerging from an older click.
pub fn clear_pop_origin(key: impl Into<ElementId>) {
    let key = key.into();
    if let Ok(mut queue) = POP_LAUNCHES.lock() {
        if let Some(pos) = queue.iter().position(|(k, _)| k == &key) {
            queue.remove(pos);
            POP_LAUNCH_COUNT.store(queue.len(), Ordering::Relaxed);
        }
    }
    crate::reset_transition(&key);
}

/// Read the latest recorded launch metadata for `key`, if any.
#[inline]
pub fn pop_launch(key: &ElementId) -> Option<PopLaunch> {
    if POP_LAUNCH_COUNT.load(Ordering::Relaxed) == 0 {
        return None;
    }
    POP_LAUNCHES
        .lock()
        .ok()
        .and_then(|queue| queue.iter().rev().find(|(k, _)| k == key).map(|(_, v)| *v))
}

/// Read the latest recorded window-space launch origin for `key`, if any.
pub fn pop_origin(key: &ElementId) -> Option<Point<Pixels>> {
    pop_launch(key).map(|l| l.origin)
}

/// Extension trait that gives **any** GPUI [`InteractiveElement`] the ability
/// to act as a click-origin launcher for a floating modal, sheet, or popover.
///
/// Captures mouse-down in the **Capture** phase so child or sibling
/// `stop_propagation()` handlers on the same button never block origin
/// recording.
pub trait PopOriginExt: InteractiveElement + Sized {
    /// Record this element's click coordinates on left mouse-down so any
    /// surface keyed by `target_id` emerges from (and folds back into) this
    /// exact point.
    fn pop_origin(self, target_id: impl Into<ElementId>) -> Self {
        let key = target_id.into();
        self.capture_any_mouse_down(move |event, _window, _cx| {
            if event.button == MouseButton::Left {
                record_pop_origin(key.clone(), event.position);
            }
        })
    }

    /// Like [`Self::pop_origin`], but also overrides the resting destination
    /// (`PopTarget::Center`, `PopTarget::NearOrigin`, `PopTarget::Normalized`,
    /// or `PopTarget::Point`) for this specific trigger.
    fn pop_origin_to(self, target_id: impl Into<ElementId>, target: PopTarget) -> Self {
        let key = target_id.into();
        self.capture_any_mouse_down(move |event, _window, _cx| {
            if event.button == MouseButton::Left {
                record_pop_origin_to(key.clone(), event.position, target);
            }
        })
    }
}

impl<T: InteractiveElement + Sized> PopOriginExt for T {}

/// Where an origin-anchored surface comes to rest when open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PopTarget {
    /// Position the surface right beside/below the clicked trigger,
    /// auto-flipping when near the right edge and clamping strictly inside
    /// the container bounds.
    NearOrigin,
    /// Rest centered inside the container (`(0.5, 0.5)`) while emerging from
    /// the exact clicked trigger and shrinking back into it on close.
    Center,
    /// Rest with the surface's center aligned to a normalized `(rx, ry)` point
    /// inside the container (e.g. `(0.5, 0.35)` = horizontally centered, 35%
    /// from top), clamped within `viewport_margin`.
    Normalized(f32, f32),
    /// Rest at an explicit container-local top-left coordinate, clamped within
    /// `viewport_margin`.
    Point(Point<Pixels>),
}

/// Layout and spring configuration for origin-anchored pop transitions.
#[derive(Clone, Copy, Debug)]
pub struct PopConfig {
    /// Default resting destination when the trigger didn't specify one via
    /// [`PopOriginExt::pop_origin_to`].
    pub target: PopTarget,
    /// Approximate resting size of the floating surface used for clamping and
    /// grow-in / shrink-out morphing.
    pub size: Size<Pixels>,
    /// Minimum padding kept from container edges when clamping.
    pub viewport_margin: Pixels,
    /// Gap between the clicked point and the resting edge in
    /// [`PopTarget::NearOrigin`].
    pub anchor_gap: Pixels,
    /// Fraction (`0.0..=1.0`) of the vector from the resting center back to
    /// the exact click point used as the collapsed start position. Defaults
    /// to `1.0` so the surface literally emerges out of the clicked button.
    pub origin_pull: f32,
    /// Optional per-axis cap on the start offset (`None` = emerge directly
    /// from the clicked button at any distance).
    pub max_pull: Option<Pixels>,
    /// Horizontal & vertical scale ratios `(sx, sy)` in `(0.1..=1.0]` used as
    /// the collapsed starting size so the surface physically grows from small
    /// to full size as it emerges (and shrinks back on close).
    pub initial_scale: (f32, f32),
    /// Vertical offset used when no click origin was recorded (e.g. keyboard
    /// shortcut opens).
    pub fallback_offset_y: Pixels,
    /// Spring physics curve driving position, size, and opacity.
    pub spring: Spring,
    /// Fallback duration (springs settle analytically regardless of duration).
    pub duration: Duration,
}

impl PopConfig {
    /// Default preset: opens near the clicked trigger (`PopTarget::NearOrigin`),
    /// emerging directly from the clicked button and growing from small to
    /// full size. Triggers can still override the destination per-button via
    /// [`PopOriginExt::pop_origin_to`].
    pub fn new(size: Size<Pixels>) -> Self {
        Self::near_origin(size)
    }

    /// Smart popover / edit-sheet preset that opens near the clicked trigger
    /// (auto-clamped inside the container), growing from small to full size
    /// directly out of the click point.
    pub fn near_origin(size: Size<Pixels>) -> Self {
        Self {
            target: PopTarget::NearOrigin,
            size,
            viewport_margin: px(16.0),
            anchor_gap: px(12.0),
            origin_pull: 1.0,
            max_pull: None,
            initial_scale: (0.42, 0.32),
            fallback_offset_y: px(14.0),
            spring: Spring::new(340.0, 30.0),
            duration: Duration::from_millis(240),
        }
    }

    /// Centered modal preset that grows directly out of the clicked button
    /// into the center of the container and shrinks back into that button on
    /// close.
    pub fn center_from_origin(size: Size<Pixels>) -> Self {
        Self {
            target: PopTarget::Center,
            size,
            viewport_margin: px(16.0),
            anchor_gap: px(12.0),
            origin_pull: 1.0,
            max_pull: None,
            initial_scale: (0.42, 0.32),
            fallback_offset_y: px(14.0),
            spring: Spring::new(340.0, 30.0),
            duration: Duration::from_millis(240),
        }
    }

    /// Override the default resting destination (`NearOrigin`, `Center`,
    /// `Normalized(rx, ry)`, or `Point(pt)`).
    pub fn target(mut self, target: PopTarget) -> Self {
        self.target = target;
        self
    }

    pub fn viewport_margin(mut self, margin: Pixels) -> Self {
        self.viewport_margin = margin;
        self
    }

    pub fn anchor_gap(mut self, gap: Pixels) -> Self {
        self.anchor_gap = gap;
        self
    }

    pub fn origin_pull(mut self, pull: f32) -> Self {
        self.origin_pull = pull.clamp(0.0, 1.0);
        self
    }

    pub fn max_pull(mut self, max_pull: Option<Pixels>) -> Self {
        self.max_pull = max_pull;
        self
    }

    /// Set uniform starting scale `(s, s)` for the grow-in / shrink-out morph.
    pub fn initial_scale(mut self, scale: f32) -> Self {
        let s = scale.clamp(0.15, 1.0);
        self.initial_scale = (s, s);
        self
    }

    /// Set independent `(scale_x, scale_y)` starting ratios for the morph.
    pub fn initial_scale_xy(mut self, sx: f32, sy: f32) -> Self {
        self.initial_scale = (sx.clamp(0.15, 1.0), sy.clamp(0.15, 1.0));
        self
    }

    pub fn fallback_offset_y(mut self, offset: Pixels) -> Self {
        self.fallback_offset_y = offset;
        self
    }

    pub fn spring(mut self, spring: Spring) -> Self {
        self.spring = spring;
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Resolve container-local `(rest, closed)` coordinates & sizes given
    /// `container_bounds` (in window space) and an optional recorded launch.
    pub fn resolve(
        &self,
        container_bounds: Bounds<Pixels>,
        launch: Option<PopLaunch>,
    ) -> PopGeometry {
        let cw = f32::from(container_bounds.size.width).max(1.0);
        let ch = f32::from(container_bounds.size.height).max(1.0);
        let w = f32::from(self.size.width).min(cw);
        let h = f32::from(self.size.height).min(ch);
        let margin = f32::from(self.viewport_margin).max(0.0);
        let gap = f32::from(self.anchor_gap).max(0.0);

        let max_x = (cw - w - margin).max(margin);
        let max_y = (ch - h - margin).max(margin);
        let center_x = ((cw - w) * 0.5).clamp(margin, max_x);
        let center_y = ((ch - h) * 0.5).clamp(margin, max_y);

        let closed_w = (w * self.initial_scale.0).max(56.0);
        let closed_h = (h * self.initial_scale.1).max(48.0);
        let rest_size = size(px(w), px(h));
        let closed_size = size(px(closed_w), px(closed_h));

        let Some(launch) = launch else {
            let (rest_x, rest_y) = match self.target {
                PopTarget::NearOrigin | PopTarget::Center => (center_x, center_y),
                PopTarget::Normalized(rx, ry) => (
                    (cw * rx - w * 0.5).clamp(margin, max_x),
                    (ch * ry - h * 0.5).clamp(margin, max_y),
                ),
                PopTarget::Point(pt) => (
                    f32::from(pt.x).clamp(margin, max_x),
                    f32::from(pt.y).clamp(margin, max_y),
                ),
            };
            let rest_cx = rest_x + w * 0.5;
            let rest_cy = rest_y + h * 0.5;
            return PopGeometry {
                rest: point(px(rest_x), px(rest_y)),
                closed: point(
                    px(rest_cx - closed_w * 0.5),
                    px(rest_cy - closed_h * 0.5 + f32::from(self.fallback_offset_y)),
                ),
                rest_size,
                closed_size,
                has_origin: false,
            };
        };

        let lx = f32::from(launch.origin.x - container_bounds.origin.x).clamp(0.0, cw);
        let ly = f32::from(launch.origin.y - container_bounds.origin.y).clamp(0.0, ch);
        let effective_target = launch.target.unwrap_or(self.target);

        let (rest_x, rest_y) = match effective_target {
            PopTarget::Center => (center_x, center_y),
            PopTarget::Normalized(rx, ry) => (
                (cw * rx - w * 0.5).clamp(margin, max_x),
                (ch * ry - h * 0.5).clamp(margin, max_y),
            ),
            PopTarget::Point(pt) => (
                f32::from(pt.x).clamp(margin, max_x),
                f32::from(pt.y).clamp(margin, max_y),
            ),
            PopTarget::NearOrigin => {
                // Horizontal: prefer opening to the right of the click; flip
                // left when close to the right edge; otherwise center around
                // the click and clamp cleanly inside the container.
                let rx = if lx + gap + w + margin <= cw {
                    lx + gap
                } else if lx - gap - w >= margin {
                    lx - gap - w
                } else {
                    (lx - w * 0.5).clamp(margin, max_x)
                };

                // Vertical: header-area clicks open cleanly just below the
                // trigger; mid/lower clicks align slightly above the pointer
                // and clamp strictly inside the container.
                let ry = if ly < 96.0 {
                    (ly + gap).clamp(margin, max_y)
                } else {
                    (ly - 28.0).clamp(margin, max_y)
                };

                (rx.clamp(margin, max_x), ry)
            }
        };

        let rest_cx = rest_x + w * 0.5;
        let rest_cy = rest_y + h * 0.5;
        let mut dx = (lx - rest_cx) * self.origin_pull;
        let mut dy = (ly - rest_cy) * self.origin_pull;
        if let Some(cap) = self.max_pull {
            let cap = f32::from(cap).max(0.0);
            dx = dx.clamp(-cap, cap);
            dy = dy.clamp(-cap, cap);
        }
        let closed_cx = rest_cx + dx;
        let closed_cy = rest_cy + dy;

        PopGeometry {
            rest: point(px(rest_x), px(rest_y)),
            closed: point(
                px(closed_cx - closed_w * 0.5),
                px(closed_cy - closed_h * 0.5),
            ),
            rest_size,
            closed_size,
            has_origin: true,
        }
    }
}

/// Resolved container-local coordinates & sizes for an origin-anchored pop
/// surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopGeometry {
    /// Resting top-left position when `open == true`.
    pub rest: Point<Pixels>,
    /// Collapsed start/end top-left position when `open == false`.
    pub closed: Point<Pixels>,
    /// Full resting `(width, max_height)` when `open == true`.
    pub rest_size: Size<Pixels>,
    /// Compact starting `(width, max_height)` when `open == false`.
    pub closed_size: Size<Pixels>,
    /// Whether a recorded click origin was used (vs centered fallback).
    pub has_origin: bool,
}

/// Extension trait for turning any styled, stateful GPUI element into a
/// floating surface that grows out of (and shrinks back into) the trigger
/// element's click point.
pub trait PopTransitionExt:
    IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static
{
    /// Animate this element from the recorded click origin for `id` (within
    /// the full window viewport) into its resting position & full size when
    /// `open` is `true`, and back into the click origin when `open` becomes
    /// `false`.
    fn with_pop_origin(
        self,
        id: impl Into<ElementId>,
        open: bool,
        window: &Window,
        config: PopConfig,
    ) -> AnimatedWrapper<Self> {
        let viewport = window.viewport_size();
        let bounds = Bounds::new(point(px(0.0), px(0.0)), viewport);
        self.with_pop_origin_in(id, open, bounds, config)
    }

    /// Like [`Self::with_pop_origin`], but resolves coordinates relative to a
    /// sub-container's window-space `container_bounds` (for example, an
    /// overlay mounted inside a content pane next to a sidebar).
    fn with_pop_origin_in(
        self,
        id: impl Into<ElementId>,
        open: bool,
        container_bounds: Bounds<Pixels>,
        config: PopConfig,
    ) -> AnimatedWrapper<Self> {
        let id = id.into();
        let geom = config.resolve(container_bounds, pop_launch(&id));
        self.absolute()
            .overflow_hidden()
            .left(geom.closed.x)
            .top(geom.closed.y)
            .w(geom.closed_size.width)
            .max_h(geom.closed_size.height)
            .opacity(0.0)
            .with_transition(id)
            .transition_when_else(
                open,
                config.duration,
                config.spring,
                move |el| {
                    el.left(geom.rest.x)
                        .top(geom.rest.y)
                        .w(geom.rest_size.width)
                        .max_h(geom.rest_size.height)
                        .opacity(1.0)
                },
                move |el| {
                    el.left(geom.closed.x)
                        .top(geom.closed.y)
                        .w(geom.closed_size.width)
                        .max_h(geom.closed_size.height)
                        .opacity(0.0)
                },
            )
    }
}

impl<
    T: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static,
> PopTransitionExt for T
{
}
