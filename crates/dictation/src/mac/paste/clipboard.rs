//! The clipboard: a snapshot with all formats, writing text and bringing back the earlier contents.
use crate::mac::pool;
use lang::{tr, trf};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{c_void, CStr};

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

const PLAIN_TEXT: &str = "public.utf8-plain-text";
/// A request to clipboard managers not to remember these contents.
const TRANSIENT: &str = "org.nspasteboard.TransientType";
/// A clipboard larger than this is not saved for restoring.
const SNAPSHOT_LIMIT: usize = 64 * 1024 * 1024;

/// The contents of the clipboard with all formats.
pub struct Snapshot {
    /// The clipboard change number at which the contents were taken.
    pub(super) count: isize,
    items: Vec<Vec<(String, Vec<u8>)>>,
}

impl Snapshot {
    /// The change `ours` is the first after the snapshot: nobody copied anything between it and our write.
    pub(super) fn followed_by(&self, ours: isize) -> bool {
        ours == self.count + 1
    }
}

unsafe fn general() -> *mut AnyObject {
    msg_send![class!(NSPasteboard), generalPasteboard]
}

unsafe fn text_of(value: *const AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let utf8: *const std::ffi::c_char = msg_send![value, UTF8String];
    (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
}

pub fn change_count() -> isize {
    pool(|| unsafe { msg_send![general(), changeCount] })
}

/// A snapshot of the clipboard, and only a full one. If even one declared format could not be read, it is an error:
/// by bringing back such a snapshot we would silently lose part of what was copied.
pub fn snapshot() -> Result<Snapshot, String> {
    pool(|| snapshot_of(unsafe { general() }))
}

fn snapshot_of(board: *mut AnyObject) -> Result<Snapshot, String> {
    // SAFETY: the arrays and the data belong to the pool; the bytes are copied at once.
    unsafe {
        let count: isize = msg_send![board, changeCount];
        let items: *mut AnyObject = msg_send![board, pasteboardItems];
        if items.is_null() {
            return Err(tr!("the clipboard cannot be read").into());
        }
        let length: usize = msg_send![items, count];
        let mut all = Vec::with_capacity(length);
        let mut total = 0usize;
        for i in 0..length {
            let item: *mut AnyObject = msg_send![items, objectAtIndex: i];
            let types: *mut AnyObject = msg_send![item, types];
            let n: usize = msg_send![types, count];
            let mut flavors = Vec::with_capacity(n);
            for j in 0..n {
                let kind: *mut AnyObject = msg_send![types, objectAtIndex: j];
                let name = text_of(kind).ok_or(tr!("a clipboard format without a name"))?;
                let data: *mut AnyObject = msg_send![item, dataForType: kind];
                if data.is_null() {
                    return Err(trf!("the format “{name}” cannot be read", name = name));
                }
                let size: usize = msg_send![data, length];
                let bytes: *const c_void = msg_send![data, bytes];
                total += size;
                if total > SNAPSHOT_LIMIT {
                    return Err(tr!("there is too much data on the clipboard").into());
                }
                let copy = if size == 0 { Vec::new() } else { std::slice::from_raw_parts(bytes as *const u8, size).to_vec() };
                flavors.push((name, copy));
            }
            all.push(flavors);
        }
        let after: isize = msg_send![board, changeCount];
        if after != count {
            return Err(tr!("the clipboard was changed while it was being read").into());
        }
        Ok(Snapshot { count, items: all })
    }
}

/// Brings back the earlier contents only if the clipboard is still the one we wrote (`ours`). What someone copied
/// in the meantime stays.
pub(super) fn restore_over(snapshot: &Snapshot, ours: isize) -> Result<(), String> {
    pool(|| restore_to(unsafe { general() }, snapshot, ours))
}

/// First puts all items together and only then clears the clipboard: a failure must not leave it empty.
fn restore_to(board: *mut AnyObject, snapshot: &Snapshot, ours: isize) -> Result<(), String> {
    // SAFETY: we create clipboard items and pass them to the system; our own references are released.
    unsafe {
        let array: *mut AnyObject = msg_send![class!(NSMutableArray), array];
        for flavors in &snapshot.items {
            let item: *mut AnyObject = msg_send![class!(NSPasteboardItem), new];
            let mut refused = None;
            for (name, bytes) in flavors {
                let data: *mut AnyObject = msg_send![class!(NSData), dataWithBytes: bytes.as_ptr() as *const c_void, length: bytes.len()];
                let set: Bool = msg_send![item, setData: data, forType: &*NSString::from_str(name)];
                if !set.as_bool() {
                    refused = Some(trf!("the system did not accept the format “{name}”", name = name));
                    break;
                }
            }
            let _: () = msg_send![array, addObject: item];
            let _: () = msg_send![item, release];
            if let Some(why) = refused {
                return Err(why);
            }
        }
        // Putting the items together was not instant (up to tens of megabytes): the comparison is right before the clearing.
        let now: isize = msg_send![board, changeCount];
        if now != ours {
            return Ok(());
        }
        let _: isize = msg_send![board, clearContents];
        if snapshot.items.is_empty() {
            return Ok(());
        }
        let written: Bool = msg_send![board, writeObjects: array];
        if written.as_bool() {
            Ok(())
        } else {
            Err(tr!("the system did not write the earlier contents").into())
        }
    }
}

/// Puts text on the clipboard. `transient`: it is temporary, the clipboard history need not keep it.
pub fn write_text(text: &str, transient: bool) -> bool {
    pool(|| write_to(unsafe { general() }, text, transient).1)
}

/// The same, but with the number of the clipboard change made by this write: while it has not changed, the clipboard is
/// ours. The number must not be read separately: someone else could copy between the write and the read.
/// `None`: the clipboard was changed after `expected`: someone else's contents are not overwritten.
pub(super) fn write_owned(text: &str, transient: bool, expected: isize) -> Option<(isize, bool)> {
    pool(|| {
        // SAFETY: the general clipboard lives as long as the program.
        let board = unsafe { general() };
        let now: isize = unsafe { msg_send![board, changeCount] };
        (now == expected).then(|| write_to(board, text, transient))
    })
}

fn write_to(board: *mut AnyObject, text: &str, transient: bool) -> (isize, bool) {
    // SAFETY: the strings live until the end of the call.
    unsafe {
        let ours: isize = msg_send![board, clearContents];
        let ok: Bool = msg_send![board, setString: &*NSString::from_str(text), forType: &*NSString::from_str(PLAIN_TEXT)];
        if transient {
            // Only a request: if it is not accepted, the words are in place anyway.
            let _: Bool = msg_send![board, setString: &*NSString::from_str(""), forType: &*NSString::from_str(TRANSIENT)];
        }
        (ours, ok.as_bool())
    }
}

/// A check of "put the words, bring back the earlier contents" on a separate temporary clipboard: the real one is not touched.
pub fn self_check() -> bool {
    pool(|| {
        // SAFETY: the temporary clipboard is created and released here.
        unsafe {
            let board: *mut AnyObject = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let read = || -> Option<String> {
                let value: *mut AnyObject = msg_send![board, stringForType: &*NSString::from_str(PLAIN_TEXT)];
                text_of(value)
            };
            let mut fine = write_to(board, "the earlier contents", false).1;
            let before = snapshot_of(board);
            let (ours, written) = write_to(board, "the spoken words", true);
            fine &= written && read().as_deref() == Some("the spoken words");
            // The check "the clipboard is still ours" rests on this: after the clearing, a write does not change the change number.
            let now: isize = msg_send![board, changeCount];
            fine &= now == ours;
            fine &= before.is_ok_and(|before| before.followed_by(ours) && restore_to(board, &before, ours).is_ok());
            fine &= read().as_deref() == Some("the earlier contents");
            let _: () = msg_send![board, releaseGlobally];
            fine
        }
    })
}
