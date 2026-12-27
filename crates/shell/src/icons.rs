//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_core::icon_cache;
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";
/// A small picture of a file on the shelf, from Windows at the size it is shown; let go when the card closes.
pub const THUMB: &str = "thumb:";
/// Pixels of a thumbnail: a tile of 34 units at up to 2.5 times.
pub const THUMB_PX: i32 = 88;

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    // A picture of the clipboard history is opened in memory only.
    if let Some(p) = key.strip_prefix("preview:").or_else(|| key.strip_prefix(BIG)).filter(|p| smooth_core::vault::is_sealed(p)) {
        let b = smooth_core::vault::read(std::path::Path::new(p), &smooth_platform::secret::Dpapi)?;
        return image::decode(&b, if key.starts_with(BIG) { crate::jobs::BIG } else { 256 }).ok();
    }
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(THUMB) {
        return apps::preview(p, THUMB_PX);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    let px = SIZE.load(Relaxed);
    let file = folder().join(icon_cache::name(key, px));
    if let Some((w, h, bgra)) = std::fs::read(&file).ok().and_then(|b| icon_cache::decode(&b, now())) {
        return Some(Pixels { w, h, bgra });
    }
    let p = apps::icon(key, px).or_else(|| apps::sender_icon(key))?;
    let _ = std::fs::create_dir_all(folder()).and_then(|_| smooth_core::store::write_atomic(&file, &icon_cache::encode(p.w, p.h, &p.bgra, now())));
    Some(p)
}

/// App icons kept on disk, see `smooth_core::icon_cache`.
pub fn folder() -> PathBuf {
    smooth_platform::util::data_dir().join("icons")
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// The icons of apps that are gone, so they are not kept for a week.
pub fn forget(keys: &[String]) {
    for k in keys {
        for px in [64, 96] {
            let _ = std::fs::remove_file(folder().join(icon_cache::name(k, px)));
        }
    }
}
/// Keep the folder under its limit, the oldest out first. Once per start, on a worker thread.
pub fn tidy() {
    let Ok(dir) = std::fs::read_dir(folder()) else { return };
    let files = dir
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let at = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some((e.file_name().to_string_lossy().into_owned(), m.len(), at))
        })
        .collect();
    for name in icon_cache::to_remove(files, icon_cache::LIMIT) {
        let _ = std::fs::remove_file(folder().join(name));
    }
}
