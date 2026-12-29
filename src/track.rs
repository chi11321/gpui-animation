//! Generic N-dimensional animated value tracks (`MotionTrack<N>`) and color
//! interpolation helpers for GPUI 0.3.
//!
//! Replaces scattered hand-rolled `from / to / cur / started_at / duration /
//! running / advance()` state machines with one reusable, allocation-free
//! primitive that automatically obeys global [`crate::set_time_scale`] and
//! supports both duration-based easing curves (including [`crate::transition::general::Delay`])
//! and analytical springs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::Hsla;

use crate::transition::{IntoArcTransition, Transition, TransitionKind, time_scale};

/// Shortest-path HSLA color interpolation with achromatic hue handling and
/// `[0, 1]` channel clamping (safe for spring overshoot).
#[inline]
pub fn lerp_hsla(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);

    // Fast path: same hue/saturation/lightness, only alpha differs.
    if a.h == b.h && a.s == b.s && a.l == b.l {
        return Hsla {
            h: a.h,
            s: a.s,
            l: a.l,
            a: (a.a + (b.a - a.a) * t).clamp(0.0, 1.0),
        };
    }

    let h_from = if a.s <= 0.0 || a.l <= 0.0 || a.l >= 1.0 {
        b.h
    } else {
        a.h
    };
    let h_to = if b.s <= 0.0 || b.l <= 0.0 || b.l >= 1.0 {
        a.h
    } else {
        b.h
    };
    let mut dh = h_to - h_from;
    if dh > 0.5 {
        dh -= 1.0;
    } else if dh < -0.5 {
        dh += 1.0;
    }
    Hsla {
        h: (h_from + dh * t).rem_euclid(1.0),
        s: (a.s + (b.s - a.s) * t).clamp(0.0, 1.0),
        l: (a.l + (b.l - a.l) * t).clamp(0.0, 1.0),
        a: (a.a + (b.a - a.a) * t).clamp(0.0, 1.0),
    }
}

/// Reusable N-dimensional animated value (`N = 1` scalar, `N = 2` point,
/// `N = 4` rect `[x, y, w, h]`) driven by any [`Transition`].
///
/// - Zero heap allocations for all built-in easing curves and springs.
/// - Obeys global [`crate::set_time_scale`] automatically.
/// - Supports optional first-VSync latching (`latch_first_frame = true`) so a
///   heavy mount or layout-recompute frame never eats into the start of a
///   glide or entrance animation.
/// - Safe for mid-flight retargeting: captures the live `cur` value as the new
///   `from` endpoint with zero discontinuity.
#[derive(Clone)]
pub struct MotionTrack<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    cur: [f32; N],
    started_at: Option<Instant>,
    duration: Duration,
    transition: TransitionKind,
    running: bool,
}

/// Convenience alias for a 1D animated scalar.
pub type MotionScalar = MotionTrack<1>;

impl<const N: usize> MotionTrack<N> {
    /// Create a settled track at `initial` with zero heap allocation.
    #[inline]
    pub const fn new(initial: [f32; N]) -> Self {
        Self {
            from: initial,
            to: initial,
            cur: initial,
            started_at: None,
            duration: Duration::ZERO,
            transition: TransitionKind::ease_out_cubic(),
            running: false,
        }
    }

    /// Current interpolated value.
    #[inline]
    pub const fn current(&self) -> [f32; N] {
        self.cur
    }

    /// Target endpoint value.
    #[inline]
    pub const fn target(&self) -> [f32; N] {
        self.to
    }

    /// Whether the track is currently animating and needs another frame.
    #[inline]
    pub const fn is_running(&self) -> bool {
        self.running
    }

    /// Snap immediately to `value` and stop any running animation.
    #[inline]
    pub fn snap(&mut self, value: [f32; N]) {
        self.from = value;
        self.to = value;
        self.cur = value;
        self.started_at = None;
        self.duration = Duration::ZERO;
        self.running = false;
    }

