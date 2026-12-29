//! The pipe of the live tiles (D5). Only the current Windows user can open it, never from another computer, and
//! there is no network port. One thread waits for every connection at once and sleeps while nothing comes.
//!
//! Its security descriptor is set explicitly ([`descriptor`]): owned by the user, network logons denied, the
//! user's own account allowed and nobody else. Other users, services and programs at low integrity cannot open
//! it. The first instance is made with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a pipe of the same name made earlier
//! by someone else is noticed instead of shared, and `hyaloctl` checks the owner before it writes anything.
use std::ffi::c_void;
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// Bytes read at a time.
const CHUNK: usize = 4096;
/// Connections at once; those beyond are closed at once.
pub const MAX: usize = smooth_core::tiles::MAX_CLIENTS;

/// The string form of the current user's SID, such as `S-1-5-21-…-1001`.
pub fn user_sid() -> Option<String> {
    // SAFETY: the token handle is ours and closed below; the buffer is sized by the first call and outlives
    // the use of the SID inside it; the string from ConvertSidToStringSidW is freed with LocalFree.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut n = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut n);
        let mut buf = vec![0u64; (n as usize).div_ceil(8).max(1)];
        let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut c_void), n, &mut n);
        let _ = CloseHandle(token);
        got.ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        sid_text(user.User.Sid)
    }
}
/// SAFETY: `sid` must point at a valid SID.
unsafe fn sid_text(sid: PSID) -> Option<String> {
    let mut s = PWSTR::null();
    // SAFETY: as promised by the caller; the string is freed with LocalFree.
    unsafe {
        ConvertSidToStringSidW(sid, &mut s).ok()?;
        let t = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
        t
    }
}

/// The name of the pipe for this user. A test copy with its own data folder (`HYALO_HOME`) has a pipe of its own,
/// and `hyaloctl` finds it through the same variable.
pub fn name() -> Option<String> {
    let sid = user_sid()?;
    let home = std::env::var("HYALO_HOME").ok().filter(|h| !h.is_empty());
    Some(match home {
        None => format!(r"\\.\pipe\hyalo-tiles-{sid}"),
        Some(h) => format!(r"\\.\pipe\hyalo-tiles-{sid}-{:08x}", smooth_core::hookfile::digest(&h.to_lowercase()) as u32),
    })
}

/// The security descriptor of the pipe, in SDDL: owner and group the user, a protected list that denies network
/// logons and allows the user, and nobody else.
pub fn descriptor(sid: &str) -> String {
    format!("O:{sid}G:{sid}D:P(D;;GA;;;NU)(A;;GA;;;{sid})")
}

/// What happens on the pipe.
#[derive(Debug)]
pub enum Event {
    /// A connection, and the process at its other end.
    Open(u64, u32),
    Data(u64, Vec<u8>),
    Closed(u64),
}

struct Io {
    h: HANDLE,
    ev: HANDLE,
    ov: Box<OVERLAPPED>,
    buf: Box<[u8; CHUNK]>,
}
// SAFETY: the handles and buffers are moved to the pipe's thread once and used only there.
unsafe impl Send for Io {}
impl Io {
    fn new(h: HANDLE) -> Option<Io> {
        // SAFETY: a plain manual-reset event, closed in Drop.
        let ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
        Some(Io { h, ev, ov: Box::new(OVERLAPPED { hEvent: ev, ..Default::default() }), buf: Box::new([0; CHUNK]) })
    }
    /// Start reading. False when the other end is gone.
    fn read(&mut self) -> bool {
        // SAFETY: the buffer and the OVERLAPPED are boxed and live until the read is over or cancelled (Drop).
        match unsafe { ReadFile(self.h, Some(&mut self.buf[..]), None, Some(&mut *self.ov)) } {
            Ok(()) => true,
            Err(e) => e.code() == ERROR_IO_PENDING.to_hresult(),
        }
    }
    /// What the finished operation brought.
    fn result(&mut self) -> Option<u32> {
        let mut n = 0;
        // SAFETY: the OVERLAPPED belongs to this handle and its operation has signalled.
        unsafe { GetOverlappedResult(self.h, &*self.ov, &mut n, false) }.ok().map(|_| n)
    }
}
impl Drop for Io {
    fn drop(&mut self) {
        // SAFETY: cancel what may be going on and wait for it, so the buffers are not in use when they are freed.
        unsafe {
            let mut n = 0;
            if CancelIoEx(self.h, Some(&*self.ov)).is_ok() {
                let _ = GetOverlappedResult(self.h, &*self.ov, &mut n, true);
            }
            let _ = CloseHandle(self.h);
            let _ = CloseHandle(self.ev);
        }
    }
}

