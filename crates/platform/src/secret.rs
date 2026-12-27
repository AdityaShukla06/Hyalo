//! Keys of the user's own, such as a YouTube API key, kept encrypted for this Windows account (DPAPI): another
//! account or another PC cannot read them back.
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

/// Whole buffers, for files only this account may read: the clipboard history.
pub struct Dpapi;
impl smooth_core::vault::Lock for Dpapi {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>> {
        crypt(plain, true)
    }
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        crypt(sealed, false)
    }
}

fn crypt(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len()).ok()?, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input outlives the call and is only read; the output is copied, then freed with
    // LocalFree, as the functions ask.
    unsafe {
        let r = if seal {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        r.ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

/// Encrypt, as hex for the settings file. Empty in, empty out.
pub fn seal(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    let mut out = CRYPT_INTEGER_BLOB::default();
    let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
    // SAFETY: the input outlives the call; the output is freed with LocalFree, as the function asks.
    unsafe {
        if CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).is_err() {
            return String::new();
        }
        let hex = std::slice::from_raw_parts(out.pbData, out.cbData as usize).iter().map(|b| format!("{b:02x}")).collect();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        hex
    }
}

/// Decrypt what `seal` made; `None` for anything else.
pub fn open(hex: &str) -> Option<String> {
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<_>>()?;
    if bytes.is_empty() {
        return None;
    }
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `seal`.
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let plain = String::from_utf8(std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()).ok();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        plain
    }
}

#[cfg(test)]
mod tests {
    use smooth_core::stash::{Stash, StashKind};
    use smooth_core::vault::{self, Lock};

    #[test]
    fn whole_files_come_back_and_hold_no_plain_text() {
        let s = super::Dpapi.seal(b"correct horse battery staple").unwrap();
        assert!(!s.windows(5).any(|w| w == b"horse"));
        assert_eq!(super::Dpapi.open(&s).unwrap(), b"correct horse battery staple");
        let mut bad = s.clone();
        bad[s.len() / 2] ^= 1;
        assert_eq!(super::Dpapi.open(&bad), None, "a changed file is refused");
    }

    /// The gate of prompt 11: an old list is moved over without loss, and no file holds a known copied text.
    #[test]
    fn an_old_list_moves_to_sealed_files() {
        let d = std::env::temp_dir().join(format!("hyalo-dpapi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("stash").join("f00d")).unwrap();
        let secret = "Tr0ub4dor&3 is my bank password";
        let pic = d.join("stash").join("f00d").join("Picture 2026-12-27.png");
        std::fs::write(&pic, b"PNG--not really a picture").unwrap();
        let mut old = Stash::default();
        for i in 0..200 {
            old.push(StashKind::Text(format!("line {i}")), i, None);
        }
        old.push(StashKind::Text(secret.into()), 300, None);
        old.push(StashKind::Image(pic.to_string_lossy().into()), 301, None);
        old.items[5].pinned = true;
        smooth_core::store::save(&d.join("stash.json"), &old).unwrap();
        let s = vault::load(&d, &super::Dpapi).stash();
        assert_eq!(s.items.len(), old.items.len());
        assert!(s.items.iter().zip(&old.items).all(|(a, b)| a.id == b.id && a.pinned == b.pinned && (a.kind == b.kind || matches!(a.kind, StashKind::Image(_)))));
        let mut all = vec![];
        for e in walk(&d) {
            all.extend(std::fs::read(e).unwrap());
        }
        let utf16: Vec<u8> = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(!all.windows(12).any(|w| w == &secret.as_bytes()[..12]), "the copied text is not on the disk");
        assert!(!all.windows(24).any(|w| w == &utf16[..24]), "not even as UTF-16");
        assert!(!d.join("stash.json").exists() && !pic.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut v = vec![];
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                v.extend(walk(&e.path()));
            } else {
                v.push(e.path());
            }
        }
        v
    }

    #[test]
    fn a_key_comes_back_only_from_its_own_seal() {
        let s = super::seal("AIza-example");
        assert!(!s.is_empty() && !s.contains("AIza"));
        assert_eq!(super::open(&s).as_deref(), Some("AIza-example"));
        assert_eq!(super::open("zz"), None);
        assert_eq!(super::seal(""), "");
    }
}
