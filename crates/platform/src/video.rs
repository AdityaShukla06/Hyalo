//! Playing a video into windows with Media Foundation, decoded and scaled on the graphics card.
//!
//! Only the wallpaper host process uses this: it is the one process with a hardware graphics device.
//! One `Player` per video; it decodes once and draws each new frame into every `Output` that shows it,
//! so the same video on two screens costs one decoder.
use crate::image::Pixels;
use smooth_core::video::{place, Fit};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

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

/// The colour step: Direct2D's colour matrix effect, made the first time colours are changed.
struct Colourer {
    dc: ID2D1DeviceContext,
    effect: ID2D1Effect,
    /// Where the frame goes before the colours are changed, by size.
    scratch: Option<((u32, u32), ID3D11Texture2D, ID2D1Bitmap1)>,
}

pub struct Device {
    pub d3d: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    /// False when only the software device was there: decoding then runs on the processor.
    pub hardware: bool,
    colourer: RefCell<Option<Colourer>>,
}

fn texture(d3d: &ID3D11Device, size: (u32, u32), staging: bool) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0.max(1),
        Height: size.1.max(1),
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: if staging { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
        BindFlags: if staging { 0 } else { (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32 },
        CPUAccessFlags: if staging { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
        MiscFlags: 0,
    };
    let mut t = None;
    // SAFETY: the description lives across the call.
    unsafe { d3d.CreateTexture2D(&desc, None, Some(&mut t))? };
    Ok(t.unwrap())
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
                        return Ok(Device { d3d, ctx, manager, hardware, colourer: RefCell::new(None) });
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

    /// The name of the graphics card the device is on.
    pub fn adapter(&self) -> String {
        // SAFETY: plain queries on our own device.
        unsafe { self.d3d.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()).and_then(|a| a.GetDesc()).map(|d| crate::util::text(&d.Description)).unwrap_or_default() }
    }

    /// Whether the graphics card decodes this codec itself (a name from `codec`).
    pub fn decodes(&self, codec: &str) -> bool {
        let want = match codec {
            "H.264" => D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
            "HEVC" => D3D11_DECODER_PROFILE_HEVC_VLD_MAIN,
            "VP9" => D3D11_DECODER_PROFILE_VP9_VLD_PROFILE0,
            "AV1" => D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0,
            "WMV" => D3D11_DECODER_PROFILE_VC1_D2010,
            "MPEG-2" => D3D11_DECODER_PROFILE_MPEG2_VLD,
            "MPEG-4" => D3D11_DECODER_PROFILE_MPEG4PT2_VLD_SIMPLE,
            _ => return false,
        };
        // SAFETY: plain queries on our own device.
        unsafe {
            let Ok(v) = self.d3d.cast::<ID3D11VideoDevice>() else { return false };
            (0..v.GetVideoDecoderProfileCount()).any(|i| v.GetVideoDecoderProfile(i).is_ok_and(|g| g == want))
        }
    }

    /// The graphics card went away: its driver was updated or restarted, or the card was changed. Nothing made on it
    /// works any more.
    pub fn lost(&self) -> bool {
        // SAFETY: a plain query on our own device.
        unsafe { self.d3d.GetDeviceRemovedReason() }.is_err()
    }

    /// Drop what only the colour step needs.
    pub fn plain_colours(&self) {
        self.colourer.borrow_mut().take();
    }

    /// Copy `src` (a frame at `size`) into `dst` through the colour matrix.
    fn colour(&self, src_size: (u32, u32), dst: &IDXGISurface, matrix: &[f32; 20], fill: impl FnOnce(&ID3D11Texture2D) -> Result<()>) -> Result<()> {
        let mut c = self.colourer.borrow_mut();
        // SAFETY: Direct2D on our own device; every bitmap is used only within this call or kept with its texture.
        unsafe {
            if c.is_none() {
                let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let dev = factory.CreateDevice(&self.d3d.cast::<IDXGIDevice>()?)?;
                let dc = dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                let effect = dc.CreateEffect(&CLSID_D2D1ColorMatrix)?;
                effect.SetValue(D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT.0 as u32, D2D1_PROPERTY_TYPE_BOOL, &1u32.to_le_bytes())?;
                *c = Some(Colourer { dc, effect, scratch: None });
            }
            let c = c.as_mut().unwrap();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            if c.scratch.as_ref().is_none_or(|(s, _, _)| *s != src_size) {
                let t = texture(&self.d3d, src_size, false)?;
                let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                let b = c.dc.CreateBitmapFromDxgiSurface(&t.cast::<IDXGISurface>()?, Some(&props))?;
                c.scratch = Some((src_size, t, b));
            }
            let (_, tex, bmp) = c.scratch.as_ref().unwrap();
            fill(tex)?;
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
            let target = c.dc.CreateBitmapFromDxgiSurface(dst, Some(&props))?;
            let bytes: Vec<u8> = matrix.iter().flat_map(|f| f.to_le_bytes()).collect();
            c.effect.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &bytes)?;
            c.effect.SetInput(0, bmp, true);
            c.dc.SetTarget(&target);
            c.dc.BeginDraw();
            c.dc.DrawImage(&c.effect.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            let r = c.dc.EndDraw(None, None);
            c.dc.SetTarget(None);
            r
        }
    }
}