/// The security descriptor in memory, freed with it.
struct Sd(PSECURITY_DESCRIPTOR);
impl Drop for Sd {
    fn drop(&mut self) {
        // SAFETY: made by ConvertStringSecurityDescriptorToSecurityDescriptorW, which says to free it with LocalFree.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

/// One instance of the pipe that waits for a connection.
fn instance(name: &HSTRING, sd: &Sd, first: bool) -> windows::core::Result<HANDLE> {
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0 .0, bInheritHandle: false.into() };
    let flags = PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    // SAFETY: the name and the attributes live for the call; the handle is owned by the caller.
    let h = unsafe { CreateNamedPipeW(name, flags, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 0, 64 * 1024, 0, Some(&sa)) };
    if h.is_invalid() {
        return Err(windows::core::Error::from_thread());
    }
    Ok(h)
}
/// How waiting for a client began.
#[derive(Clone, Copy, PartialEq)]
enum Listen {
    /// Its event signals when one comes.
    Waiting,
    /// One came in between making the instance and waiting for it: there is no operation to ask about.
    Here,
    Failed,
}
/// Wait for a client on `io`.
fn listen(io: &mut Io) -> Listen {
    // SAFETY: the OVERLAPPED is boxed in `io` and outlives the operation.
    match unsafe { ConnectNamedPipe(io.h, Some(&mut *io.ov)) } {
        Ok(()) => Listen::Waiting,
        // Or it came, wrote and went before we waited: what it wrote is still there to be read.
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() || e.code() == ERROR_NO_DATA.to_hresult() => {
            // SAFETY: our own event, so the loop wakes for it.
            let _ = unsafe { SetEvent(io.ev) };
            Listen::Here
        }
        Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => Listen::Waiting,
        Err(_) => {
            // Never deaf for good: the loop makes a fresh instance, but not in a hurry.
            std::thread::sleep(std::time::Duration::from_millis(100));
            // SAFETY: as above.
            let _ = unsafe { SetEvent(io.ev) };
            Listen::Failed
        }
    }
}

/// An event both sides hold: closed when the last of them lets go, so nobody signals a handle that is something else by now.
struct Stop(HANDLE);
// SAFETY: an event handle may be signalled and waited for from any thread.
unsafe impl Send for Stop {}
// SAFETY: as above.
unsafe impl Sync for Stop {}
impl Drop for Stop {
    fn drop(&mut self) {
        // SAFETY: our own event, and nobody else holds it any more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The pipe while it is open; it closes, with every connection, when this is dropped.
pub struct Serve {
    stop: std::sync::Arc<Stop>,
}
impl Drop for Serve {
    fn drop(&mut self) {
        // SAFETY: the event is open as long as we hold it; the thread closes its own handles once it sees it.
        let _ = unsafe { SetEvent(self.stop.0) };
    }
}

/// Open the pipe `name` and hand everything that happens on it to `on`, on a thread of its own.
/// Fails when the pipe cannot be made, or someone else has made one of that name.
pub fn serve(name: &str, mut on: impl FnMut(Event) + Send + 'static) -> windows::core::Result<Serve> {
    let sid = user_sid().ok_or_else(windows::core::Error::from_thread)?;
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text lives for the call; the descriptor is freed by `Sd`.
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(descriptor(&sid)), SDDL_REVISION_1, &mut psd, None)? };
    let sd = Sd(psd);
    let name = HSTRING::from(name);
    let first = instance(&name, &sd, true)?;
    // SAFETY: a manual-reset event, closed by `Stop`.
    let stop = std::sync::Arc::new(Stop(unsafe { CreateEventW(None, true, false, PCWSTR::null())? }));
    let mut wait = Io::new(first).ok_or_else(windows::core::Error::from_thread)?;
    let seen = stop.clone();
    let sd_raw = sd.0 .0 as isize;
    std::mem::forget(sd);
    crate::util::thread("tiles pipe", move || {
        let sd = Sd(PSECURITY_DESCRIPTOR(sd_raw as *mut c_void));
        let mut conns: Vec<(u64, Io)> = vec![];
        let mut next = 0u64;
        let mut listening = listen(&mut wait);
        loop {
            let mut hs = vec![seen.0, wait.ev];
            hs.extend(conns.iter().map(|c| c.1.ev));
            // SAFETY: every handle in the list is open for as long as the call.
            let r = unsafe { WaitForMultipleObjects(&hs, false, INFINITE) };
            let mut i = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if i == 1 && conns.len() >= MAX {
                // Full: whoever is done goes first, and may leave a place for the new one. Its event stays set.
                // SAFETY: as above, without waiting.
                let r = unsafe { WaitForMultipleObjects(&hs[2..], false, 0) };
                let k = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                if k < conns.len() {
                    i = k + 2;
                }
            }
            if i == 0 || i >= hs.len() {
                break;
            }
            if i == 1 {
                let ok = match listening {
                    Listen::Here => true,
                    Listen::Waiting => wait.result().is_some(),
                    Listen::Failed => false,
                };
                // A fresh instance takes the place of the one that was taken.
                let Ok(h) = instance(&name, &sd, false) else { break };
                let Some(mut fresh) = Io::new(h) else { break };
                std::mem::swap(&mut wait, &mut fresh);
                listening = listen(&mut wait);
                if !ok || conns.len() >= MAX {
                    continue;
                }
                let mut pid = 0;
                // SAFETY: a connected server end of the pipe.
                let _ = unsafe { GetNamedPipeClientProcessId(fresh.h, &mut pid) };
                next += 1;
                on(Event::Open(next, pid));
                if fresh.read() {
                    conns.push((next, fresh));
                } else {
                    on(Event::Closed(next));
                }
                continue;
            }
            let k = i - 2;
            let (id, io) = &mut conns[k];
            let id = *id;
            match io.result() {
                Some(n) => {
                    if n > 0 {
                        on(Event::Data(id, io.buf[..n as usize].to_vec()));
                    }
                    if !io.read() {
                        conns.remove(k);
                        on(Event::Closed(id));
                    }
                }
                None => {
                    conns.remove(k);
                    on(Event::Closed(id));
                }
            }
        }
        for (id, _) in conns.drain(..) {
            on(Event::Closed(id));
        }
        drop(wait);
        drop(sd);
    });
    Ok(Serve { stop })
}

/// The writing end, as `hyaloctl` holds it.
pub struct Client(HANDLE);
// SAFETY: a file handle may be used from any thread.
unsafe impl Send for Client {}
impl Client {
    /// Send one line; false when the pipe is gone.
    pub fn line(&mut self, s: &str) -> bool {
        let mut b = s.as_bytes().to_vec();
        b.push(b'\n');
        self.bytes(&b)
    }
    /// Any bytes at all, as they are: for checks with broken input.
    pub fn bytes(&mut self, b: &[u8]) -> bool {
        let mut n = 0;
        // SAFETY: a pipe handle opened for writing; the buffer lives for the call.
        unsafe { WriteFile(self.0, Some(b), Some(&mut n), None) }.is_ok() && n as usize == b.len()
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: our own handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Connect to the pipe, waiting at most `wait_ms` while it is busy. `None` when Hyalo is not listening, or the
/// pipe of that name does not belong to this user. Never blocks longer than that.
pub fn connect(name: &str, wait_ms: u32) -> Option<Client> {
    let n = HSTRING::from(name);
    // Identification only: a server that is not ours could not act as this user.
    let flags = SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
    let open = || {
        // SAFETY: the name lives for the call; the handle is owned by the Client made from it.
        unsafe { CreateFileW(&n, FILE_GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None) }
    };
    let until = std::time::Instant::now() + std::time::Duration::from_millis(wait_ms as u64);
    let h = loop {
        match open() {
            Ok(h) => break h,
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {}
            Err(_) => return None,
        }
        // Somebody else may take the free place first, so again until the time is up. Zero would mean "the default".
        let left = until.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        // SAFETY: plain call with a live name.
        if left == 0 || !unsafe { WaitNamedPipeW(&n, left) }.as_bool() {
            return None;
        }
    };
    let c = Client(h);
    // Its owner must be the user we run as.
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the owner points into the descriptor, which is freed after it was read.
    let mine = unsafe {
        let r = GetSecurityInfo(c.0, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, Some(&mut sd));
        let t = if r == ERROR_SUCCESS { sid_text(owner) } else { None };
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        t
    };
    (mine.is_some() && mine == user_sid()).then_some(c)
}

/// The security descriptor of an open pipe, in SDDL: for the report and the check that it is what was set.
pub fn read_descriptor(name: &str) -> Option<String> {
    let c = connect(name, 0)?;
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the descriptor is freed after its text was made; the text is freed with LocalFree.
    unsafe {
        let info = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        if GetSecurityInfo(c.0, SE_KERNEL_OBJECT, info, None, None, None, None, Some(&mut sd)) != ERROR_SUCCESS {
            return None;
        }
        let mut s = PWSTR::null();
        let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, info, &mut s, None).is_ok();
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        if !ok {
            return None;
        }
        let t = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Clients that write and leave at once, faster than the pipe can turn round: every line arrives, and it still
    /// listens afterwards.
    #[test]
    fn hasty_clients_do_not_make_it_deaf() {
        let name = format!(r"\\.\pipe\hyalo-test-hasty-{}", std::process::id());
        let (tx, rx) = mpsc::channel();
        let serve = serve(&name, move |e| {
            if let Event::Data(_, b) = e {
                let _ = tx.send(b.len());
            }
        })
        .unwrap();
        let sent: usize = std::thread::scope(|s| {
            let n = &name;
            (0..4).map(|_| s.spawn(move || (0..500).filter(|_| connect(n, 2000).is_some_and(|mut c| c.line("{}"))).count() * 3)).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).sum()
        });
        assert!(sent == 2000 * 3, "{sent} bytes went in");
        let mut got = 0;
        while got < sent {
            got += rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("{got} of {sent} bytes arrived"));
        }
        assert!(connect(&name, 2000).is_some_and(|mut c| c.line("x")), "still listening");
        drop(serve);
        std::thread::sleep(Duration::from_millis(200));
        assert!(connect(&name, 0).is_none(), "gone");
    }
}
