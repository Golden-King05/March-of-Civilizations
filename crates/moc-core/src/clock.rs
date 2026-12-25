//! Simulation clock: converts real elapsed time into whole simulation days.
//!
//! The renderer runs as fast as the display allows, but the simulation must
//! advance in discrete days at a rate that depends only on the selected speed,
//! never on frame rate. This module owns that conversion.

use serde::{Deserialize, Serialize};

/// Tolerance, in real seconds, for landing on a day boundary.
///
/// Far below anything a player could perceive, but far above the rounding
/// error of summing a few thousand frame deltas.
const DAY_BOUNDARY_EPSILON: f64 = 1e-9;

/// How fast the simulation advances, mirroring the five-speed control that
/// grand strategy players expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Speed {
    #[default]
    Paused,
    /// Slowest running speed.
    Speed1,
    Speed2,
    Speed3,
    Speed4,
    /// Fastest; runs days as quickly as the simulation can keep up.
    Speed5,
}

impl Speed {
    pub const RUNNING: [Speed; 5] = [
        Speed::Speed1,
        Speed::Speed2,
        Speed::Speed3,
        Speed::Speed4,
        Speed::Speed5,
    ];

    /// Real seconds that must pass before one simulation day elapses.
    ///
    /// `None` when paused, which is what stops the accumulator entirely.
    pub fn seconds_per_day(self) -> Option<f64> {
        match self {
            Speed::Paused => None,
            Speed::Speed1 => Some(1.0),
            Speed::Speed2 => Some(0.5),
            Speed::Speed3 => Some(0.25),
            Speed::Speed4 => Some(0.1),
            Speed::Speed5 => Some(0.02),
        }
    }

    /// Position on the 1-5 speed control, or 0 when paused.
    pub fn level(self) -> u8 {
        match self {
            Speed::Paused => 0,
            Speed::Speed1 => 1,
            Speed::Speed2 => 2,
            Speed::Speed3 => 3,
            Speed::Speed4 => 4,
            Speed::Speed5 => 5,
        }
    }

    /// Builds a speed from a 1-5 control position; anything else is paused.
    pub fn from_level(level: u8) -> Self {
        match level {
            1 => Speed::Speed1,
            2 => Speed::Speed2,
            3 => Speed::Speed3,
            4 => Speed::Speed4,
            5 => Speed::Speed5,
            _ => Speed::Paused,
        }
    }

    pub fn is_paused(self) -> bool {
        self == Speed::Paused
    }

    /// Next faster speed, saturating at the maximum. Unpauses from `Paused`.
    pub fn faster(self) -> Self {
        Self::from_level((self.level() + 1).clamp(1, 5))
    }

    /// Next slower running speed, saturating at the slowest. Never pauses:
    /// pausing is a separate, explicit action.
    pub fn slower(self) -> Self {
        Self::from_level(self.level().saturating_sub(1).max(1))
    }
}

/// Accumulates real time and emits whole simulation days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Clock {
    speed: Speed,
    /// Speed to restore when unpausing, so the pause key is a true toggle.
    resume_speed: Speed,
    /// Real seconds banked toward the next day boundary.
    #[serde(default)]
    accumulator: f64,
}

impl Clock {
    /// A clock that starts paused, which is how a freshly loaded game begins.
    pub fn new() -> Self {
        Self {
            speed: Speed::Paused,
            resume_speed: Speed::Speed3,
            accumulator: 0.0,
        }
    }

    pub fn speed(&self) -> Speed {
        self.speed
    }

    pub fn is_paused(&self) -> bool {
        self.speed.is_paused()
    }

    /// Sets the speed, remembering it as the resume target if it is a running
    /// speed. The accumulator is kept, so changing speed mid-day does not lose
    /// or duplicate progress toward the next day.
    pub fn set_speed(&mut self, speed: Speed) {
        if !speed.is_paused() {
            self.resume_speed = speed;
        }
        self.speed = speed;
    }

    /// Toggles between paused and the last running speed.
    pub fn toggle_pause(&mut self) {
        if self.speed.is_paused() {
            self.speed = self.resume_speed;
        } else {
            self.speed = Speed::Paused;
        }
    }

    pub fn faster(&mut self) {
        self.set_speed(self.speed.faster());
    }

    pub fn slower(&mut self) {
        self.set_speed(self.speed.slower());
    }

    /// `delta_seconds` cut down to no more than one day at the speed running. A game gives [`Self::advance`] a
    /// frame's time through this, so that a slow frame is not made up for by running several days in the next
    /// one, which would be slower still.
    pub fn at_most_a_day(&self, delta_seconds: f64) -> f64 {
        self.speed
            .seconds_per_day()
            .map_or(delta_seconds, |day| delta_seconds.min(day))
    }

