//! Turns cap movements into volume changes, presses and tilts.
//! The limits come from movements recorded on a SpaceMouse Compact, in tests/fixtures/recorded-cap.csv:
//! a resting hand pushes down up to 207, a twist up to 90, and a real press reaches 350, the cap's maximum. `Firmness` sets where a press begins.

use crate::settings::{Controls, Firmness, Operation, Pair, Settings, Speed};

/// Above a resting hand, so the next press works without lifting the hand off.
const PRESS_RELEASED: i16 = 230;
/// Below this the cap counts as back up after leaving a 3D program.
const PUSH_CENTRED: i16 = 100;
const TWIST_DEAD: i16 = 30;
const FULL: f32 = 350.0;
/// Percent per second for the smallest and the fullest twist.
const SLOW: f32 = 4.0;
const FAST: f32 = 60.0;
const SETTLE_MS: u64 = 150;
/// From the start of one press to the next; anything faster is the cap bouncing.
const PRESS_GAP_MS: u64 = 120;
/// Resting, pressing and twisting tilt the cap up to 89 either way, and it swings to 114 when let go. Its maximum is 350.
const TILT_SIDEWAYS: i16 = 140;
const TILT_FRONT: i16 = 200;
const TILT_BACK: i16 = 100;
/// A tilt held this long starts repeating, this often.
const REPEAT_AFTER_MS: u64 = 500;
const REPEAT_EVERY_MS: u64 = 250;
/// The cap reports about every 20 ms while it moves; a longer gap must not turn into a volume jump.
const MAX_STEP_MS: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { /** Percent to add to the volume. */ Volume(f32), /** A short press was let go. It may still turn out to be the first half of a double press. */ Press, /** The second press went down, after a `Press`. */ DoublePress, /** The cap was held down. */ Hold, Button(Button), /** The cap was tilted, or with `again` is still being held that way. */ Tilt { to: Direction, again: bool } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Left, Right, Forward, Back }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button { Left, Right }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion { /** Downwards is positive. */ Push(i16), /** Clockwise is positive. */ Twist(i16), /** To the right is positive for `side`, away from you for `front`. */ Tilt { side: i16, front: i16 }, /** The side buttons that are down, one bit each. */ Buttons(u8) }

#[derive(Debug)]
pub struct Dial {
    speed: Speed,
    firmness: Firmness,
    /// 0 when a double press does nothing, so that every press counts by itself.
    double_ms: u64,
    hold_ms: u64,
    buttons: u8,
    push: i16,
    twist: i16,
    twist_at: Option<u64>,
    twist_still_since: Option<u64>,
    centred_since: Option<u64>,
    twisting: bool,
    /// The cap is down after a press, or was pushed during a twist: nothing counts until it is back up.
    held: bool,
    pressed_at: Option<u64>,
    /// The press has not yet turned out to be a short one or a hold.
    undecided: bool,
    /// When a short press was let go, while a second one can still make it a double press.
    let_go_at: Option<u64>,
    tilt_on: bool,
    side: i16,
    front: i16,
    /// Which way it was tilted and when that repeats: nothing else counts until the cap is upright again.
    tilted: Option<(Direction, u64)>,
    /// The cap was in use in a 3D program: nothing counts until it has been back at its centre for a moment.
    blocked: bool,
}

impl Default for Dial {
    fn default() -> Self {
        let Controls { double_press_ms: double_ms, hold_ms, .. } = Controls::default();
        Self {
            double_ms, hold_ms, buttons: 0,
            speed: Speed::default(), firmness: Firmness::default(), push: 0, twist: 0, twist_at: None, twist_still_since: None, centred_since: None,
            twisting: false, held: false, pressed_at: None, undecided: false, let_go_at: None, tilt_on: true, side: 0, front: 0, tilted: None, blocked: false,
        }
    }
}

impl Dial {
    pub fn apply(&mut self, settings: &Settings) {
        let controls = &settings.controls;
        self.set_feel(settings.speed, settings.firmness);
        self.set_tilt(controls.youtube || controls.tilt_sideways != Pair::Nothing || controls.tilt_front != Pair::Nothing);
        self.double_ms = if controls.double_press == Operation::Nothing { 0 } else { controls.double_press_ms };
        self.hold_ms = controls.hold_ms;
    }

    pub fn set_feel(&mut self, speed: Speed, firmness: Firmness) { (self.speed, self.firmness) = (speed, firmness); }

    pub fn set_tilt(&mut self, on: bool) { (self.tilt_on, self.side, self.front) = (on, 0, 0); }

    fn lean(&self) -> i16 { self.side.saturating_abs().max(self.front.saturating_abs()) }

    fn direction(&self) -> Direction {
        // Sideways gets 63 degrees to each side, forward and back 27: the SpaceMouse is seldom quite straight on the desk,
        // and a chapter skipped by mistake is worse than five seconds.
        if self.side.unsigned_abs() as u32 * 2 >= self.front.unsigned_abs() as u32 {
            if self.side > 0 { Direction::Right } else { Direction::Left }
        } else if self.front > 0 { Direction::Forward } else { Direction::Back }
    }

