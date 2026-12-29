//! Files that only this Windows account can read. The lock itself (DPAPI) is in `platform`; here is
//! what goes around it: a mark at the start, atomic writes, and the one move of a plain clipboard list
//! into sealed files, which removes nothing plain before the sealed copy has been read back.
use crate::stash::{Stash, StashKind};
use std::path::{Path, PathBuf};

/// Encrypts and decrypts whole buffers.
pub trait Lock {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>>;
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>>;
}

/// The start of every sealed file, so that nothing else is ever taken for one.
const MAGIC: &[u8; 4] = b"HYS1";
/// The ending of a sealed picture; without it the name is what the picture is called outside.
pub const SEALED: &str = ".sealed";
/// The list itself.
pub const LIST: &str = "stash.sealed";
const PLAIN_LIST: &str = "stash.json";

pub fn write(path: &Path, lock: &dyn Lock, plain: &[u8]) -> std::io::Result<()> {
    let sealed = lock.seal(plain).ok_or_else(|| std::io::Error::other("could not seal"))?;
    let mut b = Vec::with_capacity(MAGIC.len() + sealed.len());
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&sealed);
    crate::store::write_atomic(path, &b)
}

pub fn read(path: &Path, lock: &dyn Lock) -> Option<Vec<u8>> {
    let b = std::fs::read(path).ok()?;
    lock.open(b.strip_prefix(MAGIC)?)
}

/// Is this the path of a sealed picture?
pub fn is_sealed(path: &str) -> bool {
    path.ends_with(SEALED)
}
/// The name it has outside: `Screenshot 2026-12-27.png`.
pub fn plain_name(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.strip_suffix(SEALED).unwrap_or(name)
}

pub fn save(dir: &Path, lock: &dyn Lock, s: &Stash) -> std::io::Result<()> {
    write(&dir.join(LIST), lock, serde_json::to_string(s)?.as_bytes())
}

/// What happened when the list was read.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    Sealed(Stash),
    /// A plain list was found and moved over; these plain files are gone now.
    Moved(Stash, usize),
    /// A plain list was found but could not be moved; it stays as it was, and is used.
    Plain(Stash),
    None,
}
impl Loaded {
    pub fn stash(self) -> Stash {
        match self {
            Loaded::Sealed(s) | Loaded::Moved(s, _) | Loaded::Plain(s) => s,
            Loaded::None => Stash::default(),
        }
    }
}

/// Read the list from `dir`, moving a plain one over first if there is one.
pub fn load(dir: &Path, lock: &dyn Lock) -> Loaded {
    let plain = dir.join(PLAIN_LIST);
    let sealed = || sealed_list(&dir.join(LIST), lock);
    if !plain.exists() {
        return sealed().map_or(Loaded::None, Loaded::Sealed);
    }
    let Some(text) = crate::store::read(&plain) else { return sealed().map_or(Loaded::None, Loaded::Sealed) };
    let Ok(old) = serde_json::from_str::<Stash>(&text) else {
        // `store::load` would keep it as `.bad`; here it stays where it is, for a person to look at.
        return sealed().map_or(Loaded::None, Loaded::Sealed);
    };
    match migrate(dir, lock, old.clone()) {
        Some((s, n)) => Loaded::Moved(s, n),
        None => Loaded::Plain(old),
    }
}

/// The sealed list. One that is there but cannot be read is set aside, or the next copy would write over it.
fn sealed_list(path: &Path, lock: &dyn Lock) -> Option<Stash> {
    let mut bytes = None;
    // Another program may be holding it for a moment, one that looks for viruses for instance.
    for wait in [0, 50, 150, 400] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        match std::fs::read(path) {
            Ok(b) => {
                bytes = Some(b);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => {}
        }
    }
    let text = bytes.and_then(|b| lock.open(b.strip_prefix(MAGIC)?)).map(|b| String::from_utf8_lossy(&b).into_owned());
    if let Some(all) = text.as_ref().and_then(|t| serde_json::from_str(t).ok()) {
        return Some(all);
    }
    let _ = std::fs::copy(path, path.with_extension("sealed.bad"));
    text.and_then(|t| crate::store::salvage(&t))
}

