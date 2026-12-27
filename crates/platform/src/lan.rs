//! What the phone server (P8) asks of Windows: the address of the private network this PC is on, random
//! keys, free space, the mark a browser puts on downloads, and which ports this process listens on.
use std::net::Ipv4Addr;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::NetworkListManager::*;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::*;

/// Why there is no address to listen on.
#[derive(Clone, Debug, PartialEq)]
pub enum NoLan {
    /// Not connected to any network.
    Offline,
    /// Connected, but Windows calls the network public: its name.
    Public(String),
}

/// The IPv4 address of this PC on the network Windows calls private, and that network's name.
pub fn private_address() -> std::result::Result<(Ipv4Addr, String), NoLan> {
    let nets = connected();
    let addresses = adapters();
    let mut public = None;
    for (adapter, category, name) in &nets {
        let Some(ip) = addresses.iter().find(|a| a.0 == *adapter).map(|a| a.1) else { continue };
        if *category == NLM_NETWORK_CATEGORY_PRIVATE {
            return Ok((ip, name.clone()));
        }
        if *category == NLM_NETWORK_CATEGORY_PUBLIC {
            public.get_or_insert_with(|| name.clone());
        }
    }
    Err(public.map_or(NoLan::Offline, NoLan::Public))
}

/// Connected networks: the adapter, the category Windows gave the network, its name. Best ones first.
fn connected() -> Vec<(GUID, NLM_NETWORK_CATEGORY, String)> {
    let mut out = vec![];
    // SAFETY: COM objects used and released on this thread.
    unsafe {
        let _com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(m) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else { return out };
        let Ok(all) = m.GetNetworkConnections() else { return out };
        loop {
            let mut one = [None];
            let mut got = 0;
            if all.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(c) = one[0].take() else { break };
            if !c.IsConnected().is_ok_and(|b| b.as_bool()) {
                continue;
            }
            let (Ok(adapter), Ok(net)) = (c.GetAdapterId(), c.GetNetwork()) else { continue };
            let category = net.GetCategory().unwrap_or(NLM_NETWORK_CATEGORY_PUBLIC);
            let name = net.GetName().map(|b| b.to_string()).unwrap_or_default();
            out.push((adapter, category, name));
        }
    }
    out
}

/// Adapters that are up with an IPv4 address of their own (not a self-assigned 169.254 one), lowest metric first.
fn adapters() -> Vec<(GUID, Ipv4Addr)> {
    let mut v: Vec<(GUID, Ipv4Addr, u32)> = vec![];
    let mut size = 16 * 1024u32;
    for _ in 0..3 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        // SAFETY: the buffer is large enough as Windows says, aligned for the structures, and read only
        // while it lives; the lists are followed as Windows links them.
        unsafe {
            let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            let r = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, None, Some(first), &mut size);
            if r == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if r != 0 {
                return vec![];
            }
            let mut a = first;
            while !a.is_null() {
                let x = &*a;
                if x.OperStatus == windows::Win32::NetworkManagement::Ndis::IfOperStatusUp {
                    let name = x.AdapterName.to_string().unwrap_or_default();
                    let guid = GUID::try_from(name.trim_matches(['{', '}'])).ok();
                    let mut u = x.FirstUnicastAddress;
                    while !u.is_null() {
                        let s = (*u).Address.lpSockaddr;
                        if !s.is_null() && (*s).sa_family == AF_INET {
                            let sin = &*(s as *const SOCKADDR_IN);
                            let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr));
                            if let Some(g) = guid.filter(|_| !ip.is_link_local() && !ip.is_loopback() && !ip.is_unspecified()) {
                                v.push((g, ip, x.Ipv4Metric));
                            }
                        }
                        u = (*u).Next;
                    }
                }
                a = x.Next;
            }
            break;
        }
    }
    v.sort_by_key(|a| a.2);
    v.into_iter().map(|a| (a.0, a.1)).collect()
}

/// Random bytes from Windows' own generator.
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    // SAFETY: the buffer is ours and as long as said.
    let ok = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    assert!(ok, "Windows gave no random numbers");
    b
}

/// Bytes free for this user on the drive of `dir`.
pub fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    // SAFETY: a plain call with a path and one number out.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Mark a file as coming from another computer, as browsers do: Windows and Office then treat it with care.
pub fn mark_from_outside(file: &Path, from: &str) -> bool {
    let mut stream = file.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    // Zone 3 is the internet zone; a file from another device on the network is not trusted more.
    std::fs::write(stream, format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={from}\r\n")).is_ok()
}

/// TCP ports this process listens on, IPv4 and IPv6.
pub fn listening_ports() -> Vec<u16> {
    let me = std::process::id();
    let mut ports = vec![];
    for family in [AF_INET.0 as u32, 23] {
        let mut size = 0u32;
        // SAFETY: asked twice, first for the size; the buffer is read only within what Windows wrote.
        unsafe {
            let _ = GetExtendedTcpTable(None, &mut size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0);
            let mut buf = vec![0u64; size as usize / 8 + 64];
            size = (buf.len() * 8) as u32;
            if GetExtendedTcpTable(Some(buf.as_mut_ptr() as _), &mut size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
                continue;
            }
            let n = *(buf.as_ptr() as *const u32) as usize;
            // The rows follow the count, a DWORD.
            let base = (buf.as_ptr() as *const u8).add(4);
            for i in 0..n {
                let (pid, port) = if family == 23 {
                    let r = &*(base as *const MIB_TCP6ROW_OWNER_PID).add(i);
                    (r.dwOwningPid, r.dwLocalPort)
                } else {
                    let r = &*(base as *const MIB_TCPROW_OWNER_PID).add(i);
                    (r.dwOwningPid, r.dwLocalPort)
                };
                if pid == me {
                    ports.push(u16::from_be((port & 0xffff) as u16));
                }
            }
        }
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_random() {
        assert_ne!(random::<16>(), random::<16>());
    }
    #[test]
    fn a_listening_socket_is_seen_and_then_gone() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(listening_ports().contains(&port));
        drop(l);
        assert!(!listening_ports().contains(&port));
    }
    #[test]
    fn marked_files_say_where_they_came_from() {
        let f = std::env::temp_dir().join(format!("hyalo-mark-{}.txt", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        assert!(mark_from_outside(&f, "http://192.168.1.5:5000/"));
        let mut s = f.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(s).unwrap().contains("ZoneId=3"));
        let _ = std::fs::remove_file(&f);
        assert!(free_space(&std::env::temp_dir()).is_some_and(|n| n > 0));
    }
    #[test]
    fn the_network_is_asked_without_failing() {
        // Whatever this PC is connected to: an answer, never a crash.
        let _ = private_address();
    }
}
