//! "Mute other sounds": turns the system sound off during dictation and brings it back as it was.
mod watch;

use lang::{tr, trf};
use std::process::Command;
use watch::MuteWatch;

fn script(source: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/osascript").arg("-e").arg(source).output().map_err(|e| trf!("cannot start osascript: {e}", e = e))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!("osascript: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn muted() -> Result<bool, String> {
    let answer = script("output muted of (get volume settings)")?;
    // Some output devices have no mute switch: then "missing value" comes.
    answer.parse().map_err(|_| trf!("cannot find out whether the sound is off: the system answered “{answer}”", answer = answer))
}

/// While it lives, the sound is turned off by us. If the user turned the sound on, we no longer touch it, even if
/// they turned it off again later.
pub struct Silenced {
    /// Watches whether the sound was turned on. `None`: the device does not report it.
    watch: Option<MuteWatch>,
    how: How,
    done: bool,
}

/// What the sound is turned off with.
#[derive(Clone, Copy)]
enum How {
    /// The switch of the output device itself.
    Device(u32),
    /// The system's switch: it works on the device that is the output now. The number says whose sound it
    /// handled; `None`: this is unknown (the output was being switched at that very minute).
    System(Option<u32>),
}

/// Turns the sound off. `Ok(None)`: it was already off, and there is nothing to bring back.
pub fn silence() -> Result<Option<Silenced>, String> {
    if muted()? {
        return Ok(None);
    }
    // One and the same device is muted and listened to. The watch is set before the muting: if the person turns the
    // sound on right after it, that must be noticed too.
    let device = watch::default_output();
    let watch = device.and_then(MuteWatch::start);
    if let Some(device) = device {
        if watch.is_some() && watch::set_mute(device, true) {
            return Ok(Some(Silenced { watch, how: How::Device(device), done: false }));
        }
    }
    // The device does not let itself be muted directly: then the system's sound switch.
    script("set volume output muted true")?;
    let device = device.filter(|device| watch::default_output() == Some(*device));
    Ok(Some(Silenced { watch: watch.filter(|_| device.is_some()), how: How::System(device), done: false }))
}

/// Whether to turn the sound back on: only while it is still off because of us.
fn should_unmute(muted_now: bool, unmuted_meanwhile: bool) -> bool {
    muted_now && !unmuted_meanwhile
}

fn unmute_device(device: u32, muted_now: bool, unmuted_meanwhile: bool) -> Result<(), String> {
    if should_unmute(muted_now, unmuted_meanwhile) && !watch::set_mute(device, false) {
        return Err(tr!("cannot bring back the sound on the output device").into());
    }
    Ok(())
}

impl Silenced {
    /// Lets go without bringing back: someone else now controls this sound.
    pub fn forget(mut self) {
        self.done = true;
    }

    /// Brings the sound back. After an error the debt stays: it can be called again.
    pub fn restore(&mut self) -> Result<(), String> {
        if self.done {
            return Ok(());
        }
        let unmuted = self.watch.as_ref().is_some_and(MuteWatch::unmuted);
        // The sound is brought back to the device that was muted, even if the output has been switched: another
        // device that is muted is not touched.
        match self.how {
            // A device that is gone has nothing to be brought back to.
            How::Device(device) => unmute_device(device, watch::is_muted(device) == Some(true), unmuted)?,
            How::System(Some(device)) if watch::default_output() != Some(device) => match watch::is_muted(device) {
                Some(muted_now) => unmute_device(device, muted_now, unmuted)?,
                None if unmuted => {}
                None => return Err(tr!("the sound is off on a device that is not the output now").into()),
            },
            // It is unknown whose sound is off: it must not be turned on at random on the present output, the person
            // could have turned it off themselves.
            How::System(None) => return Err(tr!("the output was switched while the sound was being turned off, and it is unknown on which device it is off").into()),
            How::System(Some(_)) => {
                if !unmuted && should_unmute(muted()?, unmuted) {
                    script("set volume output muted false")?;
                }
            }
        }
        self.watch = None;
        self.done = true;
        Ok(())
    }
}

impl Drop for Silenced {
    /// The last attempt, if [`Silenced::restore`] was not called or failed.
    fn drop(&mut self) {
        if let Err(why) = self.restore() {
            eprintln!("the system sound stayed off: {why}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_mute_is_undone() {
        assert!(should_unmute(true, false));
        assert!(!should_unmute(false, false));
        // The person turned it on and off again themselves.
        assert!(!should_unmute(true, true));
    }
}
