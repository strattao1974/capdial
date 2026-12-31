use capdial::dial::{Action, Button, Dial, Direction, Motion};
use capdial::settings::{Controls, Firmness, Operation, Pair, Settings, Speed};

/// (time, motion) of one step of the recording made on 2026-12-31.
fn recorded(step: &str) -> Vec<(u64, Motion)> {
    include_str!("fixtures/recorded-cap.csv").lines().skip(1).map(|l| l.trim().split(',').collect::<Vec<_>>())
        .filter(|c| c[1] == step)
        .flat_map(|c| {
            let axis = |n: usize| c[n].parse::<i16>().unwrap();
            let motions = if c[2] == "1" { vec![Motion::Push(axis(6))] } else { vec![Motion::Tilt { side: -axis(8), front: -axis(7) }, Motion::Twist(axis(9))] };
            let t = c[0].parse().unwrap();
            motions.into_iter().map(move |m| (t, m))
        })
        .collect()
}

fn play(step: &str) -> (usize, f32, f32) { play_with(step, Speed::Normal, Firmness::Normal) }

fn play_with(step: &str, speed: Speed, firmness: Firmness) -> (usize, f32, f32) {
    let mut dial = Dial::default();
    dial.set_feel(speed, firmness);
    let (mut presses, mut up, mut down) = (0, 0.0, 0.0);
    for (t, m) in recorded(step) {
        match dial.moved(t, m, false) {
            Some(Action::Press) => presses += 1,
            Some(Action::Volume(v)) if v > 0.0 => up += v,
            Some(Action::Volume(v)) => down -= v,
            Some(other) => panic!("{other:?} at {t} ms of {step}"),
            None => {}
        }
    }
    (presses, up, down)
}

/// Sends push and twist every 20 ms from `from` to `to`; returns what happened.
fn hold(dial: &mut Dial, from: u64, to: u64, push: i16, twist: i16, suspended: bool) -> Vec<Action> {
    (from..to).step_by(20).flat_map(|t| [(t, Motion::Push(push)), (t, Motion::Twist(twist))]).filter_map(|(t, m)| dial.moved(t, m, suspended)).collect()
}

/// A short press that starts at `from`, and its release.
fn press(dial: &mut Dial, from: u64) -> Vec<Action> { [hold(dial, from, from + 200, 350, 0, false), hold(dial, from + 200, from + 400, 0, 0, false)].concat() }

fn presses(a: &[Action]) -> usize { a.iter().filter(|a| **a == Action::Press).count() }

#[test]
fn a_resting_hand_does_nothing() { assert_eq!(play("rest"), (0, 0.0, 0.0)); }

#[test]
fn every_full_press_counts_once_and_leaves_the_volume_alone() { assert_eq!(play("press"), (7, 0.0, 0.0)); }

#[test]
fn twisting_changes_the_volume_both_ways_and_never_counts_as_a_press() {
    let (presses, up, down) = play("twist");
    assert_eq!(presses, 0);
    assert!(up > 40.0 && down > 40.0, "up {up} down {down}");
}

#[test]
fn twists_and_presses_in_turn_are_told_apart() {
    let (presses, up, down) = play("both");
    assert_eq!(presses, 5);
    assert!(up > 5.0 && down > 5.0, "up {up} down {down}");
}

#[test]
fn a_small_twist_is_much_slower_than_a_full_one() {
    let total = |twist| hold(&mut Dial::default(), 0, 1000, 0, twist, false).iter().map(|a| if let Action::Volume(v) = a { *v } else { 0.0 }).sum::<f32>();
    assert!((3.0..6.0).contains(&total(60)), "{}", total(60));
    assert!((55.0..61.0).contains(&total(350)), "{}", total(350));
    assert!(total(-350) < -55.0);
}

#[test]
fn a_short_press_counts_when_it_is_let_go() {
    let mut d = Dial::default();
    assert!(hold(&mut d, 0, 400, 350, 0, false).is_empty());
    assert_eq!(hold(&mut d, 400, 1000, 0, 0, false), [Action::Press]);
}

#[test]
fn a_second_press_soon_after_counts_as_soon_as_it_goes_down() {
    let mut d = Dial::default();
    assert_eq!(press(&mut d, 0), [Action::Press]);
    assert_eq!(hold(&mut d, 400, 420, 350, 0, false), [Action::DoublePress]);
    assert!(hold(&mut d, 420, 2000, 350, 0, false).is_empty(), "holding the second press must not mute");
    assert!(hold(&mut d, 2000, 2200, 0, 0, false).is_empty());
    assert_eq!(press(&mut d, 2200), [Action::Press], "a third press starts over");
}

