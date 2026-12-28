//! The microphone: a continuous stream with a short reserve "before the press".
use super::clip::{Clip, Snapshot};
use super::{decibels, LONGEST_S};
use crate::timing::PRE_ROLL_MS;
use lang::{tr, trf};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Shared {
    ring: VecDeque<f32>,
    clip: Option<Clip>,
    /// The loudness of the last chunk, dB.
    db: f32,
    failed: Option<String>,
}

pub struct Mic {
    _stream: cpal::Stream,
    shared: Arc<Mutex<Shared>>,
    pub rate: u32,
    pub name: String,
    pub opened: std::time::Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputDevice {
    pub name: String,
    pub bluetooth: bool,
    pub built_in: bool,
}

fn describe(device: &cpal::Device) -> Option<InputDevice> {
    let d = device.description().ok()?;
    Some(InputDevice {
        name: d.name().to_string(),
        bluetooth: d.interface_type() == cpal::InterfaceType::Bluetooth,
        built_in: d.interface_type() == cpal::InterfaceType::BuiltIn,
    })
}

pub fn input_devices() -> Vec<InputDevice> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    devices.filter_map(|d| describe(&d)).collect()
}

/// The chosen microphone; otherwise the system's one, or the built-in instead of Bluetooth if wanted.
fn pick(preferred: Option<&str>, avoid_bluetooth: bool) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(wanted) = preferred {
        if let Ok(mut devices) = host.input_devices() {
            if let Some(d) = devices.find(|d| describe(d).is_some_and(|i| i.name == wanted)) {
                return Some(d);
            }
        }
    }
    let system = host.default_input_device();
    if avoid_bluetooth && system.as_ref().and_then(describe).is_some_and(|i| i.bluetooth) {
        if let Ok(mut devices) = host.input_devices() {
            if let Some(d) = devices.find(|d| describe(d).is_some_and(|i| i.built_in)) {
                return Some(d);
            }
        }
    }
    system
}

const PICK_TRIES: usize = 4;
const PICK_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

fn first_some<T>(tries: usize, wait: std::time::Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    for i in 0..tries {
        if i > 0 {
            std::thread::sleep(wait);
        }
        if let Some(found) = look() {
            return Some(found);
        }
    }
    None
}

fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, shared: Arc<Mutex<Shared>>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let keep = config.sample_rate as usize * PRE_ROLL_MS as usize / 1000;
    let errors = shared.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mono: Vec<f32> = data
                .chunks(channels)
                .map(|frame| frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / frame.len() as f32)
                .collect();
            let Ok(mut s) = shared.lock() else { return };
            s.db = decibels(&mono);
            s.ring.extend(mono.iter().copied());
            while s.ring.len() > keep {
                s.ring.pop_front();
            }
            if let Some(clip) = s.clip.as_mut() {
                clip.append(&mono);
            }
        },
        move |e| {
            if let Ok(mut s) = errors.lock() {
                s.failed = Some(e.to_string());
            }
        },
        None,
    )
}

impl Mic {
    pub fn open(preferred: Option<&str>, avoid_bluetooth: bool) -> Result<Mic, String> {
        let device = first_some(PICK_TRIES, PICK_WAIT, || pick(preferred, avoid_bluetooth)).ok_or(tr!("No microphone was found"))?;
        let name = describe(&device).map(|d| d.name).unwrap_or_default();
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let rate = config.sample_rate;
        let shared = Arc::new(Mutex::new(Shared { db: -120.0, ..Default::default() }));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, shared.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, shared.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, shared.clone()),
            SampleFormat::U16 => build::<u16>(&device, config, shared.clone()),
            other => return Err(trf!("Unsupported sound format: {other:?}", other = other)),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Mic { _stream: stream, shared, rate, name, opened: std::time::Instant::now() })
    }

    /// Starts recording, also taking in what was said a little earlier.
    pub fn begin(&self) {
        let mut clip = Clip::new(self.rate as usize * LONGEST_S);
        if let Ok(mut s) = self.shared.lock() {
            let (front, back) = s.ring.as_slices();
            clip.append(front);
            clip.append(back);
            s.clip = Some(clip);
        }
    }

    /// How many seconds are already recorded. The sound is not copied for this.
    pub fn recorded_s(&self) -> f32 {
        let samples = self.shared.lock().ok().and_then(|s| s.clip.as_ref().map(Clip::len)).unwrap_or(0);
        samples as f32 / self.rate.max(1) as f32
    }

    /// The recording has reached [`LONGEST_S`] and no longer grows: it is time to end it.
    pub fn limit_reached(&self) -> bool {
        self.shared.lock().is_ok_and(|s| s.clip.as_ref().is_some_and(Clip::limit_reached))
    }

    /// A copy of what has been recorded by this second; the recording goes on.
    pub fn peek(&self) -> Vec<f32> {
        let snapshot: Option<Snapshot> = self.shared.lock().ok().and_then(|s| s.clip.as_ref().map(Clip::snapshot));
        snapshot.unwrap_or_default().into_samples()
    }

    /// What has been recorded from the sample `from` on, without copying the rest.
    pub fn since(&self, from: usize) -> Vec<f32> {
        self.shared.lock().ok().and_then(|s| s.clip.as_ref().map(|c| c.since(from))).unwrap_or_default()
    }

    /// Takes the recording at the microphone's rate.
    pub fn take(&self) -> Vec<f32> {
        let clip = self.shared.lock().ok().and_then(|mut s| s.clip.take());
        clip.map(Clip::into_snapshot).unwrap_or_default().into_samples()
    }

    pub fn level_db(&self) -> f32 {
        self.shared.lock().map(|s| s.db).unwrap_or(-120.0)
    }

    pub fn failure(&self) -> Option<String> {
        self.shared.lock().ok().and_then(|s| s.failed.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::first_some;
    use std::time::Duration;

    #[test]
    fn a_microphone_that_shows_up_late_is_found() {
        let mut calls = 0;
        let found = first_some(4, Duration::ZERO, || {
            calls += 1;
            (calls == 3).then_some("mic")
        });
        assert_eq!((found, calls), (Some("mic"), 3));
    }

    #[test]
    fn a_missing_microphone_is_given_up_after_the_tries() {
        let mut calls = 0;
        let found: Option<u8> = first_some(4, Duration::ZERO, || {
            calls += 1;
            None
        });
        assert_eq!((found, calls), (None, 4));
    }
}
