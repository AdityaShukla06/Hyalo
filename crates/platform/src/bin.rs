//! The Recycle Bin (T19): how much is in it, emptying it once the user said yes, and word when it changes.
use crate::util::hwnd;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

/// Bytes and items in the Recycle Bins of all drives.
pub fn size() -> Option<(u64, u64)> {
    let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    // SAFETY: no root asks about all drives; the structure carries its size.
    unsafe { SHQueryRecycleBinW(None, &mut q).ok()? };
    Some((q.i64Size.max(0) as u64, q.i64NumItems.max(0) as u64))
}

/// Empty it without Windows' question: ours came first.
pub fn empty() -> bool {
    // SAFETY: no window, all drives.
    unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION).is_ok() }
}

/// While it lives, the shell posts `message` to `window` whenever something goes into the bin or leaves it.
pub struct Watch(u32);
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the id came from SHChangeNotifyRegister.
        unsafe {
            let _ = SHChangeNotifyDeregister(self.0);
        }
    }
}
pub fn watch(window: isize, message: u32) -> Option<Watch> {
    // SAFETY: the folder's id list lives until the call has copied it, and is freed afterwards.
    unsafe {
        let pidl: *mut ITEMIDLIST = SHGetSpecialFolderLocation(None, CSIDL_BITBUCKET as i32).ok()?;
        let entry = SHChangeNotifyEntry { pidl, fRecursive: true.into() };
        // Only things coming and going, as the shell does them: asking for the size updates the bin's own files,
        // and "updated" news about those would answer every question with another one.
        let events = SHCNE_CREATE | SHCNE_DELETE | SHCNE_RENAMEITEM | SHCNE_MKDIR | SHCNE_RMDIR;
        let id = SHChangeNotifyRegister(hwnd(window), SHCNRF_ShellLevel | SHCNRF_NewDelivery, events.0 as i32, message, 1, &entry);
        windows::Win32::System::Com::CoTaskMemFree(Some(pidl as _));
        (id != 0).then_some(Watch(id))
    }
}
