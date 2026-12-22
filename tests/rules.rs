mod common;
use common::*;
use rolling_flags::bots::Bots;
use rolling_flags::game::{Game, Phase};
use rolling_flags::map::{read_map, GameMap, Kind};
use rolling_flags::numbers::time;
use serde_json::{json, Value, Value::Null};

const FLAGS: [(usize, usize, char); 2] = [(5, 10, 'R'), (34, 10, 'B')];

fn give(game: &mut Game, id: usize, flag: usize) {
    game.ball_mut(id).unwrap().flag = Some(flag);
}

#[test]
fn who_carries_a_flag_pops_at_a_touch_and_is_back_after_three_seconds() {
    let mut game = hall(&FLAGS, Null);
    let carrier = put(&mut game, 1, 20.0, 10.0, 0.0, 0.0);
    let other = put(&mut game, 2, 23.0, 10.0, -6.0, 0.0);
    give(&mut game, carrier, 1);
    assert!(!game.is_home(1));
    while ball(&game, carrier).alive {
        game.step();
        assert!(game.tick < 60, "nothing happened");
    }
    assert!(ball(&game, other).alive && game.is_home(1));
    run(&mut game, time::RESPAWN - 1);
    assert!(!ball(&game, carrier).alive);
    run(&mut game, 1);
    assert!(ball(&game, carrier).alive);
}

#[test]
fn without_a_flag_nothing_happens_and_two_carriers_both_pop() {
    let mut game = hall(&FLAGS, Null);
    let a = put(&mut game, 1, 20.0, 10.0, 6.0, 0.0);
    let b = put(&mut game, 2, 22.0, 10.0, 0.0, 0.0);
    run(&mut game, 60);
    assert!(ball(&game, a).alive && ball(&game, b).alive);
    place(&mut game, a, 20.0, 10.0, 6.0, 0.0);
    place(&mut game, b, 22.0, 10.0, 0.0, 0.0);
    give(&mut game, a, 1);
    give(&mut game, b, 0);
    run(&mut game, 60);
    assert!(!ball(&game, a).alive && !ball(&game, b).alive);
}

#[test]
fn a_flag_scores_at_the_own_flag_when_that_is_home_and_three_win() {
    let mut game = hall(&FLAGS, Null);
    let id = put(&mut game, 1, 6.5, 10.5, -5.0, 0.0);
    let thief = put(&mut game, 2, 30.0, 3.0, 0.0, 0.0);
    give(&mut game, id, 1);
    give(&mut game, thief, 0);
    run(&mut game, 30);
    assert_eq!(game.score[1], 0);
    game.remove(thief);
    for n in 1..=3 {
        place(&mut game, id, 6.5, 10.5, -5.0, 0.0);
        give(&mut game, id, 1);
        run(&mut game, 20);
        assert_eq!(game.score[1], n);
    }
    assert_eq!(game.phase, Phase::Over);
}

#[test]
fn a_neutral_flag_goes_to_the_ball_that_tags_and_scores_in_the_end_zone() {
    let mut game = hall(&[(20, 10, 'Y'), (3, 10, '['), (36, 10, ']')], Null);
    let one = put(&mut game, 1, 18.0, 10.5, 6.0, 0.0);
    let two = put(&mut game, 2, 30.0, 10.5, 0.0, 0.0);
    run(&mut game, 30);
    assert!(ball(&game, one).flag.is_some());
    let x = ball(&game, one).body.x;
    place(&mut game, two, x + 1.5, 10.5, -6.0, 0.0);
    run(&mut game, 20);
    assert!(!ball(&game, one).alive && ball(&game, two).flag.is_some());
    place(&mut game, two, 35.0, 10.5, 6.0, 0.0);
    run(&mut game, 20);
    assert_eq!(game.score[2], 1);
}

#[test]
fn overtime_ends_with_the_next_capture_and_makes_pops_dearer() {
    let mut game = hall(&[FLAGS[0], FLAGS[1], (20, 15, '*')], Null);
    let id = put(&mut game, 1, 25.0, 15.5, 0.0, 0.0);
    game.ends_at = 1;
    game.step();
    assert_eq!(game.phase, Phase::Overtime);
    place(&mut game, id, 20.5, 15.5, 0.0, 0.0);
    game.step();
    assert_eq!(ball(&game, id).back_at - game.tick, time::RESPAWN + time::OVERTIME_RESPAWN);
    run(&mut game, time::RESPAWN + time::OVERTIME_RESPAWN);
    place(&mut game, id, 6.5, 10.5, -5.0, 0.0);
    give(&mut game, id, 1);
    run(&mut game, 20);
    assert_eq!(game.phase, Phase::Over);
}

