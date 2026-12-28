//! Tuning the indicator: what can be adjusted, within what limits, and where it is kept.
use super::{PROCESSING_WIDTH, WIDTH};

/// What can be adjusted in the "indicator lab".
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tuning {
    pub width: f32,
    pub processing_width: f32,
    pub helix_cycles: f32,
    pub braid_speed: f32,
    pub history_speed: f32,
    pub phosphor: f32,
    pub glow: f32,
    pub shimmer_pass: f32,
    pub transition: f32,
    pub bounce: f32,
    pub response: f32,
    pub release: f32,
    pub noise_floor: f32,
    pub auto_level: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            width: WIDTH,
            processing_width: PROCESSING_WIDTH,
            helix_cycles: 1.6,
            braid_speed: 1.0,
            history_speed: 150.0,
            phosphor: 0.6,
            glow: 1.0,
            shimmer_pass: 0.55,
            transition: 0.3,
            bounce: 0.15,
            response: 6.5,
            release: 0.15,
            noise_floor: -60.0,
            auto_level: true,
        }
    }
}

/// The slowest scrolling of the history: it decides how much history has to be remembered.
pub(super) const SLOWEST_HISTORY_SPEED: f32 = 40.0;

/// The name, the limits and the access to one knob.
pub struct Knob {
    pub title: &'static str,
    pub range: (f32, f32),
    pub value: fn(&mut Tuning) -> &mut f32,
}

pub const KNOBS: [Knob; 13] = [
    Knob { title: "Width while recording", range: (80.0, 112.0), value: |t| &mut t.width },
    Knob { title: "Width while processing", range: (40.0, 112.0), value: |t| &mut t.processing_width },
    Knob { title: "Braid turns", range: (0.5, 4.0), value: |t| &mut t.helix_cycles },
    Knob { title: "Braid speed", range: (0.0, 3.0), value: |t| &mut t.braid_speed },
    Knob { title: "History speed", range: (SLOWEST_HISTORY_SPEED, 400.0), value: |t| &mut t.history_speed },
    Knob { title: "Afterglow", range: (0.05, 2.0), value: |t| &mut t.phosphor },
    Knob { title: "Light", range: (0.0, 2.0), value: |t| &mut t.glow },
    Knob { title: "Shimmer pass, s", range: (0.2, 2.0), value: |t| &mut t.shimmer_pass },
    Knob { title: "Transition, s", range: (0.1, 1.0), value: |t| &mut t.transition },
    Knob { title: "Bounce", range: (0.0, 0.6), value: |t| &mut t.bounce },
    Knob { title: "Response", range: (1.0, 20.0), value: |t| &mut t.response },
    Knob { title: "Release, s", range: (0.03, 1.0), value: |t| &mut t.release },
    Knob { title: "Noise floor, dB", range: (-80.0, -35.0), value: |t| &mut t.noise_floor },
];

impl Tuning {
    /// The same values within the limits of [`KNOBS`]. The sliders' limits protect neither the file on disk nor
    /// direct writes to the fields, and beyond them the animation's springs diverge to infinity.
    pub fn sanitized(mut self) -> Tuning {
        let mut usual = Tuning::default();
        for knob in &KNOBS {
            let fallback = *(knob.value)(&mut usual);
            let value = (knob.value)(&mut self);
            *value = if value.is_finite() { value.clamp(knob.range.0, knob.range.1) } else { fallback };
        }
        self
    }
}

pub fn tuning_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("dot-scope.json")
}

/// The saved tuning of the indicator, if there is one.
pub fn load_tuning() -> Tuning {
    std::fs::read(tuning_path()).ok().and_then(|b| serde_json::from_slice::<Tuning>(&b).ok()).unwrap_or_default().sanitized()
}

pub fn save_tuning(tuning: &Tuning) -> std::io::Result<()> {
    std::fs::create_dir_all(crate::settings::data_dir())?;
    crate::files::write_atomically(&tuning_path(), &serde_json::to_vec_pretty(tuning)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_values_are_kept_within_the_sliders() {
        let wild = Tuning { bounce: 2.0, transition: 0.0, history_speed: f32::INFINITY, glow: f32::NAN, ..Default::default() };
        let tame = wild.sanitized();
        assert_eq!((tame.bounce, tame.transition), (0.6, 0.1));
        assert_eq!((tame.history_speed, tame.glow), (150.0, 1.0));
        assert_eq!(Tuning::default().sanitized(), Tuning::default());
    }
}