    /// Animate from the current live value toward `target`.
    ///
    /// When `latch_first_frame` is `true`, `started_at` is left as `None` and
    /// latched on the next [`Self::advance`] call so a heavy mount/layout frame
    /// never skips the beginning of the transition.
    #[inline]
    pub fn retarget<T, I>(
        &mut self,
        target: [f32; N],
        duration: Duration,
        transition: I,
        now: Instant,
        latch_first_frame: bool,
    ) where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.retarget_kind(
            target,
            duration,
            TransitionKind::from_input(transition),
            now,
            latch_first_frame,
        );
    }

    /// Like [`Self::retarget`], accepting a pre-boxed `Arc<dyn Transition>`.
    #[inline]
    pub fn retarget_arc(
        &mut self,
        target: [f32; N],
        duration: Duration,
        transition: Arc<dyn Transition>,
        now: Instant,
        latch_first_frame: bool,
    ) {
        self.retarget_kind(
            target,
            duration,
            TransitionKind::from_arc_ref(&transition),
            now,
            latch_first_frame,
        );
    }

    #[inline]
    fn retarget_kind(
        &mut self,
        target: [f32; N],
        duration: Duration,
        transition: TransitionKind,
        now: Instant,
        latch_first_frame: bool,
    ) {
        let mut max_diff = 0.0_f32;
        for i in 0..N {
            let d = (target[i] - self.cur[i]).abs();
            if d > max_diff {
                max_diff = d;
            }
        }
        if max_diff <= f32::EPSILON || (duration.is_zero() && !transition.is_spring()) {
            self.snap(target);
            return;
        }
        self.from = self.cur;
        self.to = target;
        self.duration = duration;
        self.transition = transition;
        self.started_at = if latch_first_frame { None } else { Some(now) };
        self.running = true;
    }

    /// Seed an explicit `from -> to` transition (e.g. a FLIP layout delta
    /// `jump -> 0.0`) with optional first-VSync latching.
    #[inline]
    pub fn start_from<T, I>(
        &mut self,
        from: [f32; N],
        to: [f32; N],
        duration: Duration,
        transition: I,
        now: Instant,
        latch_first_frame: bool,
    ) where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.cur = from;
        self.retarget(to, duration, transition, now, latch_first_frame);
    }

    /// Advance the track to `now`. Returns `true` if still animating.
    #[inline]
    pub fn advance(&mut self, now: Instant) -> bool {
        if !self.running {
            return false;
        }
        let Some(started_at) = self.started_at else {
            self.started_at = Some(now);
            self.cur = self.from;
            return true;
        };

        let scaled_secs = now.saturating_duration_since(started_at).as_secs_f32() * time_scale();
        let (raw, finished) = self.transition.sample_at(scaled_secs, self.duration);

        if finished {
            self.cur = self.to;
            self.running = false;
            self.started_at = None;
            return false;
        }

        for i in 0..N {
            self.cur[i] = self.from[i] + (self.to[i] - self.from[i]) * raw;
        }
        true
    }
}

impl MotionScalar {
    /// Create a settled 1D scalar track.
    #[inline]
    pub const fn scalar(initial: f32) -> Self {
        Self::new([initial])
    }

    /// Current scalar value.
    #[inline]
    pub const fn value(&self) -> f32 {
        self.cur[0]
    }

    /// Target scalar value.
    #[inline]
    pub const fn target_value(&self) -> f32 {
        self.to[0]
    }

    /// Snap immediately to `value`.
    #[inline]
    pub fn snap_value(&mut self, value: f32) {
        self.snap([value]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::general::{Delay, Linear};

    #[test]
    fn motion_track_latches_first_frame_and_settles_cleanly() {
        crate::set_time_scale(1.0);
        let t0 = Instant::now();
        let mut track = MotionScalar::scalar(0.0);
        track.start_from(
            [100.0],
            [0.0],
            Duration::from_millis(200),
            Linear,
            t0,
            true,
        );
        assert!(track.is_running());
        assert!((track.value() - 100.0).abs() < 1e-4);

        // First advance latches `started_at`, holding at 100.0.
        let t1 = t0 + Duration::from_millis(16);
        assert!(track.advance(t1));
        assert!((track.value() - 100.0).abs() < 1e-4);

        // Halfway through: 50.0.
        assert!(track.advance(t1 + Duration::from_millis(100)));
        assert!((track.value() - 50.0).abs() < 1e-2);

        // Past duration: settled at 0.0.
        assert!(!track.advance(t1 + Duration::from_millis(220)));
        assert!(!track.is_running());
        assert!(track.value().abs() < 1e-4);
    }

    #[test]
    fn motion_track_4d_rect_interpolates_all_channels() {
        crate::set_time_scale(1.0);
        let t0 = Instant::now();
        let mut rect = MotionTrack::new([0.0, 0.0, 0.5, 1.0]);
        rect.retarget(
            [0.5, 0.0, 0.5, 1.0],
            Duration::from_millis(200),
            Linear,
            t0,
            false,
        );
        assert!(rect.advance(t0 + Duration::from_millis(100)));
        assert!((rect.current()[0] - 0.25).abs() < 1e-2);
        assert!(!rect.advance(t0 + Duration::from_millis(250)));
        assert_eq!(rect.current(), [0.5, 0.0, 0.5, 1.0]);
    }

    #[test]
    fn motion_track_respects_delay_wrapper() {
        crate::set_time_scale(1.0);
        let t0 = Instant::now();
        let mut track = MotionScalar::scalar(0.0);
        track.retarget(
            [100.0],
            Duration::from_millis(200),
            Delay::new(Duration::from_millis(100), Linear),
            t0,
            false,
        );
        // Still within the 100ms delay -> holds 0.0.
        assert!(track.advance(t0 + Duration::from_millis(50)));
        assert!(track.value().abs() < 1e-3);
        // 100ms into active duration (200ms total) -> 50.0.
        assert!(track.advance(t0 + Duration::from_millis(200)));
        assert!((track.value() - 50.0).abs() < 1e-2);
        // After delay + duration -> settled at 100.0.
        assert!(!track.advance(t0 + Duration::from_millis(310)));
        assert!((track.value() - 100.0).abs() < 1e-3);
    }
}
