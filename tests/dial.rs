use capdial::dial::{Action, Dial, Motion};
use capdial::settings::{Firmness, Speed};

/// (time, motion) of one step of the recording made on 2026-12-31.
fn recorded(step: &str) -> Vec<(u64, Motion)> {
    include_str!("fixtures/recorded-cap.csv").lines().skip(1).map(|l| l.trim().split(',').collect::<Vec<_>>())
        .filter(|c| c[1] == step)
        .map(|c| {
            let motion = if c[2] == "1" { Motion::Push(c[6].parse().unwrap()) } else { Motion::Twist(c[9].parse().unwrap()) };
            (c[0].parse().unwrap(), motion)
        })
        .collect()
}

fn play(step: &str) -> (usize, f32, f32) { play_with(step, Speed::Normal, Firmness::Normal) }

fn play_with(step: &str, speed: Speed, firmness: Firmness) -> (usize, f32, f32) {
    let mut dial = Dial::default();
    dial.set_feel(speed, firmness);
    let (mut switches, mut up, mut down) = (0, 0.0, 0.0);
    for (t, m) in recorded(step) {
        match dial.moved(t, m, false) {
            Some(Action::SwitchOutput) => switches += 1,
            Some(Action::ToggleMute) => panic!("muted at {t} ms of {step}"),
            Some(Action::Volume(v)) if v > 0.0 => up += v,
            Some(Action::Volume(v)) => down -= v,
            None => {}
        }
    }
    (switches, up, down)
}

/// Sends push and twist every 20 ms from `from` to `to`; returns what happened.
fn hold(dial: &mut Dial, from: u64, to: u64, push: i16, twist: i16, suspended: bool) -> Vec<Action> {
    (from..to).step_by(20).flat_map(|t| [(t, Motion::Push(push)), (t, Motion::Twist(twist))]).filter_map(|(t, m)| dial.moved(t, m, suspended)).collect()
}

/// A short press that starts at `from`, and its release.
fn press(dial: &mut Dial, from: u64) -> Vec<Action> { [hold(dial, from, from + 200, 350, 0, false), hold(dial, from + 200, from + 400, 0, 0, false)].concat() }

fn switches(a: &[Action]) -> usize { a.iter().filter(|a| **a == Action::SwitchOutput).count() }

#[test]
fn a_resting_hand_does_nothing() { assert_eq!(play("rest"), (0, 0.0, 0.0)); }

#[test]
fn every_full_press_switches_once_and_leaves_the_volume_alone() { assert_eq!(play("press"), (7, 0.0, 0.0)); }

#[test]
fn twisting_changes_the_volume_both_ways_and_never_switches() {
    let (switches, up, down) = play("twist");
    assert_eq!(switches, 0);
    assert!(up > 40.0 && down > 40.0, "up {up} down {down}");
}

#[test]
fn twists_and_presses_in_turn_are_told_apart() {
    let (switches, up, down) = play("both");
    assert_eq!(switches, 5);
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
fn a_short_press_switches_when_it_is_let_go() {
    let mut d = Dial::default();
    assert!(hold(&mut d, 0, 400, 350, 0, false).is_empty());
    assert_eq!(hold(&mut d, 400, 1000, 0, 0, false), [Action::SwitchOutput]);
}

#[test]
fn holding_the_cap_down_mutes_once_and_does_not_switch() {
    let mut d = Dial::default();
    assert!(hold(&mut d, 0, 600, 350, 0, false).is_empty());
    assert_eq!(hold(&mut d, 600, 3000, 350, 0, false), [Action::ToggleMute]);
    assert!(hold(&mut d, 3000, 3400, 0, 0, false).is_empty());
    assert_eq!(press(&mut d, 3400), [Action::SwitchOutput]);
}

#[test]
fn a_press_is_dropped_when_a_3d_program_comes_to_the_front() {
    let mut d = Dial::default();
    hold(&mut d, 0, 200, 350, 0, false);
    assert!(hold(&mut d, 200, 1000, 350, 0, true).is_empty());
    assert!(hold(&mut d, 1000, 1500, 0, 0, false).is_empty());
}

#[test]
fn pushing_down_during_a_twist_does_not_switch_even_after_the_twist_ends() {
    let mut d = Dial::default();
    hold(&mut d, 0, 400, 0, 300, false);
    assert_eq!(switches(&hold(&mut d, 400, 600, 350, 300, false)), 0);
    assert_eq!(switches(&hold(&mut d, 600, 1200, 350, 0, false)), 0);
    hold(&mut d, 1200, 1500, 0, 0, false);
    assert_eq!(switches(&press(&mut d, 1500)), 1);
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
    assert_eq!(switches(&press(&mut d, 60_000)), 1);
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
