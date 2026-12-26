//! The pet on the resting island (A4): what it does, and when. The compositor plays the whole script from
//! keyframes, so the program does nothing while it runs.

/// One picture of the pet. A walk is two steps; each picture exists facing right and facing left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Sit,
    Blink,
    StepA,
    StepB,
    Sleep,
    Happy,
}

/// How many pictures the strip has: the four awake poses both ways, then sleeping and happy.
pub const FRAMES: usize = 10;

/// The place of a pose in the strip.
pub fn frame(p: Pose, left: bool) -> usize {
    let turn = if left { 4 } else { 0 };
    match p {
        Pose::Sit => turn,
        Pose::Blink => 1 + turn,
        Pose::StepA => 2 + turn,
        Pose::StepB => 3 + turn,
        Pose::Sleep => 8,
        Pose::Happy => 9,
    }
}

/// A pose and its facing, from a place in the strip.
pub fn pose_of(n: usize) -> (Pose, bool) {
    match n {
        8 => (Pose::Sleep, false),
        9 => (Pose::Happy, false),
        n => ([Pose::Sit, Pose::Blink, Pose::StepA, Pose::StepB][n % 4], n >= 4),
    }
}

/// Keyframes for the whole time the pet is awake, ending asleep. Times in seconds from the start.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    /// From this time on, this picture.
    pub frames: Vec<(f32, usize)>,
    /// At this time, this far from the left of its room; it walks in a straight line between two of them.
    pub moves: Vec<(f32, f32)>,
    /// When the last keyframe is: from then on it sleeps.
    pub length: f32,
}

/// One round of an awake pet: long pauses, a blink now and then, a short walk across its room and back.
const ROUND: f32 = 50.0;
/// Rounds before it falls asleep.
const ROUNDS: usize = 4;
/// How long a walk across takes.
const WALK: f32 = 2.0;
/// How long a step is.
const STEP: f32 = 0.25;
/// How long the eyes stay shut in a blink.
const BLINK: f32 = 0.15;
/// How long it is happy after a click.
pub const HAPPY: f32 = 0.9;

/// The script of a day: `room` is how far it can walk; `happy` starts it with a small reaction to a click.
pub fn day(room: f32, happy: bool) -> Script {
    let mut s = Script { frames: vec![], moves: vec![], length: 0.0 };
    let mut t = 0.0;
    if happy {
        s.frames.push((0.0, frame(Pose::Happy, false)));
        t = HAPPY;
    }
    s.moves.push((0.0, 0.0));
    let room = room.max(0.0);
    for _ in 0..ROUNDS {
        let at = |dt: f32| t + dt;
        s.frames.push((at(0.0), frame(Pose::Sit, false)));
        blink(&mut s, at(5.0), false);
        if room > 1.0 {
            walk(&mut s, at(12.0), 0.0, room);
            blink(&mut s, at(19.0), false);
            s.frames.push((at(24.0), frame(Pose::Sit, true)));
            walk(&mut s, at(27.0), room, 0.0);
            blink(&mut s, at(34.0), true);
            s.frames.push((at(38.0), frame(Pose::Sit, false)));
        } else {
            blink(&mut s, at(19.0), false);
            blink(&mut s, at(31.0), false);
        }
        t += ROUND;
    }
    s.frames.push((t, frame(Pose::Sleep, false)));
    s.length = t;
    s
}

fn blink(s: &mut Script, t: f32, left: bool) {
    s.frames.push((t, frame(Pose::Blink, left)));
    s.frames.push((t + BLINK, frame(Pose::Sit, left)));
}

fn walk(s: &mut Script, t: f32, from: f32, to: f32) {
    let left = to < from;
    let steps = (WALK / STEP) as usize;
    for k in 0..steps {
        s.frames.push((t + k as f32 * STEP, frame(if k % 2 == 0 { Pose::StepA } else { Pose::StepB }, left)));
    }
    s.frames.push((t + WALK, frame(Pose::Sit, left)));
    s.moves.push((t, from));
    s.moves.push((t + WALK, to));
}

/// The share of its waking time the pet is moving at all: walking or blinking.
pub fn busy(s: &Script) -> f32 {
    let walking: f32 = s.moves.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0 - w[0].0).sum();
    let blinks = s.frames.iter().filter(|f| pose_of(f.1).0 == Pose::Blink).count() as f32 * BLINK;
    (walking + blinks) / s.length.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_has_one_place() {
        for n in 0..FRAMES {
            let (p, left) = pose_of(n);
            assert_eq!(frame(p, left), n, "{n}");
        }
    }

    #[test]
    fn a_day_runs_forward_stays_in_its_room_and_ends_asleep() {
        for happy in [false, true] {
            for room in [0.0, 30.0, 80.0] {
                let s = day(room, happy);
                assert!(s.frames.windows(2).all(|w| w[0].0 < w[1].0), "frames go forward ({room}, {happy})");
                assert!(s.moves.windows(2).all(|w| w[0].0 < w[1].0), "moves go forward ({room}, {happy})");
                assert!(s.moves.iter().all(|m| (0.0..=room.max(0.0)).contains(&m.1)));
                assert_eq!(s.frames.last().map(|f| f.1), Some(frame(Pose::Sleep, false)));
                assert!(s.frames.iter().all(|f| f.0 <= s.length));
                assert!(s.frames.iter().all(|f| f.1 < FRAMES));
                // Long pauses: it moves less than a tenth of the time.
                assert!(busy(&s) < 0.1, "busy {} ({room})", busy(&s));
            }
        }
    }

    #[test]
    fn a_click_makes_it_happy_first() {
        let s = day(40.0, true);
        assert_eq!(s.frames[0], (0.0, frame(Pose::Happy, false)));
        assert!(s.frames[1].0 >= HAPPY);
        // It falls asleep after a few minutes, not at once and not never.
        assert!((120.0..=300.0).contains(&s.length));
    }
}
