//! Notices that someone turned the sound on while it was off because of us. One look at the switch at the end is
//! not enough: the person could have turned the sound on and deliberately off again.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

type Listener = unsafe extern "C" fn(object: u32, count: u32, addresses: *const Address, client: *mut c_void) -> i32;

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

const SYSTEM_OBJECT: u32 = 1;
const DEFAULT_OUTPUT: Address = Address { selector: code(b"dOut"), scope: code(b"glob"), element: 0 };
const OUTPUT_MUTE: Address = Address { selector: code(b"mute"), scope: code(b"outp"), element: 0 };

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectHasProperty(object: u32, address: *const Address) -> u8;
    fn AudioObjectSetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: u32, data: *const c_void) -> i32;
    fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    fn AudioObjectAddPropertyListener(object: u32, address: *const Address, listener: Listener, client: *mut c_void) -> i32;
    fn AudioObjectRemovePropertyListener(object: u32, address: *const Address, listener: Listener, client: *mut c_void) -> i32;
}

/// How many times the sound was seen to be on. The counter is shared and lives forever, so a notification that comes
/// after unsubscribing does no harm.
static UNMUTES: AtomicU64 = AtomicU64::new(0);

fn read(object: u32, address: &Address) -> Option<u32> {
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: four bytes are enough for both properties, the size is passed.
    let status = unsafe { AudioObjectGetPropertyData(object, address, 0, std::ptr::null(), &mut size, &mut value as *mut u32 as *mut c_void) };
    (status == 0).then_some(value)
}

unsafe extern "C" fn mute_changed(object: u32, _count: u32, _addresses: *const Address, _client: *mut c_void) -> i32 {
    // Only turning on counts: a late notification about our own muting changes nothing.
    if read(object, &OUTPUT_MUTE) == Some(0) {
        UNMUTES.fetch_add(1, Ordering::SeqCst);
    }
    0
}

/// The default output device.
pub(super) fn default_output() -> Option<u32> {
    read(SYSTEM_OBJECT, &DEFAULT_OUTPUT).filter(|d| *d != 0)
}

/// Whether the device's sound is off. `None`: it does not say, or it is gone.
pub(super) fn is_muted(device: u32) -> Option<bool> {
    read(device, &OUTPUT_MUTE).map(|value| value != 0)
}

pub(super) fn set_mute(device: u32, muted: bool) -> bool {
    let value = u32::from(muted);
    // SAFETY: the property needs exactly four bytes, the size is passed.
    unsafe { AudioObjectSetPropertyData(device, &OUTPUT_MUTE, 0, std::ptr::null(), std::mem::size_of::<u32>() as u32, &value as *const u32 as *const c_void) == 0 }
}

pub(super) struct MuteWatch {
    device: u32,
    before: u64,
}

impl MuteWatch {
    /// Watches this device. `None`: there is nothing to subscribe to.
    pub fn start(device: u32) -> Option<MuteWatch> {
        let before = UNMUTES.load(Ordering::SeqCst);
        // SAFETY: the function and the address live as long as the program, and the subscription has no caller data.
        let added = unsafe { AudioObjectHasProperty(device, &OUTPUT_MUTE) != 0 && AudioObjectAddPropertyListener(device, &OUTPUT_MUTE, mute_changed, std::ptr::null_mut()) == 0 };
        added.then_some(MuteWatch { device, before })
    }

    /// The sound was turned on since the watch started.
    pub fn unmuted(&self) -> bool {
        UNMUTES.load(Ordering::SeqCst) != self.before
    }
}

impl Drop for MuteWatch {
    fn drop(&mut self) {
        // SAFETY: we unsubscribe with the same arguments we subscribed with. A refusal means the device is gone, and the
        // subscription with it.
        unsafe {
            AudioObjectRemovePropertyListener(self.device, &OUTPUT_MUTE, mute_changed, std::ptr::null_mut());
        }
    }
}
