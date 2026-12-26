//! The microphone key (I25): mute the default microphone for every app, the same switch Windows shows in
//! its sound settings, and hear when anything else changes it or another microphone becomes the default.
//!
//! Only the endpoint's volume control is touched. No sound is ever opened, so nothing here can switch a
//! microphone on, and a mute outlives the program: Windows keeps it.
use crate::util::take;
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use windows::core::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// The default microphone as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mic {
    /// There is a microphone at all.
    pub present: bool,
    pub muted: bool,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Look again: something changed.
    Refresh,
    /// Mute or unmute; `all` does it to every microphone.
    Toggle {
        all: bool,
    },
    Stop,
}

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener(Sender<Cmd>);
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eCapture {
            let _ = self.0.send(Cmd::Refresh);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn name(d: &IMMDevice) -> String {
    // SAFETY: reads one property of a device we hold.
    unsafe {
        let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
        d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&key)).map(|v| v.to_string()).unwrap_or_default()
    }
}

/// Every active microphone's volume control.
fn all_controls(e: &IMMDeviceEnumerator) -> Vec<IAudioEndpointVolume> {
    // SAFETY: walks the active capture endpoints and asks each for its volume control; nothing is opened for sound.
    unsafe {
        let Ok(c) = e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) else { return vec![] };
        let n = c.GetCount().unwrap_or(0);
        (0..n).filter_map(|i| c.Item(i).ok()).filter_map(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()).collect()
    }
}

/// Watch the default microphone until `Stop`; the state is posted at the start and whenever it changes.
pub fn start(post: Post<Mic>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("mic", move || {
        // SAFETY: COM was set up for this thread by `util::thread`; the callbacks are ours and unregistered before
        // the thread ends; every pointer passed is null or ours.
        unsafe {
            let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
            let on_volume: IAudioEndpointVolumeCallback = Listener(own.clone()).into();
            let on_device: IMMNotificationClient = Listener(own.clone()).into();
            let _ = e.RegisterEndpointNotificationCallback(&on_device);
            let mut open: Option<(IAudioEndpointVolume, String, String)> = None;
            let mut last: Option<Mic> = None;
            let mut next = Cmd::Refresh;
            loop {
                let current = e.GetDefaultAudioEndpoint(eCapture, eConsole).ok();
                let id = current.as_ref().and_then(|d| d.GetId().ok()).map(take).unwrap_or_default();
                if open.as_ref().map_or("", |o| o.1.as_str()) != id {
                    if let Some(o) = open.take() {
                        let _ = o.0.UnregisterControlChangeNotify(&on_volume);
                    }
                    if let Some(d) = &current {
                        if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                            let _ = v.RegisterControlChangeNotify(&on_volume);
                            open = Some((v, id.clone(), name(d)));
                        }
                    }
                }
                if let (Cmd::Toggle { all }, Some((v, ..))) = (&next, &open) {
                    let to = !v.GetMute().is_ok_and(|m| m.as_bool());
                    if *all {
                        for c in all_controls(&e) {
                            let _ = c.SetMute(to, std::ptr::null());
                        }
                    }
                    let _ = v.SetMute(to, std::ptr::null());
                }
                let now = match &open {
                    Some((v, _, n)) => Mic { present: true, muted: v.GetMute().is_ok_and(|m| m.as_bool()), name: n.clone() },
                    None => Mic::default(),
                };
                if last.as_ref() != Some(&now) {
                    last = Some(now.clone());
                    post(now);
                }
                next = match rx.recv() {
                    Ok(Cmd::Stop) | Err(_) => break,
                    Ok(c) => c,
                };
                // Windows reports one change several times.
                while next == Cmd::Refresh {
                    match rx.try_recv() {
                        Ok(c) => next = c,
                        Err(_) => break,
                    }
                }
                if next == Cmd::Stop {
                    break;
                }
            }
            if let Some(o) = open.take() {
                let _ = o.0.UnregisterControlChangeNotify(&on_volume);
            }
            let _ = e.UnregisterEndpointNotificationCallback(&on_device);
        }
    });
    tx
}
