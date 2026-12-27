//! QR codes for the address of the phone page (P8): versions 1 to 6, error correction level M,
//! alphanumeric or byte mode. Small enough to write here instead of adding a crate.
//! The steps follow ISO/IEC 18004: data bits, Reed–Solomon blocks, placement, the best of eight masks.

/// A square of modules, `true` for dark, without the quiet zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Qr {
    pub size: usize,
    dark: Vec<bool>,
}

impl Qr {
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark[y * self.size + x]
    }
}

/// Characters of the alphanumeric mode, in the order of their values.
const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Level M, by version: total codewords, EC codewords per block, blocks.
const TABLE: [(usize, usize, usize); 6] = [(26, 10, 1), (44, 16, 1), (70, 26, 1), (100, 18, 2), (134, 24, 2), (172, 16, 4)];
/// Where the alignment patterns stand, by version (none in version 1).
const ALIGN: [&[usize]; 6] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34]];

/// Encode `text`, choosing the smallest version that fits. `None` when it is too long for version 6.
pub fn encode(text: &str) -> Option<Qr> {
    let bytes = text.as_bytes();
    let alnum = !bytes.is_empty() && bytes.iter().all(|b| ALNUM.contains(b));
    for version in 1..=6 {
        let (total, ec, blocks) = TABLE[version - 1];
        let data_cap = total - ec * blocks;
        let Some(data) = data_bits(bytes, alnum, version, data_cap) else { continue };
        let words = interleave(&data, version);
        return Some(place(version, &words));
    }
    None
}

struct Bits(Vec<bool>);
impl Bits {
    fn put(&mut self, v: u32, n: usize) {
        for i in (0..n).rev() {
            self.0.push((v >> i) & 1 == 1);
        }
    }
}

/// Mode, count, data, terminator and padding, as codewords; `None` if it does not fit.
fn data_bits(b: &[u8], alnum: bool, version: usize, cap: usize) -> Option<Vec<u8>> {
    let mut bits = Bits(vec![]);
    if alnum {
        bits.put(0b0010, 4);
        bits.put(b.len() as u32, if version <= 9 { 9 } else { 11 });
        let val = |c: u8| ALNUM.iter().position(|x| *x == c).unwrap_or(0) as u32;
        for pair in b.chunks(2) {
            match pair {
                [a, c] => bits.put(val(*a) * 45 + val(*c), 11),
                [a] => bits.put(val(*a), 6),
                _ => {}
            }
        }
    } else {
        bits.put(0b0100, 4);
        bits.put(b.len() as u32, if version <= 9 { 8 } else { 16 });
        for c in b {
            bits.put(*c as u32, 8);
        }
    }
    let room = cap * 8;
    if bits.0.len() > room {
        return None;
    }
    let end = (room - bits.0.len()).min(4);
    bits.put(0, end);
    while !bits.0.len().is_multiple_of(8) {
        bits.0.push(false);
    }
    let mut words: Vec<u8> = bits.0.chunks(8).map(|c| c.iter().fold(0u8, |a, b| (a << 1) | *b as u8)).collect();
    for pad in [0xEC, 0x11].iter().cycle() {
        if words.len() >= cap {
            break;
        }
        words.push(*pad);
    }
    Some(words)
}

/// Multiplication in GF(256) with the QR polynomial 0x11D.
fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        let carry = a & 0x80 != 0;
        a <<= 1;
        if carry {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    r
}

/// The Reed–Solomon error correction codewords of `data`.
pub fn reed_solomon(data: &[u8], n: usize) -> Vec<u8> {
    // The generator: the product of (x - 2^i) for i < n, highest power first, leading 1 left out.
    let mut gen = vec![0u8; n];
    gen[n - 1] = 1;
    let mut root = 1u8;
    for _ in 0..n {
        for j in 0..n {
            gen[j] = mul(gen[j], root);
            if j + 1 < n {
                gen[j] ^= gen[j + 1];
            }
        }
        root = mul(root, 2);
    }
    let mut rem = vec![0u8; n];
    for d in data {
        let f = d ^ rem[0];
        rem.rotate_left(1);
        rem[n - 1] = 0;
        for (r, g) in rem.iter_mut().zip(&gen) {
            *r ^= mul(*g, f);
        }
    }
    rem
}

/// Split into blocks, add their EC codewords, and interleave them.
fn interleave(data: &[u8], version: usize) -> Vec<u8> {
    let (total, ec, blocks) = TABLE[version - 1];
    let data_len = total - ec * blocks;
    let short = data_len / blocks;
    let longer = data_len % blocks;
    let mut parts = vec![];
    let mut at = 0;
    for i in 0..blocks {
        let len = short + usize::from(i >= blocks - longer);
        parts.push(&data[at..at + len]);
        at += len;
    }
    let ecs: Vec<Vec<u8>> = parts.iter().map(|p| reed_solomon(p, ec)).collect();
    let mut out = vec![];
    for i in 0..=short {
        for p in &parts {
            if let Some(b) = p.get(i) {
                out.push(*b);
            }
        }
    }
    for i in 0..ec {
        for e in &ecs {
            out.push(e[i]);
        }
    }
    out
}

