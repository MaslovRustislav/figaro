//! Conversion to the recognition rate: a windowed sinc with a filter. Taken from the dictation of a neighboring project of the author.
use super::ENGINE_RATE;
use std::f32::consts::PI;

pub fn to_engine_rate(samples: &[f32], rate: u32) -> Vec<f32> {
    const SIDE_LOBES: f32 = 8.0;
    if rate == ENGINE_RATE || rate == 0 || samples.is_empty() {
        return samples.to_vec();
    }
    let step = rate as f64 / ENGINE_RATE as f64;
    let cut = (1.0 / step).min(1.0) as f32;
    let reach = SIDE_LOBES / cut;
    let count = (samples.len() as f64 / step).floor() as usize;
    (0..count)
        .map(|i| {
            let centre = i as f64 * step;
            let from = (centre - reach as f64).ceil().max(0.0) as usize;
            let to = ((centre + reach as f64).floor() as usize).min(samples.len() - 1);
            let mut sum = 0.0f32;
            for (j, s) in samples.iter().enumerate().take(to + 1).skip(from) {
                let x = (j as f64 - centre) as f32;
                let window = 0.5 + 0.5 * (PI * x / reach).cos();
                let a = PI * x * cut;
                let sinc = if a.abs() < f32::EPSILON { 1.0 } else { a.sin() / a };
                sum += s * sinc * cut * window;
            }
            sum
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_duration() {
        assert_eq!(to_engine_rate(&vec![0.1; 48_000], 48_000).len(), 16_000);
    }
}
