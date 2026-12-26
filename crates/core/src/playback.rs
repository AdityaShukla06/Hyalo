//! When the live wallpaper plays, pauses or stops, per screen. No Windows here; the shell feeds in what it hears
//! from window events, the session and the power state, and asks again at the time this module names.
//!
//! - Unseen (covered, full screen, locked, display off, remote session, battery saver, on battery if wanted):
//!   keep playing for a second, so that switching windows does not make it stutter, then pause.
//! - Seen again: play at once.
//! - Paused for a minute: stop, which ends the host process so its memory goes back to zero.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Play,
    Pause,
    Stop,
}

/// What holds for every screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct System {
    pub locked: bool,
    pub display_off: bool,
    pub remote: bool,
    pub saver: bool,
    pub on_battery: bool,
    /// The user wants it paused on battery (on in Lite and Balanced, off in Full).
    pub pause_on_battery: bool,
}

/// What holds for one screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// A window covers its working area.
    pub covered: bool,
    /// Something runs full screen on it.
    pub fullscreen: bool,
}

pub fn unseen(sys: &System, s: &Screen) -> bool {
    sys.locked || sys.display_off || sys.remote || sys.saver || (sys.on_battery && sys.pause_on_battery) || s.covered || s.fullscreen
}

/// Wait this long before pausing.
pub const PAUSE_AFTER: u64 = 1000;
/// Stop after being paused this long.
pub const STOP_AFTER: u64 = 60_000;

/// Remembers since when a screen has been unseen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    since: Option<u64>,
}

impl Timer {
    /// What to do now (`now` in milliseconds), and when to ask again if nothing else happens.
    pub fn decide(&mut self, unseen: bool, now: u64) -> (Run, Option<u64>) {
        if !unseen {
            self.since = None;
            return (Run::Play, None);
        }
        let since = *self.since.get_or_insert(now);
        let t = now.saturating_sub(since);
        if t < PAUSE_AFTER {
            (Run::Play, Some(since + PAUSE_AFTER))
        } else if t < PAUSE_AFTER + STOP_AFTER {
            (Run::Pause, Some(since + PAUSE_AFTER + STOP_AFTER))
        } else {
            (Run::Stop, None)
        }
    }
}

/// The host is needed while any screen is not stopped.
pub fn host_needed(runs: &[Run]) -> bool {
    runs.iter().any(|r| *r != Run::Stop)
}

/// Whether a window (x, y, width, height) covers nearly all of a screen's working area.
pub fn covers(win: [i32; 4], area: [i32; 4]) -> bool {
    let (l, t) = (win[0].max(area[0]), win[1].max(area[1]));
    let (r, b) = ((win[0] + win[2]).min(area[0] + area[2]), (win[1] + win[3]).min(area[1] + area[3]));
    if r <= l || b <= t || area[2] <= 0 || area[3] <= 0 {
        return false;
    }
    let shared = (r - l) as i64 * (b - t) as i64;
    shared * 100 >= area[2] as i64 * area[3] as i64 * 95
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_makes_it_unseen() {
        let free = System::default();
        let open = Screen::default();
        let cases: [(System, Screen, bool, &str); 10] = [
            (free, open, false, "nothing in the way"),
            (free, Screen { covered: true, ..open }, true, "a window covers it"),
            (free, Screen { fullscreen: true, ..open }, true, "full screen"),
            (System { locked: true, ..free }, open, true, "locked"),
            (System { display_off: true, ..free }, open, true, "display off"),
            (System { remote: true, ..free }, open, true, "remote session"),
            (System { saver: true, ..free }, open, true, "battery saver"),
            (System { on_battery: true, ..free }, open, false, "on battery, not wanted"),
            (System { on_battery: true, pause_on_battery: true, ..free }, open, true, "on battery, wanted"),
            (System { pause_on_battery: true, ..free }, open, false, "plugged in"),
        ];
        for (sys, s, want, name) in cases {
            assert_eq!(unseen(&sys, &s), want, "{name}");
        }
    }

    #[test]
    fn waits_a_second_resumes_at_once_stops_after_a_minute() {
        let mut t = Timer::default();
        // (unseen, time in ms, what, when to ask again)
        let steps: [(bool, u64, Run, Option<u64>); 9] = [
            (false, 0, Run::Play, None),
            (true, 1000, Run::Play, Some(2000)),
            (true, 1500, Run::Play, Some(2000)),
            (false, 1600, Run::Play, None), // switched back within the second: never paused
            (true, 5000, Run::Play, Some(6000)),
            (true, 6000, Run::Pause, Some(66_000)),
            (true, 30_000, Run::Pause, Some(66_000)),
            (true, 66_000, Run::Stop, None),
            (false, 70_000, Run::Play, None), // seen again: play at once, the shell starts the host
        ];
        for (i, (unseen, now, run, next)) in steps.into_iter().enumerate() {
            assert_eq!(t.decide(unseen, now), (run, next), "step {i} at {now} ms");
        }
    }

    #[test]
    fn host_lives_while_any_screen_needs_it() {
        assert!(host_needed(&[Run::Stop, Run::Pause]));
        assert!(host_needed(&[Run::Play]));
        assert!(!host_needed(&[Run::Stop, Run::Stop]));
        assert!(!host_needed(&[]));
    }

    #[test]
    fn covering_means_nearly_all() {
        let area = [0, 0, 1920, 1032];
        assert!(covers([0, 0, 1920, 1032], area), "maximised");
        assert!(covers([-8, -8, 1936, 1048], area), "maximised with its invisible frame");
        assert!(covers([0, 0, 1920, 1080], area), "full screen");
        assert!(!covers([100, 100, 1200, 800], area), "a window in the middle");
        assert!(!covers([0, 0, 960, 1032], area), "snapped to one half");
        assert!(!covers([1920, 0, 1920, 1080], area), "on the next screen");
        assert!(covers([1920, 0, 2560, 1400], [1920, 0, 2560, 1400]), "a second screen");
    }
}
