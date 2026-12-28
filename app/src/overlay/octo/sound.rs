//! What is heard of the octopus. The sounds are made here, there are no recordings.

use super::sim::Sound;
use std::f32::consts::{PI, TAU};

const RATE: f32 = 44_100.0;
const ALL: [Sound; 13] = [Sound::Jet, Sound::Land, Sound::Click, Sound::Stomp, Sound::Tick, Sound::Tap, Sound::Bloop, Sound::Done, Sound::Dizzy, Sound::Oh, Sound::Yes, Sound::Toot, Sound::Purr];

#[cfg(target_os = "macos")]
use objc2_app_kit::NSSound;

/// They are played on a thread of their own: to start a sound takes the system 10 to 100 ms, and
/// longer when the microphone was in use a moment ago. The octopus must not stand still for that.
#[cfg(target_os = "macos")]
pub struct Sounds(std::sync::mpsc::Sender<(Sound, std::time::Instant)>);

#[cfg(target_os = "macos")]
impl Sounds {
    pub fn new() -> Sounds {
        use objc2::AnyThread;
        /// A sound that comes later than this belongs to nothing on the screen any more.
        const LATE: std::time::Duration = std::time::Duration::from_millis(150);
        let (tx, rx) = std::sync::mpsc::channel::<(Sound, std::time::Instant)>();
        std::thread::spawn(move || {
            let one = |s| NSSound::initWithData(NSSound::alloc(), &objc2_foundation::NSData::with_bytes(&wave(&make(s))));
            // each is there twice: the next may begin while the one before is still heard
            let all: Vec<_> = ALL.iter().map(|s| [one(*s), one(*s)]).collect();
            let mut next = 0;
            for (s, asked) in rx {
                if asked.elapsed() > LATE {
                    continue;
                }
                next ^= 1;
                let at = ALL.iter().position(|a| *a == s).unwrap_or(0);
                objc2::rc::autoreleasepool(|_| {
                    if let Some(n) = &all[at][next] {
                        n.stop();
                        n.play();
                    }
                });
            }
        });
        Sounds(tx)
    }

    pub fn play(&mut self, s: Sound) {
        let _ = self.0.send((s, std::time::Instant::now()));
    }
}

/// Windows plays one at a time: the next cuts the one before.
#[cfg(target_os = "windows")]
pub struct Sounds(Vec<Vec<u8>>);

#[cfg(target_os = "windows")]
impl Sounds {
    pub fn new() -> Sounds {
        Sounds(ALL.iter().map(|s| wave(&make(*s))).collect())
    }

    pub fn play(&mut self, s: Sound) {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let at = ALL.iter().position(|a| *a == s).unwrap_or(0);
        // SAFETY: a whole WAV file in memory that is not changed and lives until `drop`, which
        // stops the playing first
        unsafe { PlaySoundW(self.0[at].as_ptr().cast(), std::ptr::null_mut(), SND_ASYNC | SND_MEMORY | SND_NODEFAULT) };
    }
}

#[cfg(target_os = "windows")]
impl Drop for Sounds {
    fn drop(&mut self) {
        // SAFETY: no sound: whatever plays is stopped
        unsafe { windows_sys::Win32::Media::Audio::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
    }
}

struct Mix(Vec<f32>);

impl Mix {
    fn part(&mut self, at: f32, long: f32, mut f: impl FnMut(f32) -> f32) {
        let from = (at * RATE) as usize;
        let n = (long * RATE) as usize;
        self.0.resize(self.0.len().max(from + n), 0.0);
        for (k, v) in self.0[from..from + n].iter_mut().enumerate() {
            *v += f(k as f32 / RATE);
        }
    }

    /// A tone that goes from one height to another and dies away.
    fn tone(&mut self, at: f32, long: f32, from: f32, to: f32, loud: f32) {
        let mut phase = 0.0;
        self.part(at, long, |t| {
            phase += from * (to / from).powf((t / long.min(0.12)).min(1.0)) / RATE;
            (phase * TAU).sin() * loud * fade(t, 0.002, long)
        });
    }

