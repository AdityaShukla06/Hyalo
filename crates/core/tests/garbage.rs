//! Every parser gets damaged versions of what it expects. None may panic or run for long: what
//! they read comes from the network, from other programs and from people.
use smooth_core::date::Date;
use smooth_core::*;

/// Small and repeatable (xorshift).
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn damage(seed: &str, d: &mut Dice) -> String {
    const BITS: &[&str] = &["€", "ż", "\u{1f600}", "\u{0}", "\u{301}", "-", "9999999999999999999", "\"", ":", ";", "=", ",", "\n", "", " ", "0", "{", "[", "(", "^", "e", "."];
    let mut c: Vec<char> = seed.chars().collect();
    for _ in 0..1 + d.roll(4) {
        let at = d.roll(c.len() + 1);
        match d.roll(4) {
            0 => c.truncate(at),
            1 if at < c.len() => drop(c.remove(at)),
            2 if at < c.len() => {
                let to = (at + d.roll(12)).min(c.len());
                let piece: Vec<char> = c[at..to].to_vec();
                c.splice(at..at, piece);
            }
            _ => drop(c.splice(at..at, BITS[d.roll(BITS.len())].chars())),
        }
    }
    c.into_iter().collect()
}

fn feed(seeds: &[&str], mut f: impl FnMut(&str)) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for s in seeds {
        f(s);
        for _ in 0..4000 {
            f(&damage(s, &mut d));
        }
    }
}

#[test]
fn calendars() {
    let (from, to) = (Date::new(2026, 12, 1), Date::new(2027, 2, 1));
    feed(
        &[
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Stand\\, up\nDTSTART;TZID=Europe/Warsaw:20261130T093000\nDTEND:20261130T100000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,-1FR;UNTIL=20270101\nEXDATE:20261225T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nSUMMARY:x\nDTSTART;VALUE=DATE:19900315\nDURATION:P1DT2H\nRRULE:FREQ=MONTHLY;COUNT=400;BYDAY=2TU\nRECURRENCE-ID:20261223T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20260101\nRRULE:FREQ=DAILY\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20240229\nRRULE:FREQ=YEARLY\nEND:VEVENT",
            "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:A\nBEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:19700308T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nRDATE:20260308T020000\nEND:DAYLIGHT\nEND:VTIMEZONE\nBEGIN:VEVENT\nDTSTART;TZID=\"A\":20261130T093000\nRRULE:FREQ=WEEKLY;UNTIL=20270101T000000Z\nEND:VEVENT",
        ],
        |t| drop(ics::events(t, from, to, &|x| x + 3600)),
    );
}

