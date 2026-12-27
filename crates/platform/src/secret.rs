//! Keys of the user's own, such as a YouTube API key, kept encrypted for this Windows account (DPAPI): another
//! account or another PC cannot read them back.
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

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
    #[test]
    fn a_key_comes_back_only_from_its_own_seal() {
        let s = super::seal("AIza-example");
        assert!(!s.is_empty() && !s.contains("AIza"));
        assert_eq!(super::open(&s).as_deref(), Some("AIza-example"));
        assert_eq!(super::open("zz"), None);
        assert_eq!(super::seal(""), "");
    }
}
