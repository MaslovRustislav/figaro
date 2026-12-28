//! The app and the field in front of us: what Accessibility says about them.
use crate::mac::ffi::*;
use crate::mac::pool;
use crate::timing::*;
use lang::tr;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{c_void, CStr};
use std::time::{Duration, Instant};

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    /// macOS "Secure Input": it is turned on while the caret is in a password field (by browsers too).
    fn IsSecureEventInputEnabled() -> u8;
}

const AX_TIMEOUT_S: f32 = 0.25;
const AX_VALUE_RANGE: u32 = 4;
const AX_VALUE_CG_POINT: u32 = 1;
const AX_VALUE_CG_SIZE: u32 = 2;
const AX_VALUE_CG_RECT: u32 = 3;
/// The element has no such attribute: it answered, and the answer is "no".
const AX_ERROR_ATTRIBUTE_UNSUPPORTED: i32 = -25205;
const AX_ERROR_NO_VALUE: i32 = -25212;

/// Whether this field is a password.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Secrecy {
    /// The field answered, and it is not a password.
    Plain,
    Secure,
    /// Could not ask: no permission, the app did not answer in time or does not name the field.
    #[default]
    Unknown,
}

/// The app the caret is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub pid: i32,
    pub name: String,
    pub secrecy: Secrecy,
}

impl Target {
    /// The caret is in a password field.
    pub fn is_secure(&self) -> bool {
        self.secrecy == Secrecy::Secure
    }

    /// The field is checked, and it is not a password. Only then may we type into it ourselves.
    pub fn is_plain(&self) -> bool {
        self.secrecy == Secrecy::Plain
    }
}

/// What a field's answer about its subrole means: text, not text, or an Accessibility error code.
fn secrecy_of(subrole: Result<Option<&str>, i32>) -> Secrecy {
    match subrole {
        Ok(Some("AXSecureTextField")) => Secrecy::Secure,
        // Ordinary fields often have no subrole at all.
        Ok(Some(_)) | Err(AX_ERROR_ATTRIBUTE_UNSUPPORTED | AX_ERROR_NO_VALUE) => Secrecy::Plain,
        Ok(None) | Err(_) => Secrecy::Unknown,
    }
}

/// What to do with a field the app said nothing about (many Electron programs and terminals do just that): the second sign
/// of a password is Secure Input. If it is on, the field counts as unchecked and nothing is inserted into
/// it; if it is off, this is an ordinary field. Without the Accessibility permission there is no way to ask, and the field
/// stays unchecked.
fn judged(answer: Secrecy, trusted: bool, secure_input: bool) -> Secrecy {
    match answer {
        Secrecy::Unknown if trusted && !secure_input => Secrecy::Plain,
        other => other,
    }
}

unsafe fn text_of(value: *const AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let is_string: Bool = msg_send![value, isKindOfClass: class!(NSString)];
    if !is_string.as_bool() {
        return None;
    }
    let utf8: *const std::ffi::c_char = msg_send![value, UTF8String];
    (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
}

fn cf(name: &NSString) -> CFTypeRef {
    name as *const NSString as CFTypeRef
}

/// An Accessibility object that is released by itself.
struct Owned(CFTypeRef);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the object was obtained from a Create/Copy function, we own it.
            unsafe { CFRelease(self.0) }
        }
    }
}

/// An element's attribute or an Accessibility error code.
unsafe fn attribute(element: CFTypeRef, name: &str) -> Result<Owned, i32> {
    let name = NSString::from_str(name);
    let mut value: CFTypeRef = std::ptr::null();
    match AXUIElementCopyAttributeValue(element, cf(&name), &mut value) {
        0 if value.is_null() => Err(AX_ERROR_NO_VALUE),
        0 => Ok(Owned(value)),
        error => Err(error),
    }
}

unsafe fn focused_element() -> Option<Owned> {
    let system = Owned(AXUIElementCreateSystemWide());
    AXUIElementSetMessagingTimeout(system.0, AX_TIMEOUT_S);
    // Some programs (Warp, Herdr) do not answer the system-wide question; asked by their own pid, they do.
    attribute(system.0, "AXFocusedUIElement").ok().or_else(|| attribute(front_app()?.0, "AXFocusedUIElement").ok())
}

/// The program in front as an element of Accessibility.
unsafe fn front_app() -> Option<Owned> {
    let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
    let app: *mut AnyObject = msg_send![workspace, frontmostApplication];
    if app.is_null() {
        return None;
    }
    let pid: i32 = msg_send![app, processIdentifier];
    let element = Owned(AXUIElementCreateApplication(pid));
    AXUIElementSetMessagingTimeout(element.0, AX_TIMEOUT_S);
    Some(element)
}

unsafe fn focused_secrecy() -> Secrecy {
    // Without a focused element there is nothing to check, and the field must not be taken for an ordinary one.
    let Some(element) = focused_element() else { return Secrecy::Unknown };
    match attribute(element.0, "AXSubrole") {
        Ok(value) => secrecy_of(Ok(text_of(value.0 as *const AnyObject).as_deref())),
        Err(error) => secrecy_of(Err(error)),
    }
}

