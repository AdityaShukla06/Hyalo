//! Playing a video into windows with Media Foundation, decoded and scaled on the graphics card.
//!
//! Only the wallpaper host process uses this: it is the one process with a hardware graphics device.
//! One `Player` per video; it decodes once and draws each new frame into every `Output` that shows it,
//! so the same video on two screens costs one decoder.
use smooth_core::video::{place, Fit};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

pub struct Device {
    pub d3d: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    /// False when only the software device was there: decoding then runs on the processor.
    pub hardware: bool,
}

/// Start COM and Media Foundation on this thread.
pub fn start() -> Result<()> {
    // SAFETY: called once on the thread that plays.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)
    }
}

pub fn stop() {
    // SAFETY: after every player of this thread is dropped.
    unsafe {
        let _ = MFShutdown();
    }
}

impl Device {
    pub fn new() -> Result<Device> {
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let mut last = Error::empty();
        for (kind, hardware) in [(D3D_DRIVER_TYPE_HARDWARE, true), (D3D_DRIVER_TYPE_WARP, false)] {
            let (mut d3d, mut ctx) = (None, None);
            // SAFETY: out-pointers live across the call.
            let r = unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, Some(&mut ctx)) };
            match r {
                Ok(()) => {
                    let (d3d, ctx): (ID3D11Device, ID3D11DeviceContext) = (d3d.unwrap(), ctx.unwrap());
                    // SAFETY: Media Foundation uses the device from its own threads, which needs this switched on.
                    unsafe {
                        let _ = d3d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
                        let mut token = 0;
                        let mut manager = None;
                        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
                        let manager = manager.unwrap();
                        manager.ResetDevice(&d3d, token)?;
                        return Ok(Device { d3d, ctx, manager, hardware });
                    }
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// The graphics card's own memory in use by this process, in bytes.
    pub fn video_memory(&self) -> u64 {
        // SAFETY: plain queries on our own device.
        unsafe {
            let Ok(a) = self.d3d.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()).and_then(|a| a.cast::<IDXGIAdapter3>()) else {
                return 0;
            };
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            let mut sum = 0;
            for group in [DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL] {
                if a.QueryVideoMemoryInfo(0, group, &mut info).is_ok() {
                    sum += info.CurrentUsage;
                }
            }
            sum
        }
    }
}

/// A window that shows a video.
pub struct Output {
    pub hwnd: isize,
    swap: IDXGISwapChain1,
    pub size: (u32, u32),
    pub fit: Fit,
    /// Shown through DirectComposition instead of a blt present; kept alive with the output.
    _comp: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
}

impl Output {
    /// `composed`: the window was made with `WS_EX_NOREDIRECTIONBITMAP`, and the video goes to it through
    /// DirectComposition with a flip-model swap chain. Otherwise a blt-model swap chain presents into the window.
    pub fn new(dev: &Device, hwnd: isize, size: (u32, u32), fit: Fit, composed: bool) -> Result<Output> {
        let h = crate::util::hwnd(hwnd);
        // SAFETY: the window is ours and lives longer than the swap chain (the host drops outputs first).
        unsafe {
            let factory: IDXGIFactory2 = dev.d3d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            if composed {
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0.max(1),
                    Height: size.1.max(1),
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                };
                let swap = factory.CreateSwapChainForComposition(&dev.d3d, &desc, None)?;
                let comp: IDCompositionDevice = DCompositionCreateDevice(&dev.d3d.cast::<IDXGIDevice>()?)?;
                let target = comp.CreateTargetForHwnd(h, true)?;
                let visual = comp.CreateVisual()?;
                visual.SetContent(&swap)?;
                target.SetRoot(&visual)?;
                comp.Commit()?;
                return Ok(Output { hwnd, swap, size, fit, _comp: Some((comp, target, visual)) });
            }
            // Blt model, as Microsoft asks of a layered child window below the desktop icons.
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0.max(1),
                Height: size.1.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 1,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForHwnd(&dev.d3d, h, &desc, None, None)?;
            let _ = factory.MakeWindowAssociation(h, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            Ok(Output { hwnd, swap, size, fit, _comp: None })
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        self.size = size;
        // SAFETY: no reference to a buffer is held between frames.
        unsafe { self.swap.ResizeBuffers(0, size.0.max(1), size.1.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) }
    }

    /// Fill with one colour, for before the first frame.
    pub fn clear(&self, dev: &Device, rgb: [f32; 3]) -> Result<()> {
        // SAFETY: the back buffer is used only within this call.
        unsafe {
            let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            let mut rtv = None;
            dev.d3d.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
            dev.ctx.ClearRenderTargetView(rtv.as_ref().unwrap(), &[rgb[0], rgb[1], rgb[2], 1.0]);
            self.swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    /// Wait for the next refresh of the screen this output is on.
    pub fn wait(&self) -> bool {
        // SAFETY: plain call on our swap chain.
        unsafe { self.swap.GetContainingOutput().and_then(|o| o.WaitForVBlank()).is_ok() }
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<Mutex<Vec<i32>>>);
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        if let Ok(mut v) = self.0.lock() {
            v.push(event as i32);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The size is known.
    Ready,
    /// The file cannot be played: no decoder, or it is broken.
    Failed,
    Other,
}

pub struct Player {
    engine: IMFMediaEngine,
    events: Arc<Mutex<Vec<i32>>>,
    last: Option<i64>,
    pub size: (u32, u32),
}

impl Player {
    pub fn open(dev: &Device, path: &str) -> Result<Player> {
        let events = Arc::new(Mutex::new(Vec::new()));
        let notify: IMFMediaEngineNotify = Notify(events.clone()).into();
        // SAFETY: COM calls with arguments that live across each call.
        unsafe {
            let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 3)?;
            let attrs = attrs.unwrap();
            attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &dev.manager)?;
            attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attrs.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            // Never a sound, and no audio device opened for it.
            let engine = factory.CreateInstance(MF_MEDIA_ENGINE_FORCEMUTE.0 as u32, &attrs)?;
            engine.SetMuted(true)?;
            engine.SetLoop(true)?;
            engine.SetAutoPlay(false)?;
            engine.SetSource(&BSTR::from(path))?;
            Ok(Player { engine, events, last: None, size: (0, 0) })
        }
    }

    /// What happened since the last call.
    pub fn events(&mut self) -> Vec<Event> {
        let raw: Vec<i32> = self.events.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        raw.into_iter()
            .map(|e| match MF_MEDIA_ENGINE_EVENT(e) {
                MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                    let (mut w, mut h) = (0, 0);
                    // SAFETY: plain query.
                    unsafe {
                        let _ = self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h));
                    }
                    self.size = (w, h);
                    Event::Ready
                }
                MF_MEDIA_ENGINE_EVENT_ERROR => Event::Failed,
                _ => Event::Other,
            })
            .collect()
    }

