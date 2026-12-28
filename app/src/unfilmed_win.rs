//! Pictures of the screen of Windows without Figaro's own cursor and plate, for when the
//! person lets recorders have them (`recorded` in the settings). While recorders do not have
//! them, `WDA_EXCLUDEFROMCAPTURE` keeps them out of every picture and nothing here is needed.
//!
//! The Magnification API draws the desktop without the windows it is told to leave out, and
//! gives the pixels to a callback. With several displays it is not reliable, so there our
//! windows are kept out of all captures for the time of one frame: a recording then sees them
//! blink, and the agent never sees them.

use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::HRGN;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Magnification::{
    MagInitialize, MagSetImageScalingCallback, MagSetWindowFilterList, MagSetWindowSource, MAGIMAGEHEADER, MW_FILTERMODE_EXCLUDE, WC_MAGNIFIER,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, FindWindowExW, GetWindowDisplayAffinity, GetWindowThreadProcessId, IsWindowVisible, PeekMessageW, SetWindowDisplayAffinity,
    SetWindowPos, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOZORDER, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

/// The class of the cursor's window and the title of the plate's.
pub const CURSOR: windows_sys::core::PCWSTR = w!("FigaroOverlay");
pub const PLATE: windows_sys::core::PCWSTR = w!("Figaro at hand");

/// Shows a window of ours to recorders or hides it from them. False: this Windows cannot hide it.
pub fn share(window: HWND, on: bool) -> bool {
    // SAFETY: a plain flag for a window; a stale handle only makes the call fail.
    unsafe { SetWindowDisplayAffinity(window, if on { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }) != 0 }
}

/// Can every window of ours be left out of a frame, those of other processes too?
pub fn sure() -> bool {
    super::displays() == 1
}

/// Our windows that a capture would have now.
fn ours() -> Vec<isize> {
    let mut found = Vec::new();
    for (class, title) in [(CURSOR, std::ptr::null()), (std::ptr::null(), PLATE)] {
        let mut after: HWND = std::ptr::null_mut();
        // SAFETY: the names are NUL-terminated constants; `affinity` lives on the stack.
        unsafe {
            loop {
                after = FindWindowExW(std::ptr::null_mut(), after, class, title);
                if after.is_null() {
                    break;
                }
                let mut affinity = 0;
                if IsWindowVisible(after) != 0 && GetWindowDisplayAffinity(after, &mut affinity) != 0 && affinity == WDA_NONE {
                    found.push(after as isize);
                }
            }
        }
    }
    found
}

/// The pixels (BGRA rows) of this part of the desktop without our windows: `plain` takes an
/// ordinary picture.
pub fn picture((x, y, w, h): (i32, i32, i32, i32), plain: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    let ours = ours();
    if ours.is_empty() {
        return plain();
    }
    if sure() {
        if let Some(p) = magnified(Ask { area: (x, y, w, h), without: ours.clone() }) {
            return Ok(p);
        }
    }
    // SAFETY: `pid` lives on the stack; no other pointers.
    let mine: Vec<isize> = ours.into_iter().filter(|o| unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(*o as HWND, &mut pid);
        pid == GetCurrentProcessId()
    }).collect();
    mine.iter().for_each(|o| { share(*o as HWND, false); });
    // SAFETY: no arguments; it waits for the next picture of the desktop.
    unsafe { DwmFlush() };
    let made = plain();
    mine.iter().for_each(|o| { share(*o as HWND, true); });
    made
}

struct Ask {
    area: (i32, i32, i32, i32),
    without: Vec<isize>,
}

type Answer = Option<Vec<u8>>;