pub fn front() -> Option<Target> {
    pool(|| {
        // SAFETY: ordinary AppKit and Accessibility calls; the objects live within the pool.
        unsafe {
            let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            let app: *mut AnyObject = msg_send![workspace, frontmostApplication];
            if app.is_null() {
                return None;
            }
            let pid: i32 = msg_send![app, processIdentifier];
            let name: *mut AnyObject = msg_send![app, localizedName];
            let secrecy = judged(focused_secrecy(), crate::mac::permissions::accessibility(), IsSecureEventInputEnabled() != 0);
            Some(Target { pid, name: text_of(name).unwrap_or_else(|| tr!("Another app").into()), secrecy })
        }
    })
}

/// Goes back to the app where the dictation started and waits until it is active again.
pub fn bring_back(pid: i32) -> bool {
    pool(|| {
        // SAFETY: ordinary AppKit calls; the object lives within the pool.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid];
            if app.is_null() {
                return;
            }
            // 2: activate even if another app is active.
            let _: Bool = msg_send![app, activateWithOptions: 2usize];
        }
    });
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(ACTIVATION_LIMIT_MS) {
        if front().is_some_and(|t| t.pid == pid) {
            std::thread::sleep(Duration::from_millis(ACTIVATION_SETTLE_MS));
            return true;
        }
        std::thread::sleep(Duration::from_millis(ACTIVATION_POLL_MS));
    }
    false
}

/// The character right before the caret, if the app reports it. `Some(None)`: the caret is at the start of the field.
pub fn preceding_char() -> Option<Option<char>> {
    pool(|| {
        // SAFETY: Accessibility values are checked for being empty and released.
        unsafe {
            let element = focused_element()?;
            let selection = attribute(element.0, "AXSelectedTextRange").ok()?;
            let mut range = CFRange::default();
            if AXValueGetValue(selection.0, AX_VALUE_RANGE, &mut range as *mut CFRange as *mut c_void) == 0 {
                return None;
            }
            if range.location <= 0 {
                return Some(None);
            }
            // Two UTF-16 units before the caret: a character may take both.
            let take = range.location.min(2);
            let before = CFRange { location: range.location - take, length: take };
            let parameter = Owned(AXValueCreate(AX_VALUE_RANGE, &before as *const CFRange as *const c_void));
            let name = NSString::from_str("AXStringForRange");
            let mut value: CFTypeRef = std::ptr::null();
            if AXUIElementCopyParameterizedAttributeValue(element.0, cf(&name), parameter.0, &mut value) != 0 || value.is_null() {
                return None;
            }
            let value = Owned(value);
            text_of(value.0 as *const AnyObject).map(|s| s.chars().next_back())
        }
    })
}

/// A rectangle from an Accessibility value.
unsafe fn rect_of(value: CFTypeRef) -> Option<crate::flight::Rect> {
    let mut raw = [0.0f64; 4];
    (AXValueGetValue(value, AX_VALUE_CG_RECT, raw.as_mut_ptr() as *mut c_void) != 0)
        .then(|| crate::flight::Rect { x: raw[0], y: raw[1], w: raw[2], h: raw[3] })
}

unsafe fn bounds(element: CFTypeRef, range: CFRange) -> Option<crate::flight::Rect> {
    let parameter = Owned(AXValueCreate(AX_VALUE_RANGE, &range as *const CFRange as *const c_void));
    let name = NSString::from_str("AXBoundsForRange");
    let mut value: CFTypeRef = std::ptr::null();
    if AXUIElementCopyParameterizedAttributeValue(element, cf(&name), parameter.0, &mut value) != 0 || value.is_null() {
        return None;
    }
    rect_of(Owned(value).0)
}

/// Two coordinates from an element's attribute: the position or the size.
unsafe fn pair_of(element: CFTypeRef, name: &str, kind: u32) -> Option<[f64; 2]> {
    let value = attribute(element, name).ok()?;
    let mut raw = [0.0f64; 2];
    (AXValueGetValue(value.0, kind, raw.as_mut_ptr() as *mut c_void) != 0).then_some(raw)
}

/// Where the caret and the field itself are (Accessibility coordinates). `None`: the program does not say.
pub fn caret() -> Option<(crate::flight::Rect, Option<crate::flight::Rect>)> {
    pool(|| {
        // SAFETY: Accessibility values are checked for being empty and released.
        unsafe {
            let element = focused_element()?;
            let selection = attribute(element.0, "AXSelectedTextRange").ok()?;
            let mut range = CFRange::default();
            if AXValueGetValue(selection.0, AX_VALUE_RANGE, &mut range as *mut CFRange as *mut c_void) == 0 {
                return None;
            }
            let at_caret = bounds(element.0, CFRange { location: range.location, length: 0 }).filter(|r| r.plausible_caret());
            // Many programs do not answer about an empty range: then the right edge of the character before the caret is taken.
            let found = at_caret.or_else(|| {
                (range.location > 0)
                    .then(|| bounds(element.0, CFRange { location: range.location - 1, length: 1 }))?
                    .filter(|r| r.plausible_caret())
                    .map(|r| crate::flight::Rect { x: r.x + r.w, w: 0.0, ..r })
            })?;
            let position = pair_of(element.0, "AXPosition", AX_VALUE_CG_POINT);
            let size = pair_of(element.0, "AXSize", AX_VALUE_CG_SIZE);
            let field = position.zip(size).map(|(p, s)| crate::flight::Rect { x: p[0], y: p[1], w: s[0], h: s[1] });
            Some((found, field))
        }
    })
}