    pub fn play(&self) {
        // SAFETY: plain call.
        unsafe {
            let _ = self.engine.Play();
        }
    }
    pub fn pause(&self) {
        // SAFETY: plain call.
        unsafe {
            let _ = self.engine.Pause();
        }
    }

    /// Whether a new frame is due; call once per screen refresh.
    pub fn tick(&mut self) -> bool {
        // SAFETY: plain call; S_FALSE (no new frame) comes back as Ok with the old time.
        match unsafe { self.engine.OnVideoStreamTick() } {
            Ok(t) if self.last != Some(t) => {
                self.last = Some(t);
                true
            }
            _ => false,
        }
    }

    /// Draw the current frame into `out` and show it.
    pub fn draw(&self, out: &Output) -> Result<()> {
        let p = place(out.fit, self.size, out.size);
        let src = MFVideoNormalizedRect { left: p.src[0], top: p.src[1], right: p.src[2], bottom: p.src[3] };
        let dst = RECT { left: p.dst[0], top: p.dst[1], right: p.dst[0] + p.dst[2], bottom: p.dst[1] + p.dst[3] };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the back buffer is used only within this call.
        unsafe {
            let back: ID3D11Texture2D = out.swap.GetBuffer(0)?;
            self.engine.TransferVideoFrame(&back, Some(&src), &dst, Some(&black))?;
            out.swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: shutting down is required before the last reference goes, or its threads linger.
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}