#[test]
fn a_quick_double_press_counts() {
    let mut d = Dial::default();
    assert_eq!(hold(&mut d, 0, 80, 350, 0, false), []);
    assert_eq!(hold(&mut d, 80, 140, 0, 0, false), [Action::Press]);
    assert_eq!(hold(&mut d, 140, 220, 350, 0, false), [Action::DoublePress]);
}

#[test]
fn a_later_second_press_is_a_press_of_its_own() {
    let mut d = Dial::default();
    assert_eq!(press(&mut d, 0), [Action::Press]);
    hold(&mut d, 400, 600, 0, 0, false);
    assert_eq!(press(&mut d, 600), [Action::Press]);
}

#[test]
fn a_3d_program_a_tilt_or_a_hold_in_between_breaks_up_a_double_press() {
    let mut d = Dial::default();
    press(&mut d, 0);
    hold(&mut d, 400, 420, 0, 0, true);
    hold(&mut d, 420, 580, 0, 0, false);
    assert_eq!(press(&mut d, 580), [Action::Press]);

    let mut d = Dial::default();
    press(&mut d, 0);
    assert_eq!(tilt(&mut d, 400, 440, 300, 0, (0, 0)), [RIGHT]);
    tilt(&mut d, 440, 480, 0, 0, (0, 0));
    assert_eq!(press(&mut d, 480), [Action::Press]);

    let mut d = Dial::default();
    assert_eq!(hold(&mut d, 0, 800, 350, 0, false), [Action::Hold]);
    hold(&mut d, 800, 900, 0, 0, false);
    assert_eq!(press(&mut d, 900), [Action::Press]);
}

#[test]
fn holding_the_cap_down_is_not_a_short_press() {
    let mut d = Dial::default();
    assert!(hold(&mut d, 0, 600, 350, 0, false).is_empty());
    assert_eq!(hold(&mut d, 600, 3000, 350, 0, false), [Action::Hold]);
    assert!(hold(&mut d, 3000, 3400, 0, 0, false).is_empty());
    assert_eq!(press(&mut d, 3400), [Action::Press]);
}

#[test]
fn a_press_is_dropped_when_a_3d_program_comes_to_the_front() {
    let mut d = Dial::default();
    hold(&mut d, 0, 200, 350, 0, false);
    assert!(hold(&mut d, 200, 1000, 350, 0, true).is_empty());
    assert!(hold(&mut d, 1000, 1500, 0, 0, false).is_empty());
}

#[test]
fn pushing_down_during_a_twist_does_not_count_even_after_the_twist_ends() {
    let mut d = Dial::default();
    hold(&mut d, 0, 400, 0, 300, false);
    assert_eq!(presses(&hold(&mut d, 400, 600, 350, 300, false)), 0);
    assert_eq!(presses(&hold(&mut d, 600, 1200, 350, 0, false)), 0);
    hold(&mut d, 1200, 1500, 0, 0, false);
    assert_eq!(presses(&press(&mut d, 1500)), 1);
}

#[test]
fn nothing_happens_while_a_3d_program_is_in_front() {
    let mut d = Dial::default();
    assert!(hold(&mut d, 0, 1000, 350, 0, true).is_empty());
    assert!(hold(&mut d, 1000, 2000, 0, 350, true).is_empty());
}

#[test]
fn a_movement_started_in_a_3d_program_is_ignored_until_the_cap_is_let_go() {
    for (push, twist) in [(0, 350), (350, 0)] {
        let mut d = Dial::default();
        hold(&mut d, 0, 500, push, twist, true);
        assert!(hold(&mut d, 500, 1500, push, twist, false).is_empty());
        hold(&mut d, 1500, 1800, 0, 0, false);
        let after = [hold(&mut d, 1800, 2000, push, twist, false), hold(&mut d, 2000, 2200, 0, 0, false)].concat();
        assert!(!after.is_empty());
    }
}

#[test]
fn works_at_once_after_a_3d_program_if_the_cap_was_left_alone() {
    let mut d = Dial::default();
    hold(&mut d, 0, 500, 0, 350, true);
    // The cap goes quiet once centred, so the next report can come much later.
    d.moved(500, Motion::Push(0), true);
    d.moved(500, Motion::Twist(0), true);
    assert_eq!(presses(&press(&mut d, 60_000)), 1);
}