/// Where the words land: the caret, or if the program keeps silent about it (terminals, many
/// Electron programs), its input field or window.
pub fn landing() -> Option<(crate::flight::Rect, Option<crate::flight::Rect>)> {
    if let Some((caret, field)) = caret() {
        // Telegram and others answer with a caret beside the field (above it): it is put into the field itself.
        return Some((into_field(caret, field), field));
    }
    guessed()
}

fn into_field(caret: crate::flight::Rect, field: Option<crate::flight::Rect>) -> crate::flight::Rect {
    let Some(f) = field.filter(|f| f.w > 8.0 && f.h > 8.0 && f.h < 200.0) else { return caret };
    let mut c = caret;
    let middle = c.y + c.h / 2.0;
    if middle < f.y || middle > f.y + f.h {
        c.h = c.h.min(f.h);
        c.y = f.y + (f.h - c.h) / 2.0;
    }
    c.x = c.x.clamp(f.x, f.x + f.w);
    c
}

fn guessed() -> Option<(crate::flight::Rect, Option<crate::flight::Rect>)> {
    pool(|| {
        // SAFETY: Accessibility values are checked for being empty and released.
        unsafe {
            let frame = |element: CFTypeRef| {
                let p = pair_of(element, "AXPosition", AX_VALUE_CG_POINT)?;
                let s = pair_of(element, "AXSize", AX_VALUE_CG_SIZE)?;
                let r = crate::flight::Rect { x: p[0], y: p[1], w: s[0], h: s[1] };
                let finite = [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite());
                (finite && r.w > 8.0 && r.h > 8.0).then_some(r)
            };
            let field = focused_element().and_then(|e| frame(e.0));
            let area = field.or_else(|| frame(attribute(front_app()?.0, "AXFocusedWindow").ok()?.0))?;
            Some((landing_in(area, pointer()), Some(area)))
        }
    })
}

/// Where the mouse pointer is, in Accessibility coordinates.
unsafe fn pointer() -> Option<[f64; 2]> {
    let event = CGEventCreate(std::ptr::null());
    if event.is_null() {
        return None;
    }
    let at = CGEventGetLocation(event);
    CFRelease(event as CFTypeRef);
    Some([at.x, at.y])
}

/// The line the words land on when we do not know the caret. For a low field it is the middle.
/// For a high one (a terminal, a whole window), where the mouse pointer is, if it is inside: people usually
/// click there before speaking; otherwise at the lower left, where the input line usually is.
fn landing_in(area: crate::flight::Rect, pointer: Option<[f64; 2]>) -> crate::flight::Rect {
    const LINE: f64 = 18.0;
    const PAD: f64 = 14.0;
    let line = LINE.min(area.h);
    if area.h <= LINE * 3.5 {
        return crate::flight::Rect { x: area.x + PAD, y: area.y + (area.h - line) / 2.0, w: 0.0, h: line };
    }
    let inside = |p: &[f64; 2]| p[0] >= area.x && p[0] <= area.x + area.w && p[1] >= area.y && p[1] <= area.y + area.h;
    match pointer.filter(inside) {
        Some(p) => crate::flight::Rect { x: p[0], y: p[1] - line / 2.0, w: 0.0, h: line },
        None => crate::flight::Rect { x: area.x + PAD, y: area.y + area.h - line - PAD * 2.0, w: 0.0, h: line },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_app_is_judged_by_secure_input() {
        assert_eq!(judged(Secrecy::Unknown, true, false), Secrecy::Plain);
        assert_eq!(judged(Secrecy::Unknown, true, true), Secrecy::Unknown);
        assert_eq!(judged(Secrecy::Unknown, false, false), Secrecy::Unknown);
        assert_eq!(judged(Secrecy::Secure, true, false), Secrecy::Secure);
    }

    #[test]
    fn only_an_answer_makes_a_field_plain() {
        assert_eq!(secrecy_of(Ok(Some("AXSecureTextField"))), Secrecy::Secure);
        assert_eq!(secrecy_of(Ok(Some("AXSearchField"))), Secrecy::Plain);
        assert_eq!(secrecy_of(Err(AX_ERROR_NO_VALUE)), Secrecy::Plain);
        assert_eq!(secrecy_of(Err(AX_ERROR_ATTRIBUTE_UNSUPPORTED)), Secrecy::Plain);
        // -25204: the app did not answer in time, -25211: Accessibility is turned off.
        assert_eq!(secrecy_of(Err(-25204)), Secrecy::Unknown);
        assert_eq!(secrecy_of(Err(-25211)), Secrecy::Unknown);
        assert_eq!(secrecy_of(Ok(None)), Secrecy::Unknown);
    }
}
