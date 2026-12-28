//! Cursor timing.

use serde::{Deserialize, Serialize};

/// `balanced` preset, desktop points per second.
pub const BALANCED_SPEED: f64 = 5200.0;
/// `deliberate` preset.
pub const DELIBERATE_SPEED: f64 = 2600.0;
/// Moves faster than this happen immediately.
pub const INSTANT_ABOVE: f64 = 5200.0;
/// Logarithmic timing is calibrated so a 600-point move takes 600/speed seconds.
pub const CALIBRATION_POINTS: f64 = 600.0;
/// Distance scale inside log1p.
pub const LOG_SCALE_POINTS: f64 = 100.0;
/// Easing stiffness and its normaliser.
pub const EASE_STIFFNESS: f64 = 7.0;
pub const EASE_NORMALISER: f64 = 0.992_704_944_275_563_9;
/// Animation step, estimated.
pub const FRAME_HZ: f64 = 120.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedPreset {
    Fast,
    Balanced,
    Deliberate,
}

impl SpeedPreset {
    pub fn speed(self) -> Option<f64> {
        match self {
            SpeedPreset::Fast => None,
            SpeedPreset::Balanced => Some(BALANCED_SPEED),
            SpeedPreset::Deliberate => Some(DELIBERATE_SPEED),
        }
    }
}

/// Seconds an ordinary (preset) move of `distance` points takes.
pub fn ordinary_duration(distance: f64, speed: f64) -> f64 {
    if distance <= 0.0 || speed <= 0.0 {
        return 0.0;
    }
    (distance / LOG_SCALE_POINTS).ln_1p() * CALIBRATION_POINTS / (1.0 + CALIBRATION_POINTS / LOG_SCALE_POINTS).ln() / speed
}

/// Seconds a move with an explicit SPEED takes.
pub fn explicit_duration(distance: f64, speed: f64) -> f64 {
    if speed > INSTANT_ABOVE {
        0.0
    } else {
        distance / speed.max(1.0)
    }
}

/// Duration for a move, given the preset and an optional explicit speed.
pub fn move_duration(distance: f64, preset: SpeedPreset, explicit: Option<f64>) -> f64 {
    match explicit {
        Some(s) => explicit_duration(distance, s),
        None => match preset.speed() {
            None => 0.0,
            Some(s) => ordinary_duration(distance, s),
        },
    }
}

/// Critically damped spring, normalised to reach 1 at t = 1.
pub fn ease(t: f64) -> f64 {
    let t = if t < 0.0 { 0.0 } else { t.min(1.0) * EASE_STIFFNESS };
    (1.0 - (1.0 + t) * (-t).exp()) / EASE_NORMALISER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibrated_at_600_points() {
        let d = ordinary_duration(600.0, BALANCED_SPEED);
        assert!((d - 600.0 / BALANCED_SPEED).abs() < 1e-9);
    }

    #[test]
    fn easing_ends() {
        assert!(ease(0.0).abs() < 1e-12);
        assert!((ease(1.0) - 1.0).abs() < 1e-12);
        assert!(ease(0.5) > 0.5);
    }

    #[test]
    fn explicit_speed() {
        assert_eq!(explicit_duration(1000.0, 6000.0), 0.0);
        assert!((explicit_duration(1000.0, 500.0) - 2.0).abs() < 1e-9);
    }
}