    fn tilted_enough(&self) -> bool {
        match self.direction() {
            // The second part keeps a forward tilt that starts out slanted from counting as sideways.
            Direction::Left | Direction::Right => self.lean() >= TILT_SIDEWAYS && self.side.saturating_abs() >= TILT_BACK,
            Direction::Forward | Direction::Back => self.lean() >= TILT_FRONT,
        }
    }

    fn towards(&self, to: Direction) -> i16 {
        match to {
            Direction::Right => self.side,
            Direction::Left => self.side.saturating_neg(),
            Direction::Forward => self.front,
            Direction::Back => self.front.saturating_neg(),
        }
    }

    /// `suspended`: a 3D program is in front, or CapDial is paused.
    pub fn moved(&mut self, now: u64, motion: Motion, suspended: bool) -> Option<Action> {
        if let Motion::Buttons(down) = motion {
            let new = down & !std::mem::replace(&mut self.buttons, down);
            let button = if new & 1 != 0 { Button::Left } else { Button::Right };
            return (new & 3 != 0 && !suspended).then_some(Action::Button(button));
        }
        // Looked at before this movement: a cap left alone goes quiet, so the time at its centre only shows afterwards.
        if self.blocked && !suspended && self.centred_since.is_some_and(|t| now.saturating_sub(t) >= SETTLE_MS) {
            self.blocked = false;
            self.held = false;
        }
        let step = match motion {
            Motion::Buttons(_) => return None,
            Motion::Push(v) => { self.push = v; None }
            Motion::Tilt { side, front } => {
                if self.tilt_on { (self.side, self.front) = (side, front); }
                // Judged with the twist of the same report, which follows.
                return None;
            }
            Motion::Twist(v) => {
                self.twist = v;
                let last = self.twist_at.replace(now);
                Some(last.map_or(0, |t| now.saturating_sub(t)).min(MAX_STEP_MS))
            }
        };
        if self.twist.abs() < TWIST_DEAD { self.twist_still_since.get_or_insert(now); } else { self.twist_still_since = None; }
        if self.twist.abs() < TWIST_DEAD && self.push < PUSH_CENTRED && self.lean() < TILT_BACK { self.centred_since.get_or_insert(now); } else { self.centred_since = None; }
        let still = self.twist_still_since.is_some_and(|t| now.saturating_sub(t) >= SETTLE_MS);
        if still { self.twisting = false; }

        if suspended {
            self.blocked = true;
            self.twisting = false;
            self.undecided = false;
            self.let_go_at = None;
        }
        if self.blocked { return None; }

        let lean = self.lean();
        if lean < TILT_BACK { self.tilted = None; }
        let used_up = self.held && !self.undecided;
        let tilts = self.tilted.is_none() && !used_up && self.tilted_enough() && lean > self.twist.abs();
        if tilts { self.tilted = Some((self.direction(), now + REPEAT_AFTER_MS)); }
        if let Some((to, repeats_at)) = self.tilted {
            self.undecided = false;
            self.let_go_at = None;
            self.twisting = false;
            self.held = self.push >= PRESS_RELEASED;
            let again = now >= repeats_at && self.tilted_enough() && self.towards(to) > 0;
            if again { self.tilted = Some((to, now + REPEAT_EVERY_MS)); }
            return (tilts || again).then_some(Action::Tilt { to, again });
        }

        if self.push >= self.firmness.push() && !self.held {
            self.held = true;
            let too_soon = self.pressed_at.is_some_and(|t| now.saturating_sub(t) < PRESS_GAP_MS);
            if self.twisting || too_soon { return None; }
            self.pressed_at = Some(now);
            if self.let_go_at.take().is_some_and(|t| now.saturating_sub(t) < self.double_ms) { return Some(Action::DoublePress); }
            self.undecided = true;
        }
        let released = self.push < PRESS_RELEASED;
        if released { self.held = false; }
        if self.undecided {
            let long = self.pressed_at.is_some_and(|t| now.saturating_sub(t) >= self.hold_ms);
            if long || released {
                self.undecided = false;
                if long { return Some(Action::Hold); }
                self.let_go_at = Some(now);
                return Some(Action::Press);
            }
        }

        let step = step?;
        // On its way to a tilt, which turns the cap a little too.
        if lean >= TILT_BACK && lean > self.twist.abs() { return None; }
        if self.twist.abs() < TWIST_DEAD || (self.held && !self.twisting) { return None; }
        self.twisting = true;
        self.let_go_at = None;
        let amount = ((self.twist.unsigned_abs() as f32 - TWIST_DEAD as f32) / (FULL - TWIST_DEAD as f32)).clamp(0.0, 1.0);
        let speed = (SLOW + (FAST - SLOW) * amount * amount) * self.speed.factor();
        Some(Action::Volume(speed * step as f32 / 1000.0 * self.twist.signum() as f32))
    }
}
