//! Mount/unmount lifecycle helper (`Presence`) so overlays, dialogs, tooltips,
//! and toast notifications can play their exit animation before unmounting
//! without manual `smol::Timer` bookkeeping.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, Window};

use crate::transition::{IntoArcTransition, Transition, TransitionKind, time_scale};

/// Current lifecycle phase of a [`Presence`]-managed element.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresencePhase {
    /// Element is mounting and animating from `0.0` → `1.0`.
    Entering,
    /// Element is fully visible (`1.0`).
    Present,
    /// Element is closing and animating from `1.0` → `0.0`.
    Exiting,
    /// Exit animation finished; caller may skip rendering the element.
    Absent,
}

/// Sampled state returned by [`Presence::sample`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresenceSample {
    pub phase: PresencePhase,
    /// Animated progress in `[0.0, 1.0]` (`0.0` = absent, `1.0` = present).
    pub progress: f32,
}

impl PresenceSample {
    /// Returns `true` while the element should stay mounted in the tree.
    #[inline]
    pub const fn is_mounted(self) -> bool {
        !matches!(self.phase, PresencePhase::Absent)
    }
}

#[derive(Clone)]
struct PresenceState {
    present: bool,
    from: f32,
    to: f32,
    cur: f32,
    /// `None` on the first mount frame when `latch_enter` is enabled so a
    /// heavy mount pass never skips the start of the entrance transition.
    start_at: Option<Instant>,
    duration: Duration,
    transition: TransitionKind,
    running: bool,
}

/// Tracks enter/exit transitions for conditionally shown elements directly in
/// GPUI's window element state table, automatically requesting animation frames
/// while moving.
///
/// Zero per-frame heap allocations for all built-in easing curves and springs
/// (no `Entity` allocation, no observer subscription, no `NamedChild` box).
///
/// Supports optional asymmetric exit timings via [`Self::exit`] and
/// first-VSync entrance latching via [`Self::latch_enter`].
///
/// ```ignore
/// let p = Presence::new("my-modal", self.open, Duration::from_millis(180), EaseOutCubic)
///     .exit(Duration::from_millis(140), EaseOutCubic)
///     .sample(window, cx);
/// if p.is_mounted() {
///     div().opacity(p.progress)
/// }
/// ```
pub struct Presence {
    id: ElementId,
    present: bool,
    enter_duration: Duration,
    enter_transition: TransitionKind,
    exit_duration: Option<Duration>,
    exit_transition: Option<TransitionKind>,
    latch_enter: bool,
}

impl Presence {
    #[inline]
    pub fn new<T, I>(
        id: impl Into<ElementId>,
        present: bool,
        duration: Duration,
        transition: I,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        Self {
            id: id.into(),
            present,
            enter_duration: duration,
            enter_transition: TransitionKind::from_input(transition),
            exit_duration: None,
            exit_transition: None,
            latch_enter: false,
        }
    }

    #[inline]
    pub(crate) fn with_transition_kind(
        id: impl Into<ElementId>,
        present: bool,
        duration: Duration,
        transition: TransitionKind,
    ) -> Self {
        Self {
            id: id.into(),
            present,
            enter_duration: duration,
            enter_transition: transition,
            exit_duration: None,
            exit_transition: None,
            latch_enter: false,
        }
    }

    /// Specify an asymmetric exit duration and transition curve (used when
    /// `present` flips from `true` to `false`).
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

    #[inline]
    pub(crate) fn exit_kind(mut self, duration: Duration, transition: TransitionKind) -> Self {
        self.exit_duration = Some(duration);
        self.exit_transition = Some(transition);
        self
    }

    /// Defer latching `start_at` to the first VSync tick after mounting fresh
    /// from hidden (`cur <= 0.01`), preventing a heavy mount pass from eating
    /// the start of the entrance curve.
    #[inline]
    pub fn latch_enter(mut self, latch: bool) -> Self {
        self.latch_enter = latch;
        self
    }

    pub fn sample(self, window: &mut Window, _cx: &mut App) -> PresenceSample {
        // Store `PresenceState` directly in GPUI's `(GlobalElementId, TypeId)`
        // element state slot: auto-GC'd on unmount, distinct from `div().id(...)`
        // and `AnimatedWrapper`, with zero `Entity` / observer / `NamedChild` overhead.
        let sample = window.with_global_id(self.id, |global_id, window| {
            window.with_element_state::<PresenceState, _>(global_id, |prev_state, _window| {
                let mut state = match prev_state {
                    Some(s) => s,
                    None => {
                        let v = if self.present { 1.0 } else { 0.0 };
                        PresenceState {
                            present: self.present,
                            from: v,
                            to: v,
                            cur: v,
                            start_at: None,
                            duration: self.enter_duration,
                            transition: self.enter_transition.clone(),
                            running: false,
                        }
                    }
                };

                let target = if self.present { 1.0 } else { 0.0 };
                let mut now_cache: Option<Instant> = None;

                // Advance existing transition first so reversals capture exact `cur`.
                if state.running {
                    let now = *now_cache.get_or_insert_with(Instant::now);
                    if let Some(start_at) = state.start_at {
                        let elapsed_secs =
                            now.saturating_duration_since(start_at).as_secs_f32() * time_scale();
                        let (raw, finished) =
                            state.transition.sample_at(elapsed_secs, state.duration);
                        if finished {
                            state.cur = state.to;
                            state.running = false;
                            state.start_at = None;
                        } else {
                            state.cur = state.from + (state.to - state.from) * raw;
                        }
                    } else {
                        state.start_at = Some(now);
                        state.cur = state.from;
                    }
                }

                // Detect target flip.
                if state.present != self.present {
                    let (dur, trans) = if self.present {
                        (self.enter_duration, self.enter_transition)
                    } else {
                        (
                            self.exit_duration.unwrap_or(self.enter_duration),
                            self.exit_transition.unwrap_or(self.enter_transition),
                        )
                    };
                    let is_spring = trans.is_spring();
                    state.present = self.present;
                    state.from = state.cur;
                    state.to = target;
                    state.start_at = if self.latch_enter && self.present && state.cur <= 0.01 {
                        None
                    } else {
                        Some(*now_cache.get_or_insert_with(Instant::now))
                    };
                    state.transition = trans;
                    if dur.is_zero() && !is_spring {
                        state.cur = target;
                        state.running = false;
                    } else {
                        let frac = (state.to - state.from).abs().clamp(0.0, 1.0);
                        state.duration = if is_spring {
                            dur
                        } else {
                            dur.mul_f32(frac.max(0.05))
                        };
                        state.running = (state.to - state.from).abs() > f32::EPSILON;
                    }
                }

                let phase = match (state.running, state.present) {
                    (true, true) => PresencePhase::Entering,
                    (false, true) => PresencePhase::Present,
                    (true, false) => PresencePhase::Exiting,
                    (false, false) => PresencePhase::Absent,
                };

                let sample = PresenceSample {
                    phase,
                    progress: state.cur.clamp(0.0, 1.0),
                };

                (sample, state)
            })
        });

        if matches!(
            sample.phase,
            PresencePhase::Entering | PresencePhase::Exiting
        ) {
            window.request_animation_frame();
        }

        sample
    }
}
