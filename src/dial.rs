//! Turns cap movements into volume changes and output switches.
//! The limits come from movements recorded on a SpaceMouse Compact, in tests/fixtures/recorded-cap.csv:
//! a resting hand pushes down up to 207, a twist up to 90, and a real press reaches 350, the cap's maximum. `Firmness` sets where a press begins.

use crate::settings::{Firmness, Speed};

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
const PRESS_GAP_MS: u64 = 300;
/// The recorded presses last 190 to 370 ms.
const HOLD_MS: u64 = 600;
/// The cap reports about every 20 ms while it moves; a longer gap must not turn into a volume jump.
const MAX_STEP_MS: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { /** Percent to add to the volume. */ Volume(f32), SwitchOutput, /** The cap was held down: mute, or end the mute. */ ToggleMute }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion { /** Downwards is positive. */ Push(i16), /** Clockwise is positive. */ Twist(i16) }

#[derive(Debug, Default)]
pub struct Dial {
    speed: Speed,
    firmness: Firmness,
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
    /// The cap was in use in a 3D program: nothing counts until it has been back at its centre for a moment.
    blocked: bool,
}

impl Dial {
    pub fn set_feel(&mut self, speed: Speed, firmness: Firmness) { (self.speed, self.firmness) = (speed, firmness); }

    /// `suspended`: a 3D program is in front, or CapDial is paused.
    pub fn moved(&mut self, now: u64, motion: Motion, suspended: bool) -> Option<Action> {
        // Looked at before this movement: a cap left alone goes quiet, so the time at its centre only shows afterwards.
        if self.blocked && !suspended && self.centred_since.is_some_and(|t| now.saturating_sub(t) >= SETTLE_MS) {
            self.blocked = false;
            self.held = false;
        }
        let step = match motion {
            Motion::Push(v) => { self.push = v; None }
            Motion::Twist(v) => {
                self.twist = v;
                let last = self.twist_at.replace(now);
                Some(last.map_or(0, |t| now.saturating_sub(t)).min(MAX_STEP_MS))
            }
        };
        if self.twist.abs() < TWIST_DEAD { self.twist_still_since.get_or_insert(now); } else { self.twist_still_since = None; }
        if self.twist.abs() < TWIST_DEAD && self.push < PUSH_CENTRED { self.centred_since.get_or_insert(now); } else { self.centred_since = None; }
        let still = self.twist_still_since.is_some_and(|t| now.saturating_sub(t) >= SETTLE_MS);
        if still { self.twisting = false; }

        if suspended {
            self.blocked = true;
            self.twisting = false;
            self.undecided = false;
        }
        if self.blocked { return None; }

        if self.push >= self.firmness.push() && !self.held {
            self.held = true;
            let too_soon = self.pressed_at.is_some_and(|t| now.saturating_sub(t) < PRESS_GAP_MS);
            if self.twisting || too_soon { return None; }
            self.pressed_at = Some(now);
            self.undecided = true;
        }
        let released = self.push < PRESS_RELEASED;
        if released { self.held = false; }
        if self.undecided {
            let long = self.pressed_at.is_some_and(|t| now.saturating_sub(t) >= HOLD_MS);
            if long || released {
                self.undecided = false;
                return Some(if long { Action::ToggleMute } else { Action::SwitchOutput });
            }
        }

        let step = step?;
        if self.twist.abs() < TWIST_DEAD || (self.held && !self.twisting) { return None; }
        self.twisting = true;
        let amount = ((self.twist.unsigned_abs() as f32 - TWIST_DEAD as f32) / (FULL - TWIST_DEAD as f32)).clamp(0.0, 1.0);
        let speed = (SLOW + (FAST - SLOW) * amount * amount) * self.speed.factor();
        Some(Action::Volume(speed * step as f32 / 1000.0 * self.twist.signum() as f32))
    }
}