/// The 15 bits of format information for level M and a mask.
pub fn format_bits(mask: u8) -> u16 {
    // Level M is 00.
    let data = mask as u16 & 7;
    let mut rem = data << 10;
    for i in (10..15).rev() {
        if rem & (1 << i) != 0 {
            rem ^= 0x537 << (i - 10);
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

fn place(version: usize, words: &[u8]) -> Qr {
    let size = 17 + 4 * version;
    let mut dark = vec![false; size * size];
    let mut fixed = vec![false; size * size];
    let set = |dark: &mut Vec<bool>, fixed: &mut Vec<bool>, x: usize, y: usize, v: bool| {
        dark[y * size + x] = v;
        fixed[y * size + x] = true;
    };
    // Finder patterns with their separators.
    for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                set(&mut dark, &mut fixed, x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }
    // Alignment patterns, wherever they do not touch a finder.
    let a = ALIGN[version - 1];
    for &cy in a {
        for &cx in a {
            if fixed[cy * size + cx] {
                continue;
            }
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let d = dx.abs().max(dy.abs());
                    set(&mut dark, &mut fixed, (cx as i32 + dx) as usize, (cy as i32 + dy) as usize, d != 1);
                }
            }
        }
    }
    // Timing patterns.
    for i in 8..size - 8 {
        set(&mut dark, &mut fixed, i, 6, i % 2 == 0);
        set(&mut dark, &mut fixed, 6, i, i % 2 == 0);
    }
    // The dark module, and room for the format information.
    set(&mut dark, &mut fixed, 8, size - 8, true);
    for i in 0..9 {
        if !fixed[8 * size + i] {
            set(&mut dark, &mut fixed, i, 8, false);
        }
        if !fixed[i * size + 8] {
            set(&mut dark, &mut fixed, 8, i, false);
        }
    }
    for i in 0..8 {
        set(&mut dark, &mut fixed, size - 1 - i, 8, false);
        set(&mut dark, &mut fixed, 8, size - 1 - i, false);
    }
    // The data, up and down in pairs of columns from the right, skipping the timing column.
    let bits: Vec<bool> = words.iter().flat_map(|w| (0..8).rev().map(move |i| (w >> i) & 1 == 1)).collect();
    let mut k = 0;
    let mut right = size - 1;
    let mut up = true;
    loop {
        for n in 0..size {
            let y = if up { size - 1 - n } else { n };
            for x in [right, right - 1] {
                if !fixed[y * size + x] {
                    dark[y * size + x] = bits.get(k).copied().unwrap_or(false);
                    k += 1;
                }
            }
        }
        up = !up;
        if right < 3 {
            break;
        }
        right -= 2;
        if right == 6 {
            right = 5;
        }
    }
    // The mask that leaves the fewest bad patterns.
    let mut best: Option<(u32, Vec<bool>)> = None;
    for mask in 0..8u8 {
        let mut m = dark.clone();
        for y in 0..size {
            for x in 0..size {
                if !fixed[y * size + x] && flips(mask, x, y) {
                    m[y * size + x] ^= true;
                }
            }
        }
        format_into(&mut m, size, format_bits(mask));
        let p = penalty(&m, size);
        if best.as_ref().is_none_or(|b| p < b.0) {
            best = Some((p, m));
        }
    }
    Qr { size, dark: best.map(|b| b.1).unwrap_or(dark) }
}

fn flips(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (y / 2 + x / 3) % 2 == 0,
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
        _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
    }
}

/// Write the format bits in both of their places; bit 14 is the most significant.
fn format_into(m: &mut [bool], size: usize, f: u16) {
    let bit = |i: usize| (f >> i) & 1 == 1;
    // Around the top-left finder.
    for i in 0..6 {
        m[i * size + 8] = bit(i);
    }
    m[7 * size + 8] = bit(6);
    m[8 * size + 8] = bit(7);
    m[8 * size + 7] = bit(8);
    for i in 9..15 {
        m[8 * size + (14 - i)] = bit(i);
    }
    // Split between the other two finders.
    for i in 0..8 {
        m[8 * size + (size - 1 - i)] = bit(i);
    }
    for i in 8..15 {
        m[(size - 15 + i) * size + 8] = bit(i);
    }
    m[(size - 8) * size + 8] = true;
}