#[test]
fn network_answers() {
    feed(&[r#"{"results":[{"name":"London","latitude":51.5,"longitude":-0.1,"country":"UK","admin1":"England"}]}"#], |t| drop(feeds::towns(t)));
    feed(
        &[
            r#"{"current":{"temperature_2m":1.5,"apparent_temperature":-2,"relative_humidity_2m":80,"wind_speed_10m":12,"weather_code":3,"is_day":1},"hourly":{"time":["2026-12-24T00:00"],"temperature_2m":[1],"weather_code":[61],"precipitation_probability":[40]},"daily":{"time":["2026-12-24"],"temperature_2m_min":[0],"temperature_2m_max":[4],"weather_code":[0]}}"#,
        ],
        |t| drop(feeds::weather(t)),
    );
    feed(&[r#"<td data-date="2026-12-24" id="c-1" data-level="2"></td><tool-tip for="c-1">13 contributions on December 24th.</tool-tip>"#], |t| drop(feeds::contributions(t)));
    feed(&["\"libraryfolders\"\n{\n \"0\"\n {\n  \"path\"\t\t\"C:\\\\Games\"\n }\n}"], |t| assert!(feeds::vdf(t, "path").len() < 100));
}

#[test]
fn releases() {
    feed(
        &[
            r##"{"tag_name":"v0.3.0","html_url":"https://github.com/AdityaShukla06/Hyalo/releases/tag/v0.3.0","body":"Hi\n## New\n- **a** [b](c) `d`\n  e","assets":[{"name":"hyalo.exe","size":3000000,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","url":"https://api.github.com/repos/AdityaShukla06/Hyalo/releases/assets/1","browser_download_url":"https://github.com/AdityaShukla06/Hyalo/releases/download/v0.3.0/hyalo.exe"}]}"##,
        ],
        |t| drop(release::read(t, "https://github.com")),
    );
}

#[test]
fn plan_limits() {
    let look = |p: usage::Plan| {
        for w in &p.windows {
            let _ = (w.current(1_782_290_000), w.runs_out(1_782_290_000), w.gone(1_782_290_000));
        }
        let _ = p.main(Default::default(), 1_782_290_000);
    };
    feed(&[r#"{"rate_limits":{"five_hour":{"used_percentage":58.2,"resets_at":1782300000},"seven_day":{"used_percentage":34,"resets_at":1782900000}},"model":{"display_name":"x"}}"#], |t| {
        usage::claude(t, 1_782_290_000).into_iter().for_each(look)
    });
    feed(
        &[
            r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"usageLimits":{"checkedAt":"2026-12-24T21:05:33.309Z","windows":[{"label":"Overall","usedPercent":66.6,"resetsAt":"2027-01-16T12:10:54.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":1}}}"#,
            r#"[{"name":"Budget","windows":[{"label":"Tokens","used":40,"of":200,"resets_at":"2027-02-01T00:00:00+02:00","minutes":43200}]}]"#,
        ],
        |t| usage::own(t, "file", 0).into_iter().for_each(look),
    );
    feed(&[r#"<toast><visual><image placement="appLogoOverride" hint-crop="circle" src="file:///C%3A/a%C4%85.png"/></visual></toast>"#], |t| drop(smooth_core::toast::face(t)));
    feed(&[r#"<toast activationType="protocol" launch="ms-settings:a&amp;b"><visual/></toast>"#], |t| drop(smooth_core::toast::link(t)));
    feed(
        &[
            r#"{"timestamp":"2026-12-24T10:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":81.0,"window_minutes":300,"resets_at":1782300000},"secondary":{"used_percent":61.0,"window_minutes":10080,"resets_in_seconds":4000},"plan_type":"plus"}}}"#,
        ],
        |t| drop(usage::codex(t, 0)),
    );
}

#[test]
fn typed_text() {
    let today = Date::new(2026, 12, 24);
    feed(&["Dentist at 3 pm tomorrow", "Dentysta jutro o 15:30", "Obiad w czwartek 12.00", "1h 30m"], |t| {
        let _ = (quickadd::parse(t, today), quickadd::duration(t));
    });
    feed(&["2*(3+4)^2/sqrt(2)", "15% of 80", "-2^-3^2"], |t| drop(calc::eval(t).map(calc::show)));
    feed(&["Your code is 482 913", "Kod: 4829-13, ważny 5 minut", "G-482913 is your verification code"], |t| drop(codes::find(t)));
    feed(&["yt lo fi", "github.com/x?a=b", "wiki Łódź"], |t| {
        let _ = (search::score(t, "Visual Studio Code"), search::score("code", t), search::shortcut(t), search::as_url(t), search::encode(t));
    });
    let text = toml_of(&config::Config::default());
    feed(&[&text], |t| {
        let c = config::Config::parse(t);
        assert!(c.bar.order.contains(&config::Island::Apps) && (0.3..=0.95).contains(&c.look.tint));
    });
}

fn toml_of(c: &config::Config) -> String {
    let p = std::env::temp_dir().join(format!("hyalo-garbage-{}.toml", std::process::id()));
    c.save(&p).unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    let _ = std::fs::remove_file(p);
    t
}

#[test]
fn text_fields() {
    use edit::{Move, TextBox};
    let mut d = Dice(7);
    let mut t = TextBox::new("zażółć \u{1f600} gęślą\u{301} jaźń");
    for _ in 0..20_000 {
        let m = [Move::Left, Move::Right, Move::WordLeft, Move::WordRight, Move::Start, Move::End][d.roll(6)];
        match d.roll(6) {
            0 => t.insert(["a", "", "\u{1f600}\u{301}", "x y\nz", "ż"][d.roll(5)]),
            1 => t.delete(m),
            2 => t.place(d.roll(60), d.roll(2) == 0),
            3 => t.select_all(),
            _ => t.go(m, d.roll(2) == 0),
        }
        let (a, b) = t.selection();
        assert!(a <= b && b <= t.len());
        let _ = (t.selected(), t.before(b));
    }
}

#[test]
fn lyrics() {
    // Made-up lines only.
    feed(
        &[
            "[ti:Made Up]\n[ar:Nobody]\n[offset:+250]\n[00:01.00][00:31.50]Paper boats on a quiet lake\n[00:12.345]\n[01:02:03]Counting the slow trains",
            "[00:00.00]\n[00:05.5]Lanterns\n[offset:-1200]\n[99:59.99]End",
        ],
        |t| {
            let l = lyrics::parse_lrc(t);
            assert!(l.windows(2).all(|w| w[0].at <= w[1].at));
            for at in [-1.0, 0.0, 3.3, 1e9, f64::NAN] {
                let _ = lyrics::current(&l, at);
                let _ = lyrics::wait(&l, at, 1.0);
            }
        },
    );
    feed(
        &[
            r#"[{"trackName":"Paper Moon","artistName":"Glass Owls","albumName":"Night Ferry","duration":200.5,"instrumental":false,"plainLyrics":"A made-up line","syncedLyrics":"[00:01.00]A made-up line"}]"#,
        ],
        |t| {
            for f in lyrics::read_json(t) {
                let _ = lyrics::shown(&f, 200.0);
            }
        },
    );
    feed(&["Glass Owls - Paper Moon (Official Video) [HD] feat. Moth", "Ünïcode【MV】 - Remastered"], |t| {
        let _ = lyrics::clean_title(t, t);
        let _ = lyrics::clean_artist(t);
        let _ = lyrics::norm(t);
    });
}

#[test]
fn phone_requests() {
    use smooth_core::phone::{parse_head, range, route, Gate, Parse};
    let gate = Gate { key: "ABCDEFGHIJKLMNOPQRSTUVWXYZ", host: "192.168.1.5:50000" };
    feed(
        &[
            "GET /ABCDEFGHIJKLMNOPQRSTUVWXYZ/file/12 HTTP/1.1\r\nHost: 192.168.1.5:50000\r\nRange: bytes=100-200\r\nCookie: s=abc; t=1\r\n\r\n",
            "POST /ABCDEFGHIJKLMNOPQRSTUVWXYZ/up?name=Zdj%C4%99cie%20%5C..%5C1.jpg HTTP/1.1\r\nHost: 192.168.1.5:50000\r\nOrigin: http://192.168.1.5:50000\r\nContent-Length: 2147483648\r\n\r\n",
            "GET /ABCDEFGHIJKLMNOPQRSTUVWXYZ/ HTTP/1.0\r\nHost: 192.168.1.5:50000\r\nSec-Fetch-Site: same-origin\r\n\r\n",
        ],
        |t| {
            if let Parse::Done(h, used) = parse_head(t.as_bytes()) {
                assert!(used <= t.len());
                let _ = route(&h, &gate);
                let _ = h.length();
                let _ = h.cookie("s");
                let _ = range(h.header("range"), 1000);
            }
        },
    );
    for t in ["bytes=0-", "bytes=-5", "bytes=1-2", "bytes=10-5,6-7"] {
        feed(&[t], |r| {
            let _ = range(Some(r), 10);
        });
    }
}

#[test]
fn names_from_outside() {
    feed(&[r"..\..\Windows\System32\evil.dll", "CON.txt", "photo\u{202E}gpj.exe", "a/b/c:d*e?.pdf"], |n| {
        let c = smooth_core::names::clean(n);
        assert!(!c.is_empty() && c.chars().count() <= smooth_core::names::LONGEST && !c.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']), "{n:?} -> {c:?}");
        assert!(c != "." && c != "..");
    });
}

#[test]
fn tile_lines_and_hooks() {
    use smooth_core::tiles::{self, Board, Times, Tool};
    let mut b = Board::default();
    let mut n = 0u64;
    feed(
        &[
            r#"{"v":1,"op":"push","id":"deploy","title":"Deploying","detail":"Uploading","progress":0.4,"link":"https://x.dev/run/1"}"#,
            r#"{"v":1,"op":"done","id":"deploy","status":"failed","detail":"Exit code 3"}"#,
            r#"{"v":1,"op":"agent","tool":"claude","session":"s1","state":"permission","project":"Hyalo","doing":"Bash","ppid":4}"#,
            r#"{"v":1,"op":"run","id":"run-1","title":"cargo test"}"#,
        ],
        |s| {
            n += 1;
            if let Ok(m) = tiles::parse(s) {
                b.apply(n % 3, m, n, n % 2 == 0);
            }
            b.tick(n * 97, &Times::default());
            assert!(b.tiles.len() <= tiles::MAX_TILES);
        },
    );
    feed(
        &[
            r#"{"session_id":"abc","cwd":"D:\p\HYALO","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#,
            r#"{"conversationId":"c1","workspacePaths":["C:\code"],"hookEventName":"Stop","terminationReason":"ERROR"}"#,
            r#"{"hook_event_name":"on_session_end","session_id":"s","extra":{"completed":true}}"#,
        ],
        |s| {
            for t in Tool::ALL {
                if let Some(said) = tiles::hook(t, s, 1) {
                    // What a hook makes is always a line that is taken back as it was.
                    let line = tiles::Msg::Agent(said).line();
                    assert!(tiles::parse(&line).is_ok(), "{line}");
                }
            }
        },
    );
    feed(&["{\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"say\"}]}\n    ]\n  }\n}\n", "hooks:\n  pre_tool_call:\n    - command: \"a.sh\"\n"], |s| {
        for t in Tool::ALL {
            if let Ok((after, _, made)) = smooth_core::hookfile::connect(t, s, "C:/h/hyaloctl.exe hook claude") {
                // Whatever went in comes out again.
                let back = smooth_core::hookfile::disconnect(t, &after, &made).unwrap().unwrap_or(after.clone());
                assert!(!smooth_core::hookfile::connected(t, &back), "{t:?}\n{s:?}\n{back}");
            }
        }
    });
}