/// A window that shows a video.
pub struct Output {
    pub hwnd: isize,
    swap: IDXGISwapChain1,
    pub size: (u32, u32),
    pub fit: Fit,
    /// Shown through DirectComposition instead of a blt present. The visual is put in only after the first
    /// frame, so that nothing flashes before it.
    comp: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    shown: bool,
}

impl Output {
    /// `composed`: the window was made with `WS_EX_NOREDIRECTIONBITMAP`, and the video goes to it through
    /// DirectComposition with a flip-model swap chain. Otherwise a blt-model swap chain presents into the window.
    pub fn new(dev: &Device, hwnd: isize, size: (u32, u32), fit: Fit, composed: bool) -> Result<Output> {
        let h = crate::util::hwnd(hwnd);
        // SAFETY: the window is ours and lives longer than the swap chain (the host drops outputs first).
        unsafe {
            let factory: IDXGIFactory2 = dev.d3d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let mut desc = DXGI_SWAP_CHAIN_DESC1 {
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
            if composed {
                desc.BufferCount = 2;
                desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
                desc.AlphaMode = DXGI_ALPHA_MODE_IGNORE;
                let swap = factory.CreateSwapChainForComposition(&dev.d3d, &desc, None)?;
                let comp: IDCompositionDevice = DCompositionCreateDevice(&dev.d3d.cast::<IDXGIDevice>()?)?;
                let target = comp.CreateTargetForHwnd(h, true)?;
                let visual = comp.CreateVisual()?;
                visual.SetContent(&swap)?;
                return Ok(Output { hwnd, swap, size, fit, comp: Some((comp, target, visual)), shown: false });
            }
            let swap = factory.CreateSwapChainForHwnd(&dev.d3d, h, &desc, None, None)?;
            let _ = factory.MakeWindowAssociation(h, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            Ok(Output { hwnd, swap, size, fit, comp: None, shown: false })
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        if size == self.size {
            return Ok(());
        }
        self.size = size;
        // SAFETY: no reference to a buffer is held between frames.
        unsafe { self.swap.ResizeBuffers(0, size.0.max(1), size.1.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) }
    }

    /// Whether a frame has been shown yet.
    pub fn shown(&self) -> bool {
        self.shown
    }

    fn present(&mut self) -> Result<()> {
        // SAFETY: plain calls on our own swap chain and composition objects.
        unsafe {
            self.swap.Present(0, DXGI_PRESENT(0)).ok()?;
            if !self.shown {
                self.shown = true;
                if let Some((dev, target, visual)) = &self.comp {
                    target.SetRoot(visual)?;
                    dev.Commit()?;
                }
            }
        }
        Ok(())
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
    /// A seek has ended.
    Seeked,
    Other,
}

pub struct Player {
    engine: IMFMediaEngine,
    events: Arc<Mutex<Vec<i32>>>,
    last: Option<i64>,
    pub size: (u32, u32),
    pub playing: bool,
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
            Ok(Player { engine, events, last: None, size: (0, 0), playing: false })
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
                MF_MEDIA_ENGINE_EVENT_SEEKED => Event::Seeked,
                _ => Event::Other,
            })
            .collect()
    }

    pub fn play(&mut self) {
        if !self.playing {
            self.playing = true;
            // SAFETY: plain call.
            unsafe {
                let _ = self.engine.Play();
            }
        }
    }
    pub fn pause(&mut self) {
        if self.playing {
            self.playing = false;
            // SAFETY: plain call.
            unsafe {
                let _ = self.engine.Pause();
            }
        }
    }
    /// Where it is, in seconds.
    pub fn position(&self) -> f64 {
        // SAFETY: plain query.
        unsafe { self.engine.GetCurrentTime() }
    }
    pub fn seek(&self, to: f64) {
        // SAFETY: plain call.
        unsafe {
            let _ = self.engine.SetCurrentTime(to);
        }
    }
    pub fn duration(&self) -> f64 {
        // SAFETY: plain query.
        unsafe { self.engine.GetDuration() }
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
    /// Whether any frame has arrived yet.
    pub fn has_frame(&self) -> bool {
        self.last.is_some()
    }

    fn transfer(&self, to: &ID3D11Texture2D, fit: Fit, size: (u32, u32)) -> Result<()> {
        let p = place(fit, self.size, size);
        let src = MFVideoNormalizedRect { left: p.src[0], top: p.src[1], right: p.src[2], bottom: p.src[3] };
        let dst = RECT { left: p.dst[0], top: p.dst[1], right: p.dst[0] + p.dst[2], bottom: p.dst[1] + p.dst[3] };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the texture is ours and used only within this call.
        unsafe { self.engine.TransferVideoFrame(to, Some(&src), &dst, Some(&black)) }
    }

    /// Draw the current frame into `out` and show it. `colours`: a matrix from `Colours::matrix`, or `None` as made.
    pub fn draw(&self, dev: &Device, out: &mut Output, colours: Option<&[f32; 20]>) -> Result<()> {
        // SAFETY: the back buffer is used only within this call.
        unsafe {
            let back: ID3D11Texture2D = out.swap.GetBuffer(0)?;
            match colours {
                None => self.transfer(&back, out.fit, out.size)?,
                Some(m) => dev.colour(out.size, &back.cast()?, m, |t| self.transfer(t, out.fit, out.size))?,
            }
        }
        out.present()
    }

    /// The current frame at `size`, fitted and coloured, read back for a picture.
    pub fn frame(&self, dev: &Device, size: (u32, u32), fit: Fit, colours: Option<&[f32; 20]>) -> Result<Pixels> {
        let target = texture(&dev.d3d, size, false)?;
        match colours {
            None => self.transfer(&target, fit, size)?,
            Some(m) => dev.colour(size, &target.cast()?, m, |t| self.transfer(t, fit, size))?,
        }
        let staging = texture(&dev.d3d, size, true)?;
        // SAFETY: the mapped memory is read only while mapped; rows are copied by the pitch Windows gives.
        unsafe {
            dev.ctx.CopyResource(&staging, &target);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            dev.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut bgra = Vec::with_capacity((size.0 * size.1 * 4) as usize);
            for y in 0..size.1 {
                let row = std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (size.0 * 4) as usize);
                bgra.extend_from_slice(row);
            }
            dev.ctx.Unmap(&staging, 0);
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            Ok(Pixels { w: size.0, h: size.1, bgra })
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

/// What Windows can do with a video file, asked without playing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Codec {
    /// Such as "H.264", "HEVC", "VP9", "AV1"; empty if the file could not be read.
    pub name: String,
    /// A decoder is installed. Whether it runs on the graphics card is `Device::decodes`.
    pub decoder: bool,
}

pub fn codec(path: &str) -> Codec {
    // SAFETY: Media Foundation calls with arguments that live across each call; COM memory is freed below.
    unsafe {
        let Ok(reader) = MFCreateSourceReaderFromURL(&HSTRING::from(path), None) else {
            return Codec::default();
        };
        // MF_SOURCE_READER_FIRST_VIDEO_STREAM
        let Ok(t) = reader.GetNativeMediaType(0xFFFF_FFFC, 0) else {
            return Codec::default();
        };
        let Ok(sub) = t.GetGUID(&MF_MT_SUBTYPE) else {
            return Codec::default();
        };
        let name = match sub {
            s if s == MFVideoFormat_H264 => "H.264",
            s if s == MFVideoFormat_HEVC => "HEVC",
            s if s == MFVideoFormat_VP90 => "VP9",
            s if s == MFVideoFormat_AV1 => "AV1",
            s if s == MFVideoFormat_WMV3 || s == MFVideoFormat_WVC1 || s == MFVideoFormat_WMV2 || s == MFVideoFormat_WMV1 => "WMV",
            s if s == MFVideoFormat_MP4V || s == MFVideoFormat_M4S2 => "MPEG-4",
            s if s == MFVideoFormat_MPEG2 => "MPEG-2",
            s if s == MFVideoFormat_MJPG => "Motion JPEG",
            _ => "video",
        }
        .to_string();
        let find = |flags: MFT_ENUM_FLAG| {
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: sub };
            let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut n = 0u32;
            let ok = MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags | MFT_ENUM_FLAG_SORTANDFILTER, Some(&input), None, &mut list, &mut n).is_ok();
            if !list.is_null() {
                for i in 0..n as usize {
                    drop(std::ptr::read(list.add(i)));
                }
                CoTaskMemFree(Some(list as _));
            }
            ok && n > 0
        };
        let decoder = find(MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_HARDWARE);
        Codec { name, decoder }
    }
}

/// A clear sentence for a file Windows cannot play, in English (the shell translates it).
pub fn why_not(c: &Codec) -> String {
    match c.name.as_str() {
        "" => "Windows cannot read this file. It may be damaged or in a format Windows does not know.".into(),
        "HEVC" => "This video is HEVC. Windows plays it with the HEVC Video Extensions from the Microsoft Store.".into(),
        "VP9" => "This video is VP9. Windows plays it with the VP9 Video Extensions from the Microsoft Store.".into(),
        "AV1" => "This video is AV1. Windows plays it with the AV1 Video Extension from the Microsoft Store.".into(),
        n => format!("Windows has no decoder for this video ({n})."),
    }
}

/// Wait for the compositor's next frame, or until `wake` is set, or `ms` milliseconds. `true` if `wake` was set.
pub fn wait_frame(wake: Option<HANDLE>, ms: u32) -> bool {
    let handles: Vec<HANDLE> = wake.into_iter().collect();
    // SAFETY: the handles live across the call.
    let r = unsafe { DCompositionWaitForCompositorClock(if handles.is_empty() { None } else { Some(&handles) }, ms) };
    !handles.is_empty() && r == WAIT_OBJECT_0.0
}
