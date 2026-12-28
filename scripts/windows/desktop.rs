#![windows_subsystem = "windows"]

use std::{io, os::windows::process::CommandExt, process::{Command, Stdio}};

fn start() -> io::Result<()> {
    let app = std::env::current_exe()?.with_file_name("figaro.exe");
    Command::new(app)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW; Figaro creates its own GUI.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn main() {
    if let Err(error) = start() {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
        }
        let message: Vec<_> = error.to_string().encode_utf16().chain(Some(0)).collect();
        let title: Vec<_> = "Figaro".encode_utf16().chain(Some(0)).collect();
        unsafe { MessageBoxW(0, message.as_ptr(), title.as_ptr(), 0x10) };
        std::process::exit(1);
    }
}