/// The four penalty rules of the standard.
fn penalty(m: &[bool], size: usize) -> u32 {
    let at = |x: usize, y: usize| m[y * size + x];
    let mut p = 0u32;
    for horizontal in [true, false] {
        for a in 0..size {
            let mut run = 1;
            for b in 1..size {
                let (now, before) = if horizontal { (at(b, a), at(b - 1, a)) } else { (at(a, b), at(a, b - 1)) };
                if now == before {
                    run += 1;
                    if run == 5 {
                        p += 3;
                    } else if run > 5 {
                        p += 1;
                    }
                } else {
                    run = 1;
                }
            }
            // Finder-like stretches.
            for b in 0..size.saturating_sub(10) {
                let line: Vec<bool> = (0..11).map(|k| if horizontal { at(b + k, a) } else { at(a, b + k) }).collect();
                const ONE: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
                const TWO: [bool; 11] = [false, false, false, false, true, false, true, true, true, false, true];
                if line == ONE || line == TWO {
                    p += 40;
                }
            }
        }
    }
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let c = at(x, y);
            if at(x + 1, y) == c && at(x, y + 1) == c && at(x + 1, y + 1) == c {
                p += 3;
            }
        }
    }
    let darks = m.iter().filter(|d| **d).count() as u32;
    let total = (size * size) as u32;
    let k = (darks * 20).abs_diff(total * 10) / total;
    p + k * 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reed_solomon_matches_the_known_example() {
        // "HELLO WORLD" at version 1-M, from the standard's worked example (Annex I) as taught by Thonky.
        let data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(reed_solomon(&data, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }
    #[test]
    fn data_bits_of_the_known_example() {
        let d = data_bits(b"HELLO WORLD", true, 1, 16).unwrap();
        assert_eq!(d, [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17]);
    }
    #[test]
    fn format_information() {
        // Level M with mask 0 is 101010000010010 in the standard's table.
        assert_eq!(format_bits(0), 0b101010000010010);
        assert_eq!(format_bits(5), 0b100000011001110);
    }
    #[test]
    fn sizes_and_fixed_patterns() {
        let url = "HTTP://192.168.100.200:65535/ABCDEFGHIJKLMNOPQRSTUVWXYZ/";
        let q = encode(url).unwrap();
        assert_eq!(q.size, 29, "version 3 holds it");
        // Finder corners dark, their separators light.
        for (x, y) in [(0, 0), (q.size - 1, 0), (0, q.size - 1), (6, 6), (q.size - 7, 6)] {
            assert!(q.get(x, y), "{x},{y}");
        }
        assert!(!q.get(7, 7) && !q.get(q.size - 8, 7));
        assert!(q.get(8, q.size - 8), "the dark module");
        // Timing pattern.
        assert!((8..q.size - 8).all(|i| q.get(i, 6) == (i % 2 == 0)));
        // Both copies of the format information agree.
        let first: Vec<bool> = (0..6).map(|i| q.get(8, i)).collect();
        let second: Vec<bool> = (0..6).map(|i| q.get(q.size - 1 - i, 8)).collect();
        assert_eq!(first, second);
        assert_eq!(encode("hello").unwrap().size, 21, "byte mode for small letters");
        assert!(encode(&"A".repeat(200)).is_none());
        assert_eq!(encode(&"A".repeat(100)).unwrap().size, 37, "version 5");
    }
}

/// Writes codes as pictures for an independent decoder: `QR_DUMP=folder cargo test -p smooth-core -- --ignored qr_dump`.
#[cfg(test)]
#[test]
#[ignore]
fn qr_dump() {
    let Some(dir) = std::env::var_os("QR_DUMP") else { return };
    let texts = [
        "HELLO WORLD",
        "HTTP://192.168.1.23:51234/ABCDEFGHIJKLMNOPQRSTUVWX23/",
        "HTTP://10.0.0.7:8080/Z7Z7Z7Z7Z7Z7Z7Z7Z7Z7Z7Z7Z7/",
        "https://example.com/some/lower/case?path=1",
        &"A".repeat(100),
        "x",
    ];
    for (n, t) in texts.iter().enumerate() {
        let q = encode(t).unwrap();
        let k = 8;
        let side = (q.size + 8) * k;
        let mut out = format!("P2\n{side} {side}\n255\n");
        for y in 0..side {
            for x in 0..side {
                let (mx, my) = ((x / k) as i64 - 4, (y / k) as i64 - 4);
                let dark = mx >= 0 && my >= 0 && q.get(mx as usize, my as usize);
                out += if dark { "0 " } else { "255 " };
            }
            out += "\n";
        }
        std::fs::write(std::path::Path::new(&dir).join(format!("qr{n}.pgm")), out).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(format!("qr{n}.txt")), t).unwrap();
    }
}
