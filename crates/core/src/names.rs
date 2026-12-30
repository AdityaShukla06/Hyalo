//! File names that come from outside, made safe to save on Windows: no folders, no reserved names, no
//! characters that hide what a file really is, and never the name of a file that is already there.
use std::path::{Path, PathBuf};

/// The longest name kept, in characters. Windows allows 255 UTF-16 units; this leaves room for " (99)"
/// and for a folder that is deep already.
pub const LONGEST: usize = 120;

/// Characters that change the direction of text or are not seen at all. `report.exe` can be made to
/// look like `exe.txt` with them.
pub fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}' | '\u{180E}')
}

/// Names Windows keeps for devices, with or without an ending.
fn reserved(stem: &str) -> bool {
    let s = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$")
        || (s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT")) && s.as_bytes()[3].is_ascii_digit())
        // COM¹, LPT² and the like count too.
        || (s.chars().count() == 4 && (s.starts_with("COM") || s.starts_with("LPT")) && s.chars().nth(3).is_some_and(|c| matches!(c, '¹' | '²' | '³')))
}

/// A name that is safe to save: only the last part of a path, nothing invisible, no characters Windows
/// forbids, no reserved device names, not too long. Never empty.
pub fn clean(name: &str) -> String {
    // Only the last part: `..\..\Windows\x.dll` is `x.dll`. Browsers send `/` and `\` both.
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String = last.chars().filter(|c| !invisible(*c)).map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).collect();
    // Windows drops dots and spaces at the end, and a name of dots means a folder above.
    s = s.trim_matches([' ', '.']).to_string();
    if s.is_empty() {
        s = "file".into();
    }
    // `nul.tar.gz` is the device as well: what counts is the part before the first dot.
    if reserved(s.split('.').next().unwrap_or("")) {
        s.insert(0, '_');
    }
    let (stem, ext) = split(&s);
    // Cut the stem, never the ending, and never inside a character.
    let ext: String = ext.chars().take(16).collect();
    let room = LONGEST.saturating_sub(ext.chars().count() + usize::from(!ext.is_empty())).max(1);
    let stem: String = stem.chars().take(room).collect();
    let stem = stem.trim_end_matches([' ', '.']);
    let stem = if stem.is_empty() { "file" } else { stem };
    if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{ext}")
    }
}

/// The stem and the ending; a name that starts with its only dot has no ending.
fn split(s: &str) -> (&str, &str) {
    match s.rfind('.') {
        Some(i) if i > 0 => (&s[..i], &s[i + 1..]),
        _ => (s, ""),
    }
}

/// A path in `dir` for `name` (cleaned) that `taken` says is free: `a.pdf`, `a (2).pdf`, `a (3).pdf`…
pub fn free(dir: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = clean(name);
    let first = dir.join(&name);
    if !taken(&first) {
        return first;
    }
    let (stem, ext) = split(&name);
    for n in 2..10_000 {
        let p = dir.join(if ext.is_empty() { format!("{stem} ({n})") } else { format!("{stem} ({n}).{ext}") });
        if !taken(&p) {
            return p;
        }
    }
    dir.join(format!("{stem} ({}){}{ext}", std::process::id(), if ext.is_empty() { "" } else { "." }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nasty_names() {
        for (raw, want) in [
            ("photo.jpg", "photo.jpg"),
            (r"..\..\Windows\System32\evil.dll", "evil.dll"),
            ("../../etc/passwd", "passwd"),
            (r"C:\Users\me\Desktop\a.txt", "a.txt"),
            ("C:a.txt", "C_a.txt"),
            ("..", "file"),
            ("...", "file"),
            ("", "file"),
            ("   ", "file"),
            ("/", "file"),
            ("CON", "_CON"),
            ("con.txt", "_con.txt"),
            ("Nul.tar.gz", "_Nul.tar.gz"),
            ("__init__.py", "__init__.py"),
            ("nul.gz", "_nul.gz"),
            ("COM1.jpg", "_COM1.jpg"),
            ("lpt9", "_lpt9"),
            ("COM10.txt", "COM10.txt"),
            ("COM¹.txt", "_COM¹.txt"),
            ("CONOUT$", "_CONOUT$"),
            ("aux .txt", "_aux.txt"),
            ("report.pdf. . .", "report.pdf"),
            ("a<b>c:d\"e|f?g*h.txt", "a_b_c_d_e_f_g_h.txt"),
            ("tab\there\0zero.txt", "tab_here_zero.txt"),
            ("file.txt:hidden", "file.txt_hidden"),
            // A right-to-left override makes "report<RLO>fdp.exe" show as "reportexe.pdf".
            ("report\u{202E}fdp.exe", "reportfdp.exe"),
            ("in\u{200F}visible\u{200B}.png", "invisible.png"),
            ("\u{FEFF}bom.txt", "bom.txt"),
            (".htaccess", "htaccess"),
            ("Zdjęcie \u{1f600}.heic", "Zdjęcie \u{1f600}.heic"),
        ] {
            assert_eq!(clean(raw), want, "{raw:?}");
        }
    }
    #[test]
    fn long_names_keep_their_ending() {
        let long = format!("{}.pdf", "a".repeat(5000));
        let c = clean(&long);
        assert_eq!(c.chars().count(), LONGEST);
        assert!(c.ends_with(".pdf"));
        let wide = format!("{}.jpg", "ż".repeat(400));
        assert!(clean(&wide).chars().count() <= LONGEST && clean(&wide).ends_with(".jpg"));
        let ending = format!("x.{}", "e".repeat(300));
        assert!(clean(&ending).chars().count() <= LONGEST);
        assert!(clean(&"\u{1f600}".repeat(1000)).chars().count() <= LONGEST);
    }
    #[test]
    fn nothing_is_overwritten() {
        let there = ["C:\\d\\a.pdf", "C:\\d\\a (2).pdf", "C:\\d\\notes"];
        let taken = |p: &Path| there.iter().any(|t| Path::new(t) == p);
        let d = Path::new("C:\\d");
        assert_eq!(free(d, "a.pdf", taken), d.join("a (3).pdf"));
        assert_eq!(free(d, "b.pdf", taken), d.join("b.pdf"));
        assert_eq!(free(d, "notes", taken), d.join("notes (2)"));
        assert_eq!(free(d, r"..\a.pdf", taken), d.join("a (3).pdf"));
        assert_eq!(free(d, "CON", taken), d.join("_CON"));
    }
}
