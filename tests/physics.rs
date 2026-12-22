//! The numbers of the physics, each measured in the running game. Speeds are in tiles a second.
mod common;
use common::*;
use rolling_flags::physics::key;
use serde_json::Value::Null;
use std::f64::consts::SQRT_2;

#[test]
fn roll_speeds_up_to_the_top_speed() {
    let mut game = hall(&[], Null);
    let id = put(&mut game, 1, 3.0, 10.0, 0.0, 0.0);
    game.ball_mut(id).unwrap().keys = key::RIGHT;
    run(&mut game, 60);
    close(ball(&game, id).body.vx, 7.5 * (1.0 - (-0.5f64).exp()), 0.05, "speed after 1 s");
    run(&mut game, 156);
    close(ball(&game, id).body.vx, 6.25, 0.07, "top speed");
}

#[test]
fn roll_is_faster_on_a_diagonal() {
    let mut game = hall(&[], Null);
    let id = put(&mut game, 1, 2.0, 2.0, 6.2, 6.2);
    game.ball_mut(id).unwrap().keys = key::RIGHT | key::DOWN;
    run(&mut game, 30);
    close(ball(&game, id).body.vx.hypot(ball(&game, id).body.vy), 6.25 * SQRT_2, 0.1, "speed");
}

#[test]
fn roll_slows_down_without_a_key() {
    let mut game = hall(&[], Null);
    let id = put(&mut game, 1, 3.0, 10.0, 6.0, 0.0);
    run(&mut game, 60);
    close(ball(&game, id).body.vx / 6.0, (-0.5f64).exp(), 0.005, "what is left after a second");
}

#[test]
fn team_tiles_double_the_top_speed_but_not_with_a_flag() {
    let mut pieces: Vec<_> = (1..39).map(|x| (x, 10, '(')).collect();
    pieces.push((20, 3, 'B'));
    for (team, flag, most) in [(1, None, 12.5), (2, None, 6.25), (1, Some(0), 6.25)] {
        let mut game = hall(&pieces, Null);
        let id = put(&mut game, team, 2.0, 10.5, 0.0, 0.0);
        let b = game.ball_mut(id).unwrap();
        (b.flag, b.keys) = (flag, key::RIGHT);
        let mut top = 0.0f64;
        for _ in 0..230 {
            game.step();
            top = top.max(ball(&game, id).body.vx);
        }
        assert!(top <= most + 0.1 && top > if most > 7.0 { 9.0 } else { 6.0 }, "team {team}, flag {flag:?}: {top}");
    }
}

#[test]
fn boost_sets_the_faster_axis_whatever_the_speed_before() {
    for (vx, vy) in [(2.0, 0.0), (6.0, 0.0), (4.0, 4.0), (5.0, -2.0)] {
        let mut game = hall(&[(10, 10, 'o')], Null);
        let id = put(&mut game, 1, 10.5 - vx * 0.2, 10.5 - vy * 0.2, vx, vy);
        let mut most = 0.0f64;
        for _ in 0..30 {
            game.step();
            most = most.max(ball(&game, id).body.vx);
        }
        close(most, 18.75, 0.01, "speed");
        close(ball(&game, id).body.vy / ball(&game, id).body.vx, vy / vx, 0.01, "direction");
        assert!((601..=631).contains(&game.ready_at[0]), "the pad rests for ten seconds");
    }
}

#[test]
fn bounce_gives_back_a_fifth_of_the_speed() {
    for (vx, back) in [(6.0, 0.2), (18.0, 0.2), (0.4, 0.0)] {
        let mut game = hall(&[], Null);
        let id = put(&mut game, 1, 38.4 - vx * 0.05, 10.0, vx, 0.0);
        let (mut before, mut after) = (vx, 0.0f64);
        for _ in 0..40 {
            game.step();
            let now = ball(&game, id).body.vx;
            if now > 0.05 { before = now }
            after = after.min(now);
        }
        close(-after / before, back, 0.02, "bounce");
    }
}

#[test]
fn a_third_of_the_speed_along_a_wall_becomes_spin() {
    let mut game = hall(&[], Null);
    let id = put(&mut game, 1, 10.0, 2.0, 6.0, -6.0);
    run(&mut game, 20);
    close(ball(&game, id).body.vx, 6.0 * 2.0 / 3.0 * (-0.5f64 * 20.0 / 60.0).exp(), 0.05, "speed along the wall");
    assert!(ball(&game, id).body.spin.abs() > 3.0);
}

#[test]
fn a_ball_rolls_over_the_joints_between_tiles() {
    let mut game = hall(&[], Null);
    let id = put(&mut game, 1, 2.0, 1.475, 6.0, 0.0);
    for _ in 0..200 {
        game.step();
        close(ball(&game, id).body.y, 1.475, 0.02, "height over the wall");
    }
}

#[test]
fn bomb_falls_evenly_to_nothing_at_seven_tiles() {
    for far in [2.0, 4.0, 6.0, 7.5] {
        let mut game = hall(&[(20, 10, '@')], Null);
        let trigger = put(&mut game, 1, 20.5, 9.7, 0.0, 0.0);
        let id = put(&mut game, 2, 20.5 + far, 10.5, 0.0, 0.0);
        game.step();
        close(ball(&game, id).body.vx, (27.5 * (1.0 - far / 7.0)).max(0.0), 0.01, "push");
        assert!(ball(&game, trigger).body.vy < -20.0, "it throws the ball that set it off, too");
    }
}

#[test]
fn a_hit_from_behind_hands_on_60_of_100_of_the_speed() {
    let mut game = hall(&[], Null);
    let a = put(&mut game, 1, 10.0, 10.0, 6.0, 0.0);
    let b = put(&mut game, 1, 12.0, 10.0, 0.0, 0.0);
    run(&mut game, 40);
    close(ball(&game, b).body.vx / (ball(&game, a).body.vx + ball(&game, b).body.vx), 0.6, 0.02, "share");
}

#[test]
fn gravity_well_pulls_with_the_square_of_the_distance() {
    for far in [1.5, 3.0, 4.0] {
        let mut game = hall(&[(20, 10, 'G')], Null);
        let id = put(&mut game, 1, 20.5 + far, 10.5, 0.0, 0.0);
        game.step();
        close(-ball(&game, id).body.vx * 60.0, if far > 3.5 { 0.0 } else { 56.25 / (far * far) }, 0.3, "pull");
    }
}