#[test]
fn a_gate_belongs_to_the_team_that_presses_its_button() {
    let wires = json!({ "switches": { "10,3": { "toggle": [{ "pos": { "x": 20, "y": 10 } }] } }, "fields": { "20,10": { "defaultState": "off" } } });
    let mut game = hall(&[(10, 3, 'x'), (20, 10, 'g')], wires);
    let presser = put(&mut game, 1, 10.5, 3.5, 0.0, 0.0);
    let mate = put(&mut game, 1, 20.5, 10.5, 0.0, 0.0);
    let enemy = put(&mut game, 2, 20.5, 11.4, 0.0, 0.0);
    game.step();
    assert!(ball(&game, presser).alive && ball(&game, mate).alive && !ball(&game, enemy).alive);
    place(&mut game, presser, 14.0, 3.5, 0.0, 0.0);
    game.step();
    let gate = game.map.pieces.iter().position(|p| p.kind == Kind::Gate).unwrap();
    assert_eq!(game.gates[gate], 0);
}

#[test]
fn a_portal_keeps_the_speed_and_does_not_take_the_ball_back_at_once() {
    let doors = json!({ "portals": { "10,10": { "destination": { "x": 30, "y": 5 } }, "30,5": { "destination": { "x": 10, "y": 10 } } } });
    let mut game = hall(&[(10, 10, 'p'), (30, 5, 'p')], doors);
    let id = put(&mut game, 1, 9.0, 10.5, 1.0, 0.0);
    run(&mut game, 60);
    let body = ball(&game, id).body;
    assert!(body.x > 29.0 && body.y < 7.0 && body.vx > 0.5);
    run(&mut game, 60);
    assert!(ball(&game, id).body.x > 29.0);
}

#[test]
fn a_blast_saves_its_holder_once() {
    let mut game = hall(&FLAGS, Null);
    let id = put(&mut game, 1, 20.0, 10.0, 0.0, 0.0);
    let other = put(&mut game, 2, 21.5, 10.0, -4.0, 0.0);
    give(&mut game, id, 1);
    game.ball_mut(id).unwrap().powers = [0, 1_000_000, 0];
    run(&mut game, 30);
    assert!(ball(&game, id).alive && ball(&game, other).body.vx > 5.0 && ball(&game, id).powers[1] == 0);
}

fn docs(file: &str) -> Vec<u8> {
    std::fs::read(format!("{}/docs/maps/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn load(file: &str) -> GameMap {
    let json = String::from_utf8(docs(&format!("{file}.json"))).unwrap();
    GameMap::new(&read_map(&docs(&format!("{file}.png")), &json, file).unwrap()).unwrap()
}
fn with_bots(file: &str, seed: u32) -> (Game, Bots) {
    let mut game = Game::new(load(file), seed);
    for i in 0..8 {
        game.add(&format!("Bot {i}"), game.smaller_team());
    }
    (game, Bots::default())
}

#[test]
fn a_saved_state_goes_on_like_the_game_it_was_taken_from() {
    let (mut game, mut bots) = with_bots("twin-wells", 7);
    for _ in 0..300 {
        bots.think_all(&mut game, |_| true);
        game.step();
    }
    let text = serde_json::to_string(&game.save()).unwrap();
    let mut copy = Game::new(load("twin-wells"), 1);
    copy.load(serde_json::from_str(&text).unwrap());
    copy.guess = true;
    run(&mut game, 12);
    run(&mut copy, 12);
    for (a, b) in game.balls.iter().zip(&copy.balls).filter(|(a, b)| a.alive && b.alive) {
        let off = (a.body.x - b.body.x).hypot(a.body.y - b.body.y);
        assert!(off < 0.1, "ball {} is {off} off", a.id);
    }
}

#[test]
fn bots_take_flags_on_every_map() {
    let list: Vec<Value> = serde_json::from_slice(&docs("list.json")).unwrap();
    for map in list {
        let (mut game, mut bots) = with_bots(map["file"].as_str().unwrap(), 3);
        let mut grabs = 0;
        while game.phase != Phase::Over && game.tick < 2 * 3600 {
            bots.think_all(&mut game, |_| true);
            game.step();
            grabs += game.events.iter().filter(|e| e.kind == "grab").count();
        }
        assert!(grabs > 0, "no grab on {}", map["name"]);
    }
}

/// tests/same.json holds the ways of eight balls in the TypeScript version of this game: the same map, seed and bots.
#[test]
fn the_balls_roll_as_in_the_typescript_version() {
    let same: Value = serde_json::from_str(include_str!("same.json")).unwrap();
    let (mut game, mut bots) = with_bots("twin-wells", 5);
    let mut worst = 0.0f64;
    for second in same.as_array().unwrap() {
        for _ in 0..60 {
            bots.think_all(&mut game, |_| true);
            game.step();
        }
        for (ball, there) in game.balls.iter().zip(second.as_array().unwrap()) {
            worst = worst.max((ball.body.x - there[0].as_f64().unwrap()).hypot(ball.body.y - there[1].as_f64().unwrap()));
        }
        assert!(worst < 0.01, "after {} s a ball is {worst} tiles off", game.tick / 60);
    }
}