    /// Noise around a height that changes.
    fn hiss(&mut self, at: f32, long: f32, from: f32, to: f32, loud: f32, rise: f32) {
        let (mut seed, mut low, mut band) = (0x2545_F491u32, 0.0f32, 0.0f32);
        self.part(at, long, |t| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let x = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let k = 2.0 * (PI * (from * (to / from).powf(t / long)) / RATE).sin();
            low += k * band;
            band += k * (x - low - 1.3 * band);
            band * loud * fade(t, rise, long)
        });
    }
}

fn fade(t: f32, rise: f32, long: f32) -> f32 {
    (t / rise).min(1.0) * (-5.0 * ((t - rise) / (long - rise)).max(0.0)).exp() * ((long - t) / 0.004).clamp(0.0, 1.0)
}

fn make(s: Sound) -> Vec<f32> {
    let mut m = Mix(Vec::new());
    match s {
        Sound::Jet => m.hiss(0.0, 0.34, 1300.0, 4200.0, 0.16, 0.12),
        Sound::Land => {
            m.tone(0.0, 0.11, 170.0, 80.0, 0.3);
            m.hiss(0.0, 0.04, 1200.0, 600.0, 0.1, 0.002);
        }
        Sound::Click => {
            m.hiss(0.0, 0.02, 3600.0, 2800.0, 0.55, 0.001);
            m.tone(0.0, 0.05, 250.0, 193.0, 0.42);
            m.hiss(0.09, 0.015, 4200.0, 3400.0, 0.22, 0.001);
        }
        Sound::Stomp => {
            m.tone(0.0, 0.17, 128.0, 66.0, 0.7);
            m.hiss(0.0, 0.05, 900.0, 400.0, 0.3, 0.002);
        }
        Sound::Tick => m.hiss(0.0, 0.02, 2600.0, 1900.0, 0.2, 0.001),
        Sound::Tap => {
            m.hiss(0.0, 0.016, 3000.0, 2300.0, 0.2, 0.001);
            m.tone(0.0, 0.03, 330.0, 260.0, 0.1);
        }
        Sound::Bloop => m.tone(0.0, 0.1, 330.0, 620.0, 0.14),
        Sound::Done => {
            m.tone(0.0, 0.22, 1047.0, 1047.0, 0.2);
            m.tone(0.09, 0.34, 1568.0, 1568.0, 0.2);
        }
        Sound::Oh => m.tone(0.0, 0.16, 420.0, 880.0, 0.2),
        Sound::Yes => {
            m.tone(0.0, 0.1, 560.0, 620.0, 0.16);
            m.tone(0.12, 0.13, 740.0, 830.0, 0.16);
        }
        // two reeds, each with the voices over it
        Sound::Toot => {
            for (k, f) in [233.0, 349.0, 466.0, 698.0, 1048.0].into_iter().enumerate() {
                m.part(0.0, 0.34, |t| (t * f * TAU).sin() * [0.13, 0.12, 0.07, 0.05, 0.03][k] * (t / 0.04).min(1.0) * ((0.34 - t) / 0.08).clamp(0.0, 1.0));
            }
        }
        Sound::Purr => {
            for (k, f) in [523.0, 659.0, 784.0].into_iter().enumerate() {
                m.tone(k as f32 * 0.09, 0.3, f * 0.97, f, 0.17);
            }
        }
        Sound::Dizzy => {
            m.tone(0.0, 0.3, 420.0, 150.0, 0.26);
            m.hiss(0.02, 0.07, 700.0, 350.0, 0.25, 0.002);
        }
    }
    m.0
}

/// A WAV file: one channel, 16 bits.
fn wave(all: &[f32]) -> Vec<u8> {
    let size = all.len() as u32 * 2;
    let mut v = Vec::with_capacity(44 + size as usize);
    v.extend(b"RIFF");
    v.extend((36 + size).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend([1, 0, 1, 0]);
    v.extend((RATE as u32).to_le_bytes());
    v.extend((RATE as u32 * 2).to_le_bytes());
    v.extend([2, 0, 16, 0]);
    v.extend(b"data");
    v.extend(size.to_le_bytes());
    for s in all {
        v.extend(((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_heard_and_not_cut_off() {
        for s in ALL {
            let m = make(s);
            let top = m.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!((0.03..0.98).contains(&top), "{:?}: {}", s, top);
            assert!(m.len() < (RATE * 0.5) as usize && m.last().unwrap().abs() < 0.01, "{:?}", s);
            assert_eq!(wave(&m).len(), 44 + m.len() * 2);
        }
    }
}