/// Seal every picture and the list, read each back, and only then remove the plain files.
fn migrate(dir: &Path, lock: &dyn Lock, mut s: Stash) -> Option<(Stash, usize)> {
    // They are not written down again.
    s.forget_codes();
    let mut plain: Vec<PathBuf> = vec![];
    for item in &mut s.items {
        let StashKind::Image(p) = &mut item.kind else { continue };
        if is_sealed(p) {
            continue;
        }
        let from = PathBuf::from(&*p);
        // A picture that is gone stays in the list as it was, and shows as gone.
        let Ok(bytes) = std::fs::read(&from) else { continue };
        let to = format!("{p}{SEALED}");
        write(Path::new(&to), lock, &bytes).ok()?;
        if read(Path::new(&to), lock)? != bytes {
            return None;
        }
        *p = to;
        plain.push(from);
    }
    save(dir, lock, &s).ok()?;
    let back: Stash = serde_json::from_slice(&read(&dir.join(LIST), lock)?).ok()?;
    if back.items != s.items {
        return None;
    }
    // Everything is readable in its sealed form: what was plain can go.
    plain.push(dir.join(PLAIN_LIST));
    for extra in ["stash.tmp", "stash.bad"] {
        let p = dir.join(extra);
        if p.exists() {
            plain.push(p);
        }
    }
    let mut n = 0;
    for p in &plain {
        if std::fs::remove_file(p).is_ok() {
            n += 1;
        }
    }
    Some((s, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stash::Picture;

    #[test]
    fn a_sealed_list_that_cannot_be_read_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("hyalo-vault-bad-{}", std::process::id()));
        let list = dir.join(LIST);
        write(&list, &Xor, br#"{"items":[{"id":1,"kind":{"Text":"a"}},{"id":2}]}"#).unwrap();
        assert_eq!(load(&dir, &Xor).stash().items.len(), 1, "one bad entry costs only itself");
        assert!(list.with_extension("sealed.bad").exists());
        std::fs::write(&list, b"HYS1 not ours").unwrap();
        assert_eq!(load(&dir, &Xor), Loaded::None);
        assert_eq!(std::fs::read(list.with_extension("sealed.bad")).unwrap(), b"HYS1 not ours");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Not a cipher; enough to tell sealed from plain.
    struct Xor;
    impl Lock for Xor {
        fn seal(&self, p: &[u8]) -> Option<Vec<u8>> {
            Some(p.iter().map(|b| b ^ 0x5a).chain([0xEE]).collect())
        }
        fn open(&self, s: &[u8]) -> Option<Vec<u8>> {
            let (end, body) = s.split_last()?;
            (*end == 0xEE).then(|| body.iter().map(|b| b ^ 0x5a).collect())
        }
    }
    /// Seals, but what it seals cannot be read back.
    struct Broken;
    impl Lock for Broken {
        fn seal(&self, p: &[u8]) -> Option<Vec<u8>> {
            Some(p.to_vec())
        }
        fn open(&self, _: &[u8]) -> Option<Vec<u8>> {
            None
        }
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hyalo-vault-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("stash").join("abc")).unwrap();
        d
    }
    fn old_list(d: &Path) -> Stash {
        let pic = d.join("stash").join("abc").join("Screenshot 1.png");
        std::fs::write(&pic, b"\x89PNG fake picture").unwrap();
        let mut s = Stash::default();
        s.push(StashKind::Text("correct horse battery staple".into()), 5, None);
        s.push(StashKind::Image(pic.to_string_lossy().into()), 6, Some(Picture { w: 2, h: 2, bytes: 17, shot: true }));
        s.push(StashKind::Image(d.join("gone.png").to_string_lossy().into()), 7, None);
        s.push(StashKind::Files(vec![r"C:\a.txt".into()]), 8, None);
        s.items[1].pinned = true;
        crate::store::save(&d.join(PLAIN_LIST), &s).unwrap();
        s
    }
    fn every_byte(d: &Path) -> Vec<u8> {
        let mut all = vec![];
        let mut stack = vec![d.to_path_buf()];
        while let Some(p) = stack.pop() {
            for e in std::fs::read_dir(&p).unwrap().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else {
                    all.extend(std::fs::read(e.path()).unwrap());
                }
            }
        }
        all
    }

    #[test]
    fn a_plain_list_moves_over_without_loss() {
        let d = folder("move");
        let old = old_list(&d);
        let Loaded::Moved(s, n) = load(&d, &Xor) else { panic!("not moved") };
        assert_eq!(n, 2, "the list and the one picture that was there");
        assert_eq!(s.items.len(), old.items.len());
        for (a, b) in s.items.iter().zip(&old.items) {
            assert_eq!((a.id, a.at, a.pinned, a.picture), (b.id, b.at, b.pinned, b.picture));
            match (&a.kind, &b.kind) {
                (StashKind::Image(new), StashKind::Image(was)) if Path::new(was).exists() || new != was => {
                    assert_eq!(new, &format!("{was}{SEALED}"));
                    assert_eq!(plain_name(new), "Screenshot 1.png");
                    assert_eq!(read(Path::new(new), &Xor).unwrap(), b"\x89PNG fake picture");
                }
                (x, y) => assert_eq!(x, y),
            }
        }
        assert!(!d.join(PLAIN_LIST).exists() && !d.join("stash").join("abc").join("Screenshot 1.png").exists());
        let all = every_byte(&d);
        assert!(!all.windows(5).any(|w| w == b"horse"), "the copied text is not on the disk");
        assert!(!all.windows(4).any(|w| w == b"PNG "), "nor the picture");
        // Once moved, it is simply read.
        assert_eq!(load(&d, &Xor), Loaded::Sealed(s));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn nothing_plain_goes_when_the_sealed_copy_cannot_be_read() {
        let d = folder("broken");
        let old = old_list(&d);
        assert_eq!(load(&d, &Broken), Loaded::Plain(old));
        assert!(d.join(PLAIN_LIST).exists() && d.join("stash").join("abc").join("Screenshot 1.png").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn sealed_files_are_marked() {
        let d = folder("mark");
        let f = d.join("x.sealed");
        write(&f, &Xor, b"hello").unwrap();
        assert_eq!(read(&f, &Xor).unwrap(), b"hello");
        std::fs::write(&f, b"hello").unwrap();
        assert_eq!(read(&f, &Xor), None, "a plain file is not taken for a sealed one");
        assert_eq!(load(&d, &Xor), Loaded::None);
        assert!(is_sealed(r"C:\x\Picture 1.png.sealed") && !is_sealed("a.png"));
        assert_eq!(plain_name(r"C:\x\Picture 1.png.sealed"), "Picture 1.png");
        let _ = std::fs::remove_dir_all(&d);
    }
}
