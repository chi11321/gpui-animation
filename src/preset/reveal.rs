//! Reusable directional slide + opacity presence component (`Reveal`) for GPUI 0.3.
//!
//! Replaces hand-rolled `struct FooAnimState { from, to, cur, started_at, ... }`
//! wrappers for floating action pills, toolbar items, banners, and subtle
//! inline disclosures with one declarative element:
//!
//! ```ignore
//! use std::time::Duration;
//! use gpui::*;
//! use gpui_animation::prelude::*;
//!
//! Reveal::new("pane-pill", visible)
//!     .slide_y(px(-12.0))
//!     .enter(Duration::from_millis(320), EaseOutCubic)
//!     .exit(Duration::from_millis(240), EaseOutCubic)
//!     .child(my_pill_content)
//! ```

use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, Pixels, Refineable, RenderOnce,
    StyleRefinement, Styled, Window, div, px,
};

use crate::presence::Presence;
use crate::transition::{IntoArcTransition, Transition, TransitionKind};

/// Declarative presence wrapper that smoothly fades opacity (`0 -> 1`) and
/// slides along X and/or Y (`(slide_x, slide_y) -> (0, 0)`) when entering,
/// reverses smoothly when exiting, and unmounts its child cleanly once hidden.
///
/// - Zero per-frame heap allocations for built-in easing curves and springs.
/// - Automatically latches its start timestamp on the first VSync tick after
///   mounting from hidden so heavy mount frames never eat the start of the
///   entrance glide.
/// - Supports asymmetric enter & exit durations/curves.
/// - Automatically obeys global [`crate::set_time_scale`].
#[derive(IntoElement)]
pub struct Reveal {
    id: ElementId,
    visible: bool,
    slide_x: Pixels,
    slide_y: Pixels,
    enter_duration: Duration,
    enter_transition: TransitionKind,
    exit_duration: Option<Duration>,
    exit_transition: Option<TransitionKind>,
    /// When `true` (default), renders an empty `div().absolute().size_0()`
    /// while hidden so the hidden placeholder never disturbs sibling flex gaps.
    /// Set `.collapse_inline()` for flex-flow items that should shrink to
    /// `div().w_0().overflow_hidden()` when absent.
    collapse_inline: bool,
    has_style: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Reveal {
    #[inline]
    pub fn new(id: impl Into<ElementId>, visible: bool) -> Self {
        Self {
            id: id.into(),
            visible,
            slide_x: px(0.0),
            slide_y: px(0.0),
            enter_duration: Duration::from_millis(220),
            enter_transition: TransitionKind::ease_out_cubic(),
            exit_duration: None,
            exit_transition: None,
            collapse_inline: false,
            has_style: false,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// Horizontal offset applied when hidden (`progress = 0.0`), gliding to
    /// `0.0` at `progress = 1.0`.
    #[inline]
    pub fn slide_x(mut self, offset: Pixels) -> Self {
        self.slide_x = offset;
        self
    }

    /// Vertical offset applied when hidden (`progress = 0.0`), gliding to
    /// `0.0` at `progress = 1.0`. Negative values drop in from above; positive
    /// values rise up from below.
    #[inline]
    pub fn slide_y(mut self, offset: Pixels) -> Self {
        self.slide_y = offset;
        self
    }

    /// Configure the entrance duration and easing/spring curve.
    #[inline]
    pub fn enter<T, I>(mut self, duration: Duration, transition: I) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.enter_duration = duration;
        self.enter_transition = TransitionKind::from_input(transition);
        self
    }

    /// Configure an asymmetric exit duration and easing/spring curve. When
    /// omitted, exit reuses the entrance duration & curve.
    #[inline]
    pub fn exit<T, I>(mut self, duration: Duration, transition: I) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.exit_duration = Some(duration);
        self.exit_transition = Some(TransitionKind::from_input(transition));
        self
    }

    /// Render a zero-width inline placeholder (`div().w_0().overflow_hidden()`)
    /// when hidden instead of `.absolute().size_0()` (for flex-row items like
    /// toolbar slots).
    #[inline]
    pub fn collapse_inline(mut self) -> Self {
        self.collapse_inline = true;
        self
    }
}

impl Styled for Reveal {
    #[inline]
    fn style(&mut self) -> &mut StyleRefinement {
        self.has_style = true;
        &mut self.style
    }
}

impl ParentElement for Reveal {
    #[inline]
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Reveal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut presence = Presence::with_transition_kind(
            self.id,
            self.visible,
            self.enter_duration,
            self.enter_transition,
        )
        .latch_enter(true);

        if let (Some(dur), Some(trans)) = (self.exit_duration, self.exit_transition) {
            presence = presence.exit_kind(dur, trans);
        }

        let sample = presence.sample(window, cx);
        if !sample.is_mounted() || self.children.is_empty() {
            return if self.collapse_inline {
                div().w_0().overflow_hidden().into_any_element()
            } else {
                div().absolute().size_0().into_any_element()
            };
        }

        let p = sample.progress;
        let dx = f32::from(self.slide_x) * (1.0 - p);
        let dy = f32::from(self.slide_y) * (1.0 - p);

        let mut inner = div().relative();
        if p < 0.9999 {
            inner = inner.opacity(p);
        }
        if dx.abs() > 0.001 {
            inner = inner.left(px(dx));
        }
        if dy.abs() > 0.001 {
            inner = inner.top(px(dy));
        }
        inner = inner.children(self.children);

        // Avoid adding an extra wrapper layout node when no outer styles were
        // chained onto `Reveal`.
        if self.has_style {
            let mut wrapper: Div = div();
            wrapper.style().refine(&self.style);
            wrapper.child(inner).into_any_element()
        } else {
            inner.into_any_element()
        }
    }
}
