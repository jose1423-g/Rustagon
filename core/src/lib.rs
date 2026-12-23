pub mod config;
pub mod dns;
pub mod global;
pub mod hosts;
pub mod layout;
pub mod procs;
pub mod projects;
pub mod services;

/// Evita que cada proceso hijo abra una ventana de consola en Windows.
pub fn hide_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}
