//! What the window beside System Settings needs from the system: where the
//! System Settings window is, how wide the screens are, and the microphone's state.

#[cfg(target_os = "macos")]
pub fn screen_width() -> f32 {
    let ids = core_graphics::display::CGDisplay::active_displays().unwrap_or_default();
    let w = ids
        .iter()
        .map(|id| {
            let b = core_graphics::display::CGDisplay::new(*id).bounds();
            (b.origin.x + b.size.width) as f32
        })
        .fold(0.0f32, f32::max);
    if w > 0.0 {
        w
    } else {
        1440.0
    }
}

// ---------------------------------------------------------------------------
// macOS lookups.

#[cfg(target_os = "macos")]
mod mac {
    use eframe::egui;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::msg_send;
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;

    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {}

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut AnyObject;
    }

    pub fn microphone_status() -> &'static str {
        let Some(cls) = AnyClass::get(c"AVCaptureDevice") else { return "unknown" };
        let media = NSString::from_str("soun");
        let st: isize = unsafe { msg_send![cls, authorizationStatusForMediaType: &*media] };
        match st {
            0 => "undetermined",
            1 => "restricted",
            2 => "denied",
            3 => "granted",
            _ => "unknown",
        }
    }

    fn number(dict: &AnyObject, key: &str) -> Option<f64> {
        let k = NSString::from_str(key);
        let v: Option<Retained<AnyObject>> = unsafe { msg_send![dict, objectForKey: &*k] };
        v.map(|v| unsafe { msg_send![&*v, doubleValue] })
    }

    /// Frame of the System Settings window in global points (top-left origin).
    /// Window bounds are readable without Screen Recording; titles are not needed.
    pub fn settings_window_frame() -> Option<egui::Rect> {
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str("com.apple.systempreferences"));
        let pid = apps.firstObject()?.processIdentifier() as f64;
        let raw = unsafe { CGWindowListCopyWindowInfo(1 | 16, 0) };
        let list: Retained<AnyObject> = unsafe { Retained::from_raw(raw) }?;
        let count: usize = unsafe { msg_send![&*list, count] };
        let mut best: Option<egui::Rect> = None;
        for i in 0..count {
            let d: Retained<AnyObject> = unsafe { msg_send![&*list, objectAtIndex: i] };
            if number(&d, "kCGWindowOwnerPID") != Some(pid) || number(&d, "kCGWindowLayer").unwrap_or(1.0) != 0.0 {
                continue;
            }
            let k = NSString::from_str("kCGWindowBounds");
            let b: Option<Retained<AnyObject>> = unsafe { msg_send![&*d, objectForKey: &*k] };
            let Some(b) = b else { continue };
            let (x, y, w, h) = (number(&b, "X")?, number(&b, "Y")?, number(&b, "Width")?, number(&b, "Height")?);
            if w < 200.0 || h < 200.0 {
                continue;
            }
            let r = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32));
            if best.map(|bb| bb.area() < r.area()).unwrap_or(true) {
                best = Some(r);
            }
        }
        best
    }
}

#[cfg(target_os = "macos")]
pub use mac::{microphone_status, settings_window_frame};

#[cfg(not(target_os = "macos"))]
pub fn microphone_status() -> &'static str {
    "unknown"
}