#[test]
fn every_firmness_tells_the_recorded_presses_from_a_resting_hand() {
    for firmness in [Firmness::Light, Firmness::Normal, Firmness::Firm] {
        assert_eq!(play_with("rest", Speed::Fast, firmness), (0, 0.0, 0.0), "{firmness:?}");
        assert_eq!(play_with("press", Speed::Fast, firmness), (7, 0.0, 0.0), "{firmness:?}");
        assert_eq!(play_with("twist", Speed::Fast, firmness).0, 0, "{firmness:?}");
    }
}

#[test]
fn speed_changes_how_far_the_same_twist_goes() {
    let up = |speed| play_with("twist", speed, Firmness::Normal).1;
    assert!(up(Speed::Slow) < up(Speed::Normal) * 0.6 && up(Speed::Fast) > up(Speed::Normal) * 1.7);
}

/// Tilts every 20 ms from `from` to `to` with the push and twist that come along; returns what happened.
fn tilt(dial: &mut Dial, from: u64, to: u64, side: i16, front: i16, (push, twist): (i16, i16)) -> Vec<Action> {
    (from..to).step_by(20)
        .flat_map(|t| [(t, Motion::Push(push)), (t, Motion::Tilt { side, front }), (t, Motion::Twist(twist))])
        .filter_map(|(t, m)| dial.moved(t, m, false)).collect()
}

const RIGHT: Action = Action::Tilt { to: Direction::Right, again: false };
const LEFT: Action = Action::Tilt { to: Direction::Left, again: false };

/// Leaves out what comes from holding a tilt.
fn first(actions: Vec<Action>) -> Vec<Action> { actions.into_iter().filter(|a| !matches!(a, Action::Tilt { again: true, .. })).collect() }

#[test]
fn a_tilt_counts_once_until_the_cap_is_back() {
    let mut d = Dial::default();
    assert_eq!(first(tilt(&mut d, 0, 2000, 300, 0, (0, 0))), [RIGHT]);
    assert!(tilt(&mut d, 2000, 2200, 120, 0, (0, 0)).is_empty());
    assert!(first(tilt(&mut d, 2200, 2400, 300, 0, (0, 0))).is_empty(), "it was not back yet");
    assert!(tilt(&mut d, 2400, 2600, 0, 0, (0, 0)).is_empty());
    assert_eq!(first(tilt(&mut d, 2600, 2800, -300, 0, (0, 0))), [LEFT]);
}

#[test]
fn a_slight_tilt_does_nothing() {
    for (side, front) in [(130, 0), (-130, 0), (0, 190), (0, -190), (90, 150)] {
        assert!(tilt(&mut Dial::default(), 0, 1000, side, front, (0, 0)).is_empty(), "{side} {front}");
    }
}

#[test]
fn sideways_takes_less_force_than_forward_and_back() {
    for (side, to) in [(150, Direction::Right), (-150, Direction::Left)] {
        let done = tilt(&mut Dial::default(), 0, 1000, side, 0, (0, 0));
        assert_eq!(done[..2], [Action::Tilt { to, again: false }, Action::Tilt { to, again: true }]);
    }
}

#[test]
fn sideways_has_much_more_room_than_forward_and_back() {
    // Degrees from straight to the right, towards the front.
    for (degrees, to) in [(0, Direction::Right), (55, Direction::Right), (-55, Direction::Right), (125, Direction::Left), (-125, Direction::Left), (90, Direction::Forward), (70, Direction::Forward), (110, Direction::Forward), (-90, Direction::Back), (-70, Direction::Back)] {
        let (sin, cos) = (degrees as f32).to_radians().sin_cos();
        let done = tilt(&mut Dial::default(), 0, 1000, (300.0 * cos) as i16, (300.0 * sin) as i16, (0, 0));
        assert_eq!(done[0], Action::Tilt { to, again: false }, "{degrees}");
        assert!(done.len() > 1 && done[1..].iter().all(|a| *a == Action::Tilt { to, again: true }), "{degrees}: {done:?}");
    }
}

#[test]
fn a_held_tilt_repeats_the_same_way_after_a_pause() {
    let again = Action::Tilt { to: Direction::Right, again: true };
    let mut d = Dial::default();
    assert_eq!(tilt(&mut d, 0, 480, 300, 0, (0, 0)), [RIGHT], "a short tilt is one step");
    let held = tilt(&mut d, 480, 2480, 300, 0, (0, 0));
    assert!((6..=8).contains(&held.len()) && held.iter().all(|a| *a == again), "{held:?}");
    assert!(tilt(&mut d, 2480, 3480, 120, 0, (0, 0)).is_empty(), "it is on its way back");
    let slanted = tilt(&mut d, 3480, 4480, 250, 300, (0, 0));
    assert!(!slanted.is_empty() && slanted.iter().all(|a| *a == again), "{slanted:?}");
}

