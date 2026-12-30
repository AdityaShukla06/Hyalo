//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::{ERROR_FILE_TOO_LARGE, ERROR_TIMEOUT, E_INVALIDARG};
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;
/// How long one answer may take, all of it.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(120);

pub fn get(url: &str) -> Result<String> {
    get_up_to(url, LIMIT)
}
/// The same for what may be longer.
pub fn get_up_to(url: &str, limit: usize) -> Result<String> {
    fetch(url, limit, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// What is longer than `limit` bytes is an error: a part of it could be taken for the whole. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    let r = request(url, concat!("Hyalo/", env!("CARGO_PKG_VERSION")), limit, so_far)?;
    if r.code != 200 {
        return Err(Error::new(status(r.code as u32), format!("HTTP {}", r.code)));
    }
    Ok(r.body)
}

/// The same from a server on this PC, without encryption, for checks of the updater. Any other address is refused.
pub fn fetch_here(url: &str, server: &str, limit: usize, so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    if !server.starts_with("http://127.0.0.1:") || !url.starts_with(&format!("{server}/")) {
        return Err(E_INVALIDARG.into());
    }
    let r = send(url, "Hyalo test", limit, so_far, true)?;
    if r.code != 200 {
        return Err(Error::new(status(r.code as u32), format!("HTTP {}", r.code)));
    }
    Ok(r.body)
}

/// What a server answered, whatever it was.
pub struct Reply {
    pub code: u16,
    /// Seconds the server asks to wait before the next request.
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// Ask once, as `agent`, and hand back the answer even when it is an error.
pub fn ask(url: &str, agent: &str) -> Result<Reply> {
    request(url, agent, 1 << 20, |_| {})
}

/// Whether an address answers: its status and how long the answer took, in milliseconds. Plain `http://` is allowed
/// here, since nothing is sent but the request itself; at most 64 KB of the answer is read.
pub fn probe(url: &str) -> Option<(u16, u32)> {
    let t = std::time::Instant::now();
    let r = send(url, concat!("Hyalo/", env!("CARGO_PKG_VERSION")), 64 << 10, |_| {}, true).ok()?;
    Some((r.code, t.elapsed().as_millis().min(u32::MAX as u128) as u32))
}

fn request(url: &str, agent: &str, limit: usize, so_far: impl FnMut(usize)) -> Result<Reply> {
    send(url, agent, limit, so_far, false)
}

/// For checks: with `HYALO_NET_LOG` set to a file, each server that is asked is written there with the time. Only its
/// name, never the rest of the address.
fn note(url: &str) {
    static LOG: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let Some(p) = LOG.get_or_init(|| std::env::var_os("HYALO_NET_LOG").map(Into::into)) else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        // In one piece: several threads ask at once.
        let _ = f.write_all(format!("{}\t{}\n", crate::util::now(), smooth_core::online::host(url)).as_bytes());
    }
}

fn send(url: &str, agent: &str, limit: usize, mut so_far: impl FnMut(usize), plain: bool) -> Result<Reply> {
    note(url);
    let begun = std::time::Instant::now();
    // SAFETY: every handle is closed by `Handle`; the buffers passed live across each call and their sizes are given.
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        let secure = u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        if !secure && !(plain && u.nScheme == WINHTTP_INTERNET_SCHEME_HTTP) {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(agent);
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &path, None, None, std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        let mut text = [0u16; 64];
        let mut n = (text.len() * 2) as u32;
        let retry_after = WinHttpQueryHeaders(r.0, WINHTTP_QUERY_RETRY_AFTER, None, Some(text.as_mut_ptr() as _), &mut n, std::ptr::null_mut())
            .ok()
            .and_then(|_| String::from_utf16_lossy(&text[..(n as usize / 2).min(text.len())]).trim().parse::<u64>().ok());
        let mut n = (text.len() * 2) as u32;
        let promised = WinHttpQueryHeaders(r.0, WINHTTP_QUERY_CONTENT_LENGTH, None, Some(text.as_mut_ptr() as _), &mut n, std::ptr::null_mut())
            .ok()
            .and_then(|_| String::from_utf16_lossy(&text[..(n as usize / 2).min(text.len())]).trim().parse::<usize>().ok());
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 {
                // Windows says nothing when the line is cut; half a calendar must not replace a whole one.
                if promised.is_some_and(|p| out.len() < p) {
                    return Err(windows::Win32::Foundation::ERROR_HANDLE_EOF.into());
                }
                break;
            }
            if out.len() + n as usize > limit {
                // Of a website that is only looked at, the first part is enough.
                if plain {
                    break;
                }
                return Err(ERROR_FILE_TOO_LARGE.into());
            }
            // A server that hands over a few bytes now and then would hold us for ever.
            if begun.elapsed() > LONGEST {
                return Err(ERROR_TIMEOUT.into());
            }
            out.extend_from_slice(&b[..n as usize]);
            so_far(out.len());
        }
        Ok(Reply { code: code as u16, retry_after, body: out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    /// A server on this PC that does `f` with its first visitor.
    fn server(f: impl FnOnce(TcpStream) + Send + 'static) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let _ = s.read(&mut [0; 2048]);
                f(s)
            }
        });
        format!("http://{at}/x")
    }
    fn ask(url: &str) -> (Result<Reply>, Duration) {
        let t = Instant::now();
        (send(url, "test", 100_000, |_| {}, true), t.elapsed())
    }

    #[test]
    fn a_bad_server_costs_time_but_nothing_else() {
        // Nobody there, nonsense, an answer cut off, and one that promises more than it sends.
        assert!(ask("http://127.0.0.1:1/x").0.is_err());
        assert!(ask(&server(|mut s| drop(s.write_all(b"\0\xff\xfe nonsense \r\n\r\n")))).0.is_err());
        assert!(ask(&server(drop)).0.is_err());
        assert!(ask(&server(|mut s| drop(s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\nshort")))).0.is_err());
        // One without an end is read no further than the limit.
        let (r, t) = ask(&server(|mut s| {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
            while s.write_all(&[b'x'; 65536]).is_ok() {}
        }));
        assert!(r.unwrap().body.len() <= 100_000 && t < Duration::from_secs(5));
        // Encryption is never given up for a fetch.
        assert!(get("http://127.0.0.1:1/x").is_err_and(|e| e.code() == E_INVALIDARG));
    }

    #[test]
    fn a_silent_server_is_left_after_a_while() {
        let (r, t) = ask(&server(|s| {
            std::thread::sleep(Duration::from_secs(40));
            drop(s);
        }));
        assert!(r.is_err() && t < Duration::from_secs(25), "{t:?}");
    }
}