/// The magnifier's window belongs to a thread, so all the asking goes to one.
fn magnified(ask: Ask) -> Answer {
    static THREAD: OnceLock<Mutex<(Sender<Ask>, Receiver<Answer>)>> = OnceLock::new();
    let line = THREAD.get_or_init(|| {
        let ((ask, asked), (answer, answers)) = (channel(), channel());
        std::thread::spawn(move || serve(asked, answer));
        Mutex::new((ask, answers))
    });
    let line = line.lock().unwrap_or_else(|e| e.into_inner());
    // an answer nobody waited for is about an older frame
    while line.1.try_recv().is_ok() {}
    let (_, _, w, h) = ask.area;
    line.0.send(ask).ok()?;
    let made = line.1.recv_timeout(Duration::from_secs(2)).ok().flatten()?;
    (made.len() == w as usize * h as usize * 4).then_some(made)
}

fn serve(asked: Receiver<Ask>, answer: Sender<Answer>) {
    crate::desktop::dpi_aware();
    let Some(magnifier) = magnifier() else { return };
    loop {
        match asked.recv_timeout(Duration::from_millis(100)) {
            Ok(ask) => {
                if answer.send(look(magnifier, ask)).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // SAFETY: `msg` is a zeroed MSG on the stack that the system fills in.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
    }
}

/// The control that draws the desktop, in a window that is never shown.
fn magnifier() -> Option<HWND> {
    // SAFETY: the class names are NUL-terminated constants, the handles are those just made.
    unsafe {
        if MagInitialize() == 0 {
            return None;
        }
        let module = GetModuleHandleW(std::ptr::null());
        let none = std::ptr::null_mut();
        let host = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), w!("Figaro frames"), WS_POPUP, 0, 0, 0, 0, none, none, module, std::ptr::null());
        if host.is_null() {
            return None;
        }
        let it = CreateWindowExW(0, WC_MAGNIFIER, w!("Figaro frames"), WS_CHILD | WS_VISIBLE, 0, 0, 0, 0, host, none, module, std::ptr::null());
        (!it.is_null() && MagSetImageScalingCallback(it, Some(drawn)) != 0).then_some(it)
    }
}

thread_local! {
    static DRAWN: RefCell<Option<(u32, u32, Vec<u8>)>> = const { RefCell::new(None) };
}

/// The magnifier has the picture: keeps its rows without the gaps between them.
unsafe extern "system" fn drawn(_: HWND, from: *mut core::ffi::c_void, head: MAGIMAGEHEADER, _: *mut core::ffi::c_void, _: MAGIMAGEHEADER, _: RECT, _: RECT, _: HRGN) -> i32 {
    let (row, stride) = (head.width as usize * 4, head.stride as usize);
    if from.is_null() || stride < row || head.height == 0 {
        return 0;
    }
    // SAFETY: the system gives `height` rows of `stride` bytes from `offset` on; the last one
    // is read only as far as its pixels go.
    let all = unsafe { std::slice::from_raw_parts((from as *const u8).add(head.offset as usize), stride * (head.height as usize - 1) + row) };
    let pixels = all.chunks(stride).flat_map(|r| &r[..row]).copied().collect();
    DRAWN.with(|d| *d.borrow_mut() = Some((head.width, head.height, pixels)));
    1
}

fn look(magnifier: HWND, ask: Ask) -> Answer {
    let (x, y, w, h) = ask.area;
    let mut without: Vec<HWND> = ask.without.iter().map(|o| *o as HWND).collect();
    DRAWN.with(|d| d.borrow_mut().take());
    // SAFETY: our own window on this thread; the list of windows outlives the call. The
    // callback runs before the last call returns.
    unsafe {
        if MagSetWindowFilterList(magnifier, MW_FILTERMODE_EXCLUDE, without.len() as i32, without.as_mut_ptr()) == 0
            || SetWindowPos(magnifier, std::ptr::null_mut(), 0, 0, w, h, SWP_NOACTIVATE | SWP_NOZORDER) == 0
            || MagSetWindowSource(magnifier, RECT { left: x, top: y, right: x + w, bottom: y + h }) == 0
        {
            return None;
        }
    }
    DRAWN.with(|d| d.borrow_mut().take()).filter(|(a, b, _)| (*a, *b) == (w as u32, h as u32)).map(|(_, _, p)| p)
}