    /// Banks `delta_seconds` of real time and returns how many whole
    /// simulation days elapsed.
    ///
    /// `max_days` caps the result so that a long stall — a breakpoint, a
    /// dragged window, a swapped-out process — cannot produce a burst of
    /// hundreds of ticks that stalls the game further. Time beyond the cap is
    /// discarded rather than carried, which keeps the game responsive at the
    /// cost of the clock running slightly slow after a hitch.
    pub fn advance(&mut self, delta_seconds: f64, max_days: u32) -> u32 {
        let Some(seconds_per_day) = self.speed.seconds_per_day() else {
            return 0;
        };
        // Guard against a non-finite or negative delta from a bad timer read.
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return 0;
        }

        self.accumulator += delta_seconds;

        // Nudge the accumulator over the boundary before flooring. Frame deltas
        // are not exactly representable — ten frames of 0.1s sum to slightly
        // under 1.0 — so without this a day that should tick lands one frame
        // late, every time, at any frame rate that divides the day evenly.
        let days = ((self.accumulator + DAY_BOUNDARY_EPSILON) / seconds_per_day).floor();
        if days <= 0.0 {
            return 0;
        }

        if days as u64 > u64::from(max_days) {
            self.accumulator = 0.0;
            return max_days;
        }

        let days = days as u32;
        // Clamp to zero: the epsilon above can push the subtraction just past
        // the banked time, and a negative accumulator would slow the next day.
        self.accumulator = (self.accumulator - f64::from(days) * seconds_per_day).max(0.0);
        days
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_frame_passes_one_day_and_no_more() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed5);
        // Part of a day is already banked, and then a frame takes a second.
        assert_eq!(clock.advance(0.015, 32), 0);
        for _ in 0..10 {
            assert_eq!(clock.advance(clock.at_most_a_day(1.0), 32), 1);
        }
    }

    #[test]
    fn paused_clock_never_advances() {
        let mut clock = Clock::new();
        assert!(clock.is_paused());
        assert_eq!(clock.advance(1000.0, 32), 0);
    }

    #[test]
    fn accumulates_partial_days_instead_of_dropping_them() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed1); // 1 real second per day
        // Ten 0.1s frames must produce exactly one day, not zero.
        let mut days = 0;
        for _ in 0..10 {
            days += clock.advance(0.1, 32);
        }
        assert_eq!(days, 1);
    }

    #[test]
    fn does_not_drift_over_a_long_run() {
        // Ten simulated minutes at 60 fps. Rounding error per frame must not
        // accumulate into lost or duplicated days over a real play session.
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed1); // one day per real second
        let frame = 1.0 / 60.0;
        let frames = 60 * 600;
        let days: u32 = (0..frames).map(|_| clock.advance(frame, 64)).sum();
        assert_eq!(days, 600, "expected 600 days over 600 simulated seconds");
    }

    #[test]
    fn speed_change_preserves_banked_time() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed1);
        assert_eq!(clock.advance(0.75, 32), 0); // 0.75s banked, no full day yet
        clock.set_speed(Speed::Speed2); // now 0.5s per day
        // The banked 0.75s alone already exceeds one day at the new speed.
        assert_eq!(clock.advance(0.0001, 32), 1);
    }

    #[test]
    fn long_stall_is_capped() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed5); // 0.02s per day => 60s is 3000 days
        assert_eq!(clock.advance(60.0, 32), 32);
        // The overflow is discarded, so the next frame starts clean.
        assert_eq!(clock.advance(0.001, 32), 0);
    }

    #[test]
    fn pause_toggle_restores_previous_speed() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed4);
        clock.toggle_pause();
        assert!(clock.is_paused());
        clock.toggle_pause();
        assert_eq!(clock.speed(), Speed::Speed4);
    }

    #[test]
    fn speed_controls_saturate_and_never_pause_implicitly() {
        let mut clock = Clock::new();
        // Speeding up from paused enters the slowest running speed.
        clock.faster();
        assert_eq!(clock.speed(), Speed::Speed1);
        for _ in 0..10 {
            clock.faster();
        }
        assert_eq!(clock.speed(), Speed::Speed5);
        for _ in 0..10 {
            clock.slower();
        }
        assert_eq!(clock.speed(), Speed::Speed1);
        assert!(!clock.is_paused());
    }

    #[test]
    fn ignores_bad_timer_reads() {
        let mut clock = Clock::new();
        clock.set_speed(Speed::Speed5);
        assert_eq!(clock.advance(f64::NAN, 32), 0);
        assert_eq!(clock.advance(-5.0, 32), 0);
    }
}
