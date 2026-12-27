//! Keyboard languages (T17). Windows has no event for "the language of the window in front changed" that reaches a
//! program which is not the shell, so the shell looks when the window in front changes, when the shell hook says
//! `HSHELL_LANGUAGE`, and shortly after the usual shortcuts (Win+Space, Alt+Shift, Ctrl+Shift). Nothing polls.
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layout {
    /// The handle Windows knows the layout by.
    pub hkl: isize,
    /// Two letters on the bar, such as `EN`; with the region when two share a language, such as `EN GB`.
    pub short: String,
    /// In the language of Windows, such as "English (United Kingdom)".
    pub name: String,
    /// The window in front types with it.
    pub on: bool,
}

/// The layouts the user has, with the one of the window in front marked.
pub fn list() -> Vec<Layout> {
    // SAFETY: the first call asks for the count, the second fills a buffer of that many handles.
    let hkls = unsafe {
        let n = GetKeyboardLayoutList(None);
        let mut v = vec![HKL::default(); n.max(0) as usize];
        let got = GetKeyboardLayoutList(Some(&mut v));
        v.truncate(got.max(0) as usize);
        v
    };
    let now = current();
    let tags: Vec<String> = hkls.iter().map(|h| tag(h.0 as usize as u32 & 0xffff)).collect();
    let shorts = smooth_core::taskbar::lang_short(&tags);
    hkls.iter().zip(tags.iter().zip(shorts)).map(|(h, (t, short))| Layout { hkl: h.0 as isize, short, name: display(t), on: h.0 as isize == now }).collect()
}

/// The layout the window in front types with.
pub fn current() -> isize {
    // SAFETY: plain queries; a window that has gone gives thread 0, whose layout is our own.
    unsafe {
        let fg = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(fg, None);
        GetKeyboardLayout(thread).0 as isize
    }
}

/// Ask the window in front to type with another layout. Posted, never sent: a program that hangs cannot hold the bar.
pub fn switch(hkl: isize) {
    // SAFETY: a posted message with a layout handle Windows gave us; the window decides itself.
    unsafe {
        let fg = GetForegroundWindow();
        let _ = PostMessageW(Some(fg), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(hkl));
    }
}

fn tag(langid: u32) -> String {
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is LOCALE_NAME_MAX_LENGTH long, as the function asks.
    let n = unsafe { LCIDToLocaleName(langid, Some(&mut buf), 0) };
    crate::util::text(&buf[..(n.max(1) - 1) as usize])
}

fn display(tag: &str) -> String {
    let name: Vec<u16> = tag.encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 128];
    // SAFETY: a null-terminated locale name and a buffer whose length is passed along.
    let n = unsafe { GetLocaleInfoEx(PCWSTR(name.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut buf)) };
    if n <= 1 {
        return tag.to_owned();
    }
    crate::util::text(&buf[..(n - 1) as usize])
}
