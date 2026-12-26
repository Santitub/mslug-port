//! Messages on Windows, where the program does not open a terminal of its own:
//! they go to the one it was started from and, if there is none, the errors that
//! prevent it from starting are shown in a window. Elsewhere there is nothing to do.

/// Uses the terminal the program was started from, unless its output already goes
/// somewhere (a file or another program).
pub fn attach() {
    #[cfg(windows)]
    if !output() {
        // SAFETY: Windows call without pointers.
        unsafe { win::AttachConsole(win::ATTACH_PARENT_PROCESS) };
    }
}

/// Shows an error in a window if there is nowhere else to read it.
pub fn show_error(e: &anyhow::Error) {
    #[cfg(windows)]
    if !output() {
        use sdl2::messagebox::{show_simple_message_box, MessageBoxFlag};
        let _ = show_simple_message_box(MessageBoxFlag::ERROR, "Metal Slug", &format!("{e:#}"), None);
    }
    #[cfg(not(windows))]
    let _ = e;
}

/// Runs `cmd` without the terminal window that Windows opens for console programs.
pub fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(win::CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(windows)]
fn output() -> bool {
    use std::os::windows::io::AsRawHandle;
    !std::io::stderr().as_raw_handle().is_null() || !std::io::stdout().as_raw_handle().is_null()
}

#[cfg(windows)]
mod win {
    pub const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn AttachConsole(process: u32) -> i32;
    }
}
