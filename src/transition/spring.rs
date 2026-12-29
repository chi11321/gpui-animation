//! Analytical damped harmonic oscillator (spring) physics for GPUI animations.
//!
//! Because [`Spring`] solves the differential equation
//! `m * x'' + c * x' + k * (x - 1) = 0` in closed form, it is unconditionally
//! stable at any frame rate, supports velocity continuity when an animation is
//! interrupted mid-flight, and implements [`Transition`] directly so it drops
//! straight into `.transition_when_else(...)` and `.transition_on_hover(...)`.

use std::time::{Duration, Instant};

use crate::transition::Transition;

/// Settling thresholds (in normalized `[0, 1]` progress space).
const POS_EPSILON: f32 = 0.001;
const VEL_EPSILON: f32 = 0.001;
/// Hard safety cap so even degenerate springs always settle.
const MAX_SPRING_SECS: f32 = 4.0;

/// Closed-form damped spring transition.
///
/// Motion moves from normalized `0.0` → `1.0` with optional initial velocity
/// (carried automatically across mid-flight interruptions by the engine).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Spring stiffness `k` (higher = snappier).
    pub stiffness: f32,
    /// Damping coefficient `c` (higher = less bounce).
    pub damping: f32,
    /// Mass `m` (higher = heavier inertia).
    pub mass: f32,
}

impl Default for Spring {
    fn default() -> Self {
        Self::smooth()
    }
}

impl Spring {
    /// Create a custom spring with `mass = 1.0`.
    pub const fn new(stiffness: f32, damping: f32) -> Self {
        Self {
            stiffness,
            damping,
            mass: 1.0,
        }
    }

    /// Override the spring's mass (clamped away from zero when evaluated).
    pub const fn mass(mut self, mass: f32) -> Self {
        self.mass = mass;
        self
    }

    /// Crisp, responsive UI spring (critically damped, ~180 ms settle).
    /// Great for hover highlights, toggles, segmented controls, and popovers.
    pub const fn snappy() -> Self {
        Self::new(420.0, 41.0)
    }

    /// Silky, weightless spatial spring (critically damped, ~280 ms settle).
    /// Great for sidebars, drawers, tab page slides, and expanding panels.
    pub const fn smooth() -> Self {
        Self::new(260.0, 32.0)
    }

    /// Expressive spring with a subtle, controlled overshoot (~340 ms settle).
    pub const fn bouncy() -> Self {
        Self::new(300.0, 22.0)
    }

    /// Evaluate normalized `(position, velocity)` at `t_secs` seconds given
    /// `initial_velocity` (normalized units per second).
    ///
    /// At `t = 0`: `position = 0.0`, `velocity = initial_velocity`.
    /// As `t → ∞`: `position → 1.0`, `velocity → 0.0`.
    #[inline]
    pub fn sample_with_velocity(&self, t_secs: f32, initial_velocity: f32) -> (f32, f32) {
        if t_secs <= 0.0 {
            return (0.0, initial_velocity);
        }

        let m = self.mass.max(1e-4);
        let k = self.stiffness.max(1e-4);
        let c = self.damping.max(0.0);

        let omega0 = (k / m).sqrt();
        // Since sqrt(k * m) == sqrt(k / m) * m == omega0 * m, avoids a second sqrt.
        let zeta = c / (2.0 * omega0 * m);

        // Solve for displacement y(t) = x(t) - 1, where y(0) = -1, y'(0) = v0.
        let y0 = -1.0_f32;
        let v0 = initial_velocity;

        let (y, v) = if zeta < 1.0 - 1e-5 {
            // Underdamped (gentle oscillation)
            let zeta_omega = zeta * omega0;
            let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta_omega * t_secs).exp();
            let a = y0;
            let b = (v0 + zeta_omega * y0) / omega_d;
            let (sin, cos) = (omega_d * t_secs).sin_cos();
            let y = decay * (a * cos + b * sin);
            let v = decay
                * ((-zeta_omega * a + omega_d * b) * cos
                    + (-zeta_omega * b - omega_d * a) * sin);
            (y, v)
        } else if (zeta - 1.0).abs() <= 1e-5 {
            // Critically damped (fastest settle without overshoot)
            let decay = (-omega0 * t_secs).exp();
            let a = y0;
            let b = v0 + omega0 * y0;
            let at_b = a + b * t_secs;
            let y = decay * at_b;
            let v = decay * (b - omega0 * at_b);
            (y, v)
        } else {
            // Overdamped
            let s = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega0 * (zeta - s);
            let r2 = -omega0 * (zeta + s);
            let c2 = (v0 - r1 * y0) / (r2 - r1);
            let c1 = y0 - c2;
            let e1 = (r1 * t_secs).exp();
            let e2 = (r2 * t_secs).exp();
            let y = c1 * e1 + c2 * e2;
            let v = c1 * r1 * e1 + c2 * r2 * e2;
            (y, v)
        };

        (1.0 + y, v)
    }

    /// Evaluate `(position, velocity, settled)` in a single closed-form pass,
    /// avoiding computing `exp`/`sin`/`cos` twice per frame.
    #[inline]
    pub fn sample_or_settle(&self, t_secs: f32, initial_velocity: f32) -> (f32, f32, bool) {
        if t_secs >= MAX_SPRING_SECS {
            return (1.0, 0.0, true);
        }
        let (pos, vel) = self.sample_with_velocity(t_secs, initial_velocity);
        if (1.0 - pos).abs() < POS_EPSILON && vel.abs() < VEL_EPSILON {
            (1.0, 0.0, true)
        } else {
            (pos, vel, false)
        }
    }

    /// Returns `true` when the spring has converged within settling tolerance.
    #[inline]
    pub fn is_settled(&self, t_secs: f32, initial_velocity: f32) -> bool {
        self.sample_or_settle(t_secs, initial_velocity).2
    }
}

impl Transition for Spring {
    #[inline]
    fn sample_at(&self, elapsed_secs: f32, _duration: Duration) -> (f32, bool) {
        let (pos, _, settled) = self.sample_or_settle(elapsed_secs, 0.0);
        (pos, settled)
    }

    #[inline]
    fn run(&self, start: Instant, _duration: Duration) -> f32 {
        self.sample_or_settle(crate::transition::scaled_elapsed_secs(start), 0.0)
            .0
    }

    #[inline]
    fn calculate(&self, t: f32) -> f32 {
        // Fallback when called as a normalized [0, 1] curve (assumes ~0.5s window).
        self.sample_with_velocity(t * 0.5, 0.0).0
    }

    #[inline]
    fn is_finished(&self, start: Instant, _duration: Duration) -> bool {
        self.is_settled(crate::transition::scaled_elapsed_secs(start), 0.0)
    }

    #[inline]
    fn as_spring(&self) -> Option<Spring> {
        Some(*self)
    }
}