#[test]
fn a_tilt_that_also_pushes_and_twists_is_only_a_tilt() {
    let mut d = Dial::default();
    assert_eq!(first(tilt(&mut d, 0, 1000, 300, 0, (350, 100))), [RIGHT]);
    assert!(tilt(&mut d, 1000, 1400, 0, 0, (0, 0)).is_empty());
    assert_eq!(press(&mut d, 1400), [Action::Press]);
}

#[test]
fn a_press_that_turns_into_a_tilt_does_nothing_else() {
    let mut d = Dial::default();
    hold(&mut d, 0, 100, 350, 0, false);
    assert_eq!(first(tilt(&mut d, 100, 1000, 300, 0, (350, 0))), [RIGHT]);
    assert!(tilt(&mut d, 1000, 1400, 0, 0, (0, 0)).is_empty());
}

#[test]
fn a_tilt_during_a_stronger_twist_is_ignored() {
    assert!(tilt(&mut Dial::default(), 0, 500, 250, 0, (0, 350)).iter().all(|a| matches!(a, Action::Volume(_))));
}

#[test]
fn a_tilt_begun_in_a_3d_program_is_ignored_until_the_cap_is_let_go() {
    let mut d = Dial::default();
    for t in (0..500).step_by(20) {
        for motion in [Motion::Tilt { side: 300, front: 0 }, Motion::Twist(0)] { assert_eq!(d.moved(t, motion, true), None); }
    }
    assert!(tilt(&mut d, 500, 1500, 300, 0, (0, 0)).is_empty());
    tilt(&mut d, 1500, 1800, 0, 0, (0, 0));
    assert_eq!(first(tilt(&mut d, 1800, 2000, 300, 0, (0, 0))), [RIGHT]);
}

#[test]
fn tilting_can_be_turned_off() {
    let mut d = Dial::default();
    d.set_tilt(false);
    assert!(tilt(&mut d, 0, 1000, 300, 0, (0, 0)).is_empty());
    assert_eq!(press(&mut d, 1000), [Action::Press]);
}

fn with(controls: Controls) -> Dial {
    let mut d = Dial::default();
    d.apply(&Settings { controls, ..Default::default() });
    d
}

#[test]
fn the_times_for_a_double_press_and_a_hold_can_be_chosen() {
    let mut d = with(Controls { double_press_ms: 800, hold_ms: 1000, ..Default::default() });
    assert_eq!(press(&mut d, 0), [Action::Press]);
    hold(&mut d, 400, 900, 0, 0, false);
    assert_eq!(hold(&mut d, 900, 920, 350, 0, false), [Action::DoublePress]);
    hold(&mut d, 920, 3000, 0, 0, false);
    assert!(hold(&mut d, 3000, 4000, 350, 0, false).is_empty());
    assert_eq!(hold(&mut d, 4000, 4100, 350, 0, false), [Action::Hold]);
}

#[test]
fn without_a_double_press_every_press_counts() {
    let mut d = with(Controls { double_press: Operation::Nothing, ..Default::default() });
    assert_eq!([press(&mut d, 0), press(&mut d, 400)].concat(), [Action::Press, Action::Press]);
}

#[test]
fn tilts_are_noticed_only_when_they_do_something() {
    let off = Controls { tilt_sideways: Pair::Nothing, tilt_front: Pair::Nothing, youtube: false, ..Default::default() };
    for (controls, count) in [(off.clone(), 0), (Controls { youtube: true, ..off.clone() }, 1), (Controls { tilt_front: Pair::Outputs, ..off }, 1)] {
        assert_eq!(tilt(&mut with(controls), 0, 200, 300, 0, (0, 0)).len(), count);
    }
}

#[test]
fn a_side_button_counts_once_when_it_goes_down() {
    let mut d = Dial::default();
    let mut to = |down, suspended| d.moved(0, Motion::Buttons(down), suspended);
    assert_eq!([to(1, false), to(1, false), to(3, false), to(0, false)], [Some(Action::Button(Button::Left)), None, Some(Action::Button(Button::Right)), None]);
    assert_eq!([to(1, true), to(1, false), to(0, false), to(4, false)], [None; 4], "pressed in a 3D program, or not a side button");
}
