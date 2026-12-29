//! What may stand in `crash.txt`. The text of a panic can carry whatever the program was working on: a window title in
//! "byte index 5 is not a char boundary … of `…`", a notification in the error behind an `unwrap`. The report is meant
//! to be shown to others, so of the text only what the program itself wrote is kept; the place in the code is enough
//! to find the fault.

/// Names that std itself puts into quotes.
const KNOWN: [&str; 12] =
    ["Option::unwrap()", "Result::unwrap()", "Option::expect()", "Result::expect()", "Result::unwrap_err()", "None", "Err", "Ok", "Some", "RefCell", "PoisonError", "left == right"];
/// Texts of std that end in numbers only.
const NUMBERS: [&str; 5] = ["index out of bounds", "range start index", "range end index", "slice index starts at", "copy_from_slice"];
const LONGEST: usize = 160;

/// The message without anything that could be the user's: cut at the first quoted thing that is not a name of std, at
/// the first colon (what follows is a value), and at the end of the line.
pub fn clean(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default();
    let mut end = if NUMBERS.iter().any(|n| line.starts_with(n)) { line.len() } else { line.find(": ").unwrap_or(line.len()) };
    let mut from = 0;
    while let Some(at) = line[from..end].find(['`', '"', '\'', '“', '‘', '«']).map(|i| i + from) {
        let inner = &line[at + line[at..].chars().next().map_or(1, char::len_utf8)..end];
        match KNOWN.iter().find(|k| inner.strip_prefix(**k).is_some_and(|r| r.starts_with(['`', '"', '\'']))) {
            Some(k) => from = at + 2 + k.len(),
            None => end = at,
        }
    }
    let kept = &line[..end];
    let mut out: String = kept.trim_end().chars().take(LONGEST).collect();
    if out.len() < message.trim_end().len() {
        out.push_str(" […]");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
        let e = std::panic::catch_unwind(f).unwrap_err();
        let text = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap();
        clean(&text)
    }
    fn fails(t: String) -> Result<(), String> {
        Err(t)
    }
    #[test]
    fn nothing_of_the_user_is_left() {
        let title = String::from("Sécret `plan` 'x' \"y\": Bank.docx");
        let t = title.clone();
        let s = said(move || drop(t[..2].to_string()));
        assert!(!s.contains("cret") && !s.contains("plan") && !s.contains("Bank"), "{s}");
        let t = title.clone();
        let s = said(move || fails(t).unwrap());
        assert!(s.contains("Result::unwrap()") && !s.contains("cret") && !s.contains("Bank"), "{s}");
        let t = title.clone();
        let s = said(move || fails(t).expect("the clipboard answers"));
        assert!(s.starts_with("the clipboard answers") && !s.contains("cret") && !s.contains("Bank"), "{s}");
        let t = title.clone();
        let s = said(move || assert_eq!(t, "z"));
        assert!(!s.contains("cret") && !s.contains("Bank"), "{s}");
        let s = clean(&format!("odd\n{title}"));
        assert_eq!(s, "odd […]");
    }
    #[test]
    fn what_helps_is_kept() {
        assert_eq!(clean("called `Option::unwrap()` on a `None` value"), "called `Option::unwrap()` on a `None` value");
        assert_eq!(clean("index out of bounds: the len is 3 but the index is 5"), "index out of bounds: the len is 3 but the index is 5");
        assert_eq!(clean("already borrowed: BorrowMutError"), "already borrowed […]");
        assert_eq!(clean(""), "");
        assert!(clean(&"é".repeat(5000)).chars().count() < 170);
    }
}
