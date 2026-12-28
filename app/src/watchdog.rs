//! A background process (engine, ear, pilot) that spins on a full core for minutes while it has
//! nothing to do ends itself; the window starts the ear and the pilot again (`home::watch`), and
//! the engine starts with the next request.

// it reads processor time only on Unix for now
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5);
const SPINNING: f64 = 1.0;
const STUCK_AFTER: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct Spin {
    run: Duration,
}

impl Spin {
    pub fn feed(&mut self, cpu: Duration, wall: Duration) -> bool {
        if wall.is_zero() || cpu.as_secs_f64() / wall.as_secs_f64() < SPINNING {
            self.run = Duration::ZERO;
        } else {
            self.run += wall;
        }
        self.run >= STUCK_AFTER
    }
}

#[cfg(unix)]
fn cpu_time() -> Option<Duration> {
    let mut u = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, u.as_mut_ptr()) } != 0 {
        return None;
    }
    let u = unsafe { u.assume_init() };
    let t = |v: libc::timeval| Duration::new(v.tv_sec.max(0) as u64, (v.tv_usec.max(0) as u32) * 1000);
    Some(t(u.ru_utime) + t(u.ru_stime))
}

/// Watches this process. `working` says a task is under way: then nothing is counted, as a long
/// scenario may keep a core busy for minutes on purpose.
pub fn start(name: &'static str, working: fn() -> bool) {
    #[cfg(unix)]
    std::thread::spawn(move || {
        let mut spin = Spin::default();
        let (mut at, mut was) = (Instant::now(), cpu_time().unwrap_or_default());
        loop {
            std::thread::sleep(EVERY);
            let Some(now) = cpu_time() else { continue };
            let wall = std::mem::replace(&mut at, Instant::now()).elapsed();
            let cpu = now.saturating_sub(std::mem::replace(&mut was, now));
            if working() {
                spin = Spin::default();
                continue;
            }
            if spin.feed(cpu, wall) {
                eprintln!("{name}: a full processor core for {} s with nothing to do, stuck: ending", STUCK_AFTER.as_secs());
                // not process::exit: whisper.cpp's Metal device asserts in C++ destructors
                crate::ipc::exit_now(70);
            }
        }
    });
    #[cfg(not(unix))]
    let _ = (name, working);
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(5);

    #[test]
    fn minutes_of_a_full_core_end_it() {
        let mut s = Spin::default();
        let ended = (0..36).map(|_| s.feed(S * 2, S)).collect::<Vec<_>>();
        assert!(!ended[34] && ended[35], "ends at the 36th reading, 180 s");
    }

    #[test]
    fn a_calm_reading_starts_the_count_again() {
        let mut s = Spin::default();
        for i in 0..200 {
            let cpu = if i % 30 == 29 { Duration::ZERO } else { S * 3 };
            assert!(!s.feed(cpu, S), "reading {i}");
        }
    }

    #[test]
    fn a_busy_half_core_never_ends_it() {
        let mut s = Spin::default();
        assert!((0..1000).all(|_| !s.feed(S / 2, S)));
    }
}
