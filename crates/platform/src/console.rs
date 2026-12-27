//! What `hyaloctl` needs of its console.
use windows::core::BOOL;
use windows::Win32::System::Console::*;

extern "system" fn keep(kind: u32) -> BOOL {
    // Ctrl+C and Ctrl+Break go to every program on the console. The command decides what they mean; we wait
    // for it to end and tell how. Closing the console ends us as usual.
    (kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT).into()
}

/// Stay alive through Ctrl+C. A handler is not inherited, so the command still gets the key as usual, which
/// `SetConsoleCtrlHandler(NULL, TRUE)` would take from it.
pub fn outlive_ctrl_c() {
    // SAFETY: a plain function that lives as long as the program.
    let _ = unsafe { SetConsoleCtrlHandler(Some(keep), true) };
}
