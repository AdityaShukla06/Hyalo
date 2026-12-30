//! What our own processes use: memory, processor and graphics. Read only while the resource page is open, or for a
//! measurement.
use crate::util::{process_path, text};
use std::collections::HashMap;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub pid: u32,
    /// Private working set in bytes: what Task Manager calls Memory.
    pub memory: u64,
    /// Private bytes: what it asked for, in memory or not. Windows never takes this away.
    pub asked: u64,
    /// Processor time in milliseconds since the last look, and how long ago that was, in milliseconds.
    pub cpu_ms: f64,
    pub over_ms: f64,
    /// The busiest engine of the graphics card, 0 to 100, as Task Manager counts it.
    pub gpu: f32,
}
impl Usage {
    /// Share of one processor core, in percent.
    pub fn core(&self) -> f32 {
        if self.over_ms > 0.0 {
            (self.cpu_ms / self.over_ms * 100.0) as f32
        } else {
            0.0
        }
    }
}

/// Keeps what is needed to compare one look with the next.
pub struct Meter {
    /// Performance query and its counter; `None` on a PC without graphics counters.
    gpu: Option<(PDH_HQUERY, PDH_HCOUNTER)>,
    last: HashMap<u32, (u64, Instant)>,
}
impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}
impl Meter {
    pub fn new() -> Meter {
        // SAFETY: plain calls that fill the two handles; the query is closed when the meter goes.
        let gpu = unsafe {
            let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                None
            } else if PdhAddEnglishCounterW(q, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut c) != 0 {
                PdhCloseQuery(q);
                None
            } else {
                Some((q, c))
            }
        };
        Meter { gpu, last: HashMap::new() }
    }
    /// How these processes stand now. The first look at one has no processor time yet; one that is gone is left out.
    pub fn read(&mut self, pids: &[u32]) -> Vec<Usage> {
        let gpu = self.engines(pids);
        let mut out = vec![];
        for &pid in pids {
            let Some((memory, cpu, asked)) = process(pid) else { continue };
            let now = Instant::now();
            let (cpu_ms, over_ms) = self.last.get(&pid).map_or((0.0, 0.0), |(was, at)| (cpu.saturating_sub(*was) as f64 / 1e4, (now - *at).as_secs_f64() * 1000.0));
            self.last.insert(pid, (cpu, now));
            out.push(Usage { pid, memory, asked, cpu_ms, over_ms, gpu: gpu.get(&pid).copied().unwrap_or(0.0) });
        }
        self.last.retain(|p, _| pids.contains(p));
        out
    }
    /// The busiest engine of each process since the last look.
    fn engines(&self, pids: &[u32]) -> HashMap<u32, f32> {
        let mut out: HashMap<u32, f32> = HashMap::new();
        let Some((q, c)) = self.gpu else { return out };
        // SAFETY: the buffer is as large as Windows asked for and aligned for its items; the names it points to lie
        // inside it and are read before it goes.
        unsafe {
            if PdhCollectQueryData(q) != 0 {
                return out;
            }
            let (mut size, mut n) = (0u32, 0u32);
            // The first look has nothing to compare with and fails here.
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None);
            if size == 0 {
                return out;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(items)) != 0 {
                return out;
            }
            for i in std::slice::from_raw_parts(items, n as usize) {
                let name = i.szName.to_string().unwrap_or_default();
                let Some(pid) = name.strip_prefix("pid_").and_then(|s| s.split('_').next()?.parse::<u32>().ok()) else { continue };
                if pids.contains(&pid) && i.FmtValue.CStatus == 0 {
                    let v = i.FmtValue.Anonymous.doubleValue as f32;
                    let o = out.entry(pid).or_default();
                    *o = o.max(v);
                }
            }
        }
        out
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        if let Some((q, _)) = self.gpu {
            // SAFETY: opened by us and used by nobody else.
            unsafe { PdhCloseQuery(q) };
        }
    }
}

/// Private working set in bytes, processor time in units of 100 ns, private bytes.
fn process(pid: u32) -> Option<(u64, u64, u64)> {
    // SAFETY: the handle is closed here; the structures are plain and as long as Windows is told.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let ok = GetProcessMemoryInfo(p, &mut m as *mut _ as _, m.cb).is_ok();
        let (mut a, mut b, mut k, mut u) = Default::default();
        let times = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u).is_ok();
        let _ = CloseHandle(p);
        let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        (ok && times).then(|| (m.PrivateWorkingSetSize as u64, t(k) + t(u), m.PrivateUsage as u64))
    }
}

/// Every running process of this very program file, with the process that started it.
pub fn family() -> Vec<(u32, u32)> {
    let Some(me) = process_path(std::process::id()) else { return vec![] };
    let file = me.rsplit('\\').next().unwrap_or_default().to_lowercase();
    let mut out = vec![];
    // SAFETY: the snapshot is closed here; the entry is plain and knows its size.
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            if text(&e.szExeFile).to_lowercase() == file && process_path(e.th32ProcessID).is_some_and(|p| p.eq_ignore_ascii_case(&me)) {
                out.push((e.th32ProcessID, e.th32ParentProcessID));
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

/// Memory of its own and memory it may borrow of the best real graphics card; `None` when Windows draws with the
/// processor. Loads no driver.
pub fn graphics() -> Option<(u64, u64)> {
    // SAFETY: plain calls on an object that lives as long as this function.
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..)
            .map_while(|i| f.EnumAdapters1(i).ok())
            .filter_map(|a| a.GetDesc1().ok())
            .filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .map(|d| (d.DedicatedVideoMemory as u64, d.SharedSystemMemory as u64))
            .max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn our_own_process_is_measured() {
        let me = std::process::id();
        let mut m = Meter::new();
        let a = m.read(&[me, 0xFFFF_FFF0]);
        assert_eq!(a.len(), 1, "a process that is not there is left out");
        assert!(a[0].memory > 100_000 && a[0].cpu_ms == 0.0);
        let t = Instant::now();
        while t.elapsed().as_millis() < 120 {
            std::hint::black_box(t.elapsed());
        }
        let b = m.read(&[me]);
        assert!(b[0].cpu_ms > 50.0 && b[0].core() > 20.0, "{b:?}");
        assert!(family().iter().any(|(p, _)| *p == me));
    }
}
