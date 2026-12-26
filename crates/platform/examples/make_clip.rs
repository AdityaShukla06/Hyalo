//! Writes a test clip with Windows' own H.264 encoder, so that no video has to be shipped or downloaded.
//!
//! `cargo run -p smooth-platform --example make_clip -- out.mp4 [width height fps seconds]`
//!
//! The picture loops without a seam: a colour wheel that turns once, a bar that crosses once and a white
//! square in the corner on every frame, so that a black frame at the loop point is easy to see.

use windows::core::HSTRING;
use windows::Win32::Media::MediaFoundation::*;

fn main() -> windows::core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let out = a.get(1).cloned().unwrap_or_else(|| "clip.mp4".into());
    let n = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (w, h, fps, secs) = (n(2, 1920), n(3, 1080), n(4, 30), n(5, 10));
    let frames = fps * secs;
    // SAFETY: plain Media Foundation calls on this thread; every pointer passed lives until the call returns.
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(out.as_str()), None, &attrs)?;

        let size = ((w as u64) << 32) | h as u64;
        let rate = ((fps as u64) << 32) | 1;
        let o = MFCreateMediaType()?;
        o.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        o.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        o.SetUINT32(&MF_MT_AVG_BITRATE, 8_000_000)?;
        o.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        o.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
        o.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
        o.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        let stream = writer.AddStream(&o)?;

        let i = MFCreateMediaType()?;
        i.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        i.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        i.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        i.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
        i.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
        i.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
        i.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        writer.SetInputMediaType(stream, &i, None)?;
        writer.BeginWriting()?;

        let len = w * h * 4;
        let dur = 10_000_000i64 / fps as i64;
        for f in 0..frames {
            let buf = MFCreateMemoryBuffer(len)?;
            let mut p = std::ptr::null_mut();
            buf.Lock(&mut p, None, None)?;
            let px = std::slice::from_raw_parts_mut(p as *mut u32, (w * h) as usize);
            paint(px, w, h, f as f32 / frames as f32);
            buf.Unlock()?;
            buf.SetCurrentLength(len)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buf)?;
            s.SetSampleTime(f as i64 * dur)?;
            s.SetSampleDuration(dur)?;
            writer.WriteSample(stream, &s)?;
        }
        writer.Finalize()?;
        MFShutdown()?;
    }
    println!("{out}: {w}x{h}, {fps} fps, {secs} s");
    Ok(())
}

fn paint(px: &mut [u32], w: u32, h: u32, t: f32) {
    let tau = std::f32::consts::TAU;
    let bar = (t * w as f32) as u32;
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let a = (u + v * 0.5 + t) * tau;
            let c = |o: f32| ((a + o).sin() * 0.5 + 0.5) * 200.0 + 30.0;
            let (mut r, mut g, mut b) = (c(0.0), c(tau / 3.0), c(2.0 * tau / 3.0));
            if x.abs_diff(bar) < 24 {
                (r, g, b) = (250.0, 250.0, 250.0);
            }
            if x < 64 && y < 64 {
                (r, g, b) = (255.0, 255.0, 255.0);
            }
            px[(y * w + x) as usize] = 0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
        }
    }
}
