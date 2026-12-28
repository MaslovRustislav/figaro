//! Who else may want the key. macOS tells which programs listen to the keyboard, never
//! what for.
use objc2_app_kit::NSRunningApplication;

/// `CGEventTapInformation`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Tap {
    id: u32,
    point: u32,
    options: u32,
    events: u64,
    owner: i32,
    tapped: i32,
    enabled: bool,
    latency: [f32; 3],
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGGetEventTapList(max: u32, list: *mut Tap, count: *mut u32) -> i32;
}

/// A key like ⌥ going down or up.
const FLAGS_CHANGED: u64 = 1 << 12;

/// Programs that hear the modifier keys in every app: other dictation, mostly.
pub fn listening() -> Vec<String> {
    let mut taps = [Tap::default(); 64];
    let mut n = 0;
    // SAFETY: the list has room for as many as it says.
    if unsafe { CGGetEventTapList(64, taps.as_mut_ptr(), &mut n) } != 0 {
        return Vec::new();
    }
    let mut names: Vec<String> = taps[..(n as usize).min(64)]
        .iter()
        .filter(|t| t.enabled && t.tapped == 0 && t.events & FLAGS_CHANGED != 0)
        .filter_map(|t| NSRunningApplication::runningApplicationWithProcessIdentifier(t.owner))
        // not macOS's own helpers, and not our ear
        .filter(|a| a.bundleIdentifier().is_some_and(|b| !b.to_string().starts_with("com.apple.") && b.to_string() != crate::identity::BUNDLE))
        .filter_map(|a| a.localizedName().map(|n| n.to_string()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Whether macOS does something of its own on fn; unset, it does on a new Mac.
pub fn fn_taken() -> bool {
    let out = std::process::Command::new("/usr/bin/defaults").args(["read", "com.apple.HIToolbox", "AppleFnUsageType"]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim() != "0").unwrap_or(false)
}

#[cfg(test)]
mod tests {
    /// What this Mac says about its keyboard: `cargo test -- --ignored --nocapture rivals`.
    #[test]
    #[ignore]
    fn rivals_on_this_mac() {
        println!("listening: {:?}, fn taken: {}", super::listening(), super::fn_taken());
        assert!({ use crate::holdkey::HoldKey; [HoldKey::LEFT_ALT, HoldKey::RIGHT_ALT, HoldKey::FN] }.iter().all(|k| !k.down()), "a key is held");
    }
}
