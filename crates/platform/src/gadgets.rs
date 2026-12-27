//! What the widgets ask of Windows: the rules of a time zone, a ping, the details of each screen, and whether a
//! window is the desktop itself.
use smooth_core::zones::{Change, Rule};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn change(t: &windows::Win32::Foundation::SYSTEMTIME) -> Option<Change> {
    (t.wMonth != 0).then(|| Change {
        year: t.wYear as i32,
        month: t.wMonth as u8,
        week: t.wDay as u8,
        weekday: t.wDayOfWeek as u8,
        day: t.wDay as u8,
        secs: t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64,
    })
}

/// The rule of the time zone with this Windows id (such as `Tokyo Standard Time`) for one year.
pub fn zone(id: &str, year: i32) -> Option<Rule> {
    let mut i = 0;
    loop {
        let mut d = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: `d` is a local of the right type; Windows fills it or says there are no more.
        let r = unsafe { EnumDynamicTimeZoneInformation(i, &mut d) };
        if r != 0 {
            return None;
        }
        i += 1;
        if crate::util::text(&d.TimeZoneKeyName) != id {
            continue;
        }
        let mut t = TIME_ZONE_INFORMATION::default();
        // SAFETY: both structures are locals that live across the call.
        unsafe { GetTimeZoneInformationForYear(year.clamp(1601, 30827) as u16, Some(&d), &mut t).ok()? };
        return Some(Rule { bias: t.Bias as i64, std_bias: t.StandardBias as i64, dst_bias: t.DaylightBias as i64, to_std: change(&t.StandardDate), to_dst: change(&t.DaylightDate) });
    }
}

/// One echo to `host`: the time it took in milliseconds, or `None` when nothing came back within a second.
/// Blocks; call it from a worker thread.
pub fn ping(host: &str) -> Option<f32> {
    use std::net::ToSocketAddrs;
    let addr = (host.trim(), 0).to_socket_addrs().ok()?.find_map(|a| match a {
        std::net::SocketAddr::V4(v) => Some(*v.ip()),
        _ => None,
    })?;
    // SAFETY: the handle is closed below; the buffers are locals whose sizes are passed with them.
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let data = [0x48u8; 32];
        let mut reply = vec![0u8; size_of::<ICMP_ECHO_REPLY>() + data.len() + 8];
        let n = IcmpSendEcho(h, u32::from_ne_bytes(addr.octets()), data.as_ptr() as _, data.len() as u16, None, reply.as_mut_ptr() as _, reply.len() as u32, 1000);
        let _ = IcmpCloseHandle(h);
        if n == 0 {
            return None;
        }
        let r = std::ptr::read_unaligned(reply.as_ptr() as *const ICMP_ECHO_REPLY);
        (r.Status == 0).then_some(r.RoundTripTime as f32)
    }
}

/// One screen as the screens widget shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Display {
    /// What the screen calls itself, such as `DELL U2720Q`; empty when it does not say.
    pub name: String,
    /// `\\.\DISPLAY1`
    pub device: String,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub hz: f32,
    pub primary: bool,
}

/// Every screen in use.
pub fn displays() -> Vec<Display> {
    let mut out: Vec<Display> = crate::util::monitors().into_iter().map(|m| Display { device: m.name, w: m.w, h: m.h, scale: m.scale, primary: m.primary, ..Default::default() }).collect();
    // SAFETY: the buffers are sized by Windows first and live across the calls; each header names its own size.
    unsafe {
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().is_err() {
            return out;
        }
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).ok().is_err() {
            return out;
        }
        paths.truncate(np as usize);
        for p in &paths {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            s.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            s.header.adapterId = p.sourceInfo.adapterId;
            s.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut s.header) != 0 {
                continue;
            }
            let device = crate::util::text(&s.viewGdiDeviceName);
            let Some(d) = out.iter_mut().find(|d| d.device == device) else { continue };
            let r = p.targetInfo.refreshRate;
            if r.Denominator != 0 {
                d.hz = r.Numerator as f32 / r.Denominator as f32;
            }
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            t.header.adapterId = p.targetInfo.adapterId;
            t.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
                d.name = crate::util::text(&t.monitorFriendlyDeviceName);
            }
        }
    }
    out
}

/// Why the position of this PC could not be had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPlace {
    /// Location is switched off in Windows, or not allowed for desktop apps.
    Denied,
    /// Windows could not tell, or took too long.
    Unknown,
}

/// Where this PC is, by Windows' own location service: latitude and longitude. Asks Windows for permission the first
/// time. Blocks for up to a few seconds; call it from a worker thread.
pub fn locate() -> std::result::Result<(f64, f64), NoPlace> {
    use windows::Devices::Geolocation::*;
    let access = Geolocator::RequestAccessAsync().and_then(|a| a.join()).map_err(|_| NoPlace::Unknown)?;
    if access != GeolocationAccessStatus::Allowed {
        return Err(NoPlace::Denied);
    }
    let g = Geolocator::new().map_err(|_| NoPlace::Unknown)?;
    // A town is all that is wanted: the coarse position Windows has at hand is enough.
    let _ = g.SetDesiredAccuracy(PositionAccuracy::Default);
    let p = g.GetGeopositionAsync().and_then(|a| a.join()).map_err(|_| NoPlace::Unknown)?;
    let b = p.Coordinate().and_then(|c| c.Point()).and_then(|pt| pt.Position()).map_err(|_| NoPlace::Unknown)?;
    if b.Latitude.is_finite() && b.Longitude.is_finite() && (b.Latitude != 0.0 || b.Longitude != 0.0) {
        Ok((b.Latitude, b.Longitude))
    } else {
        Err(NoPlace::Unknown)
    }
}

/// Is this window the desktop with its icons? Show desktop (Win+D) brings it to the front.
pub fn is_desktop(h: isize) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: reads the class name of a window into a local buffer of the size given.
    let n = unsafe { GetClassNameW(HWND(h as _), &mut name) };
    let class = String::from_utf16_lossy(&name[..n.max(0) as usize]);
    match class.as_str() {
        "Progman" => true,
        // Before Windows 11 24H2 the icons live in a WorkerW of their own.
        // SAFETY: looks for a child window by class; nothing is changed.
        "WorkerW" => unsafe { FindWindowExW(Some(HWND(h as _)), None, w!("SHELLDLL_DefView"), None).is_ok() },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_zone_and_screens_are_found() {
        let r = super::zone("UTC", 2026).expect("every Windows has UTC");
        assert_eq!((r.bias, r.offset(0)), (0, 0));
        let w = super::zone("Central European Standard Time", 2026).unwrap();
        assert_eq!(w.offset(smooth_core::date::Date::new(2026, 7, 1).at(0)), 7200);
        assert!(super::zone("Nowhere Standard Time", 2026).is_none());
        assert!(!super::displays().is_empty());
    }
}
