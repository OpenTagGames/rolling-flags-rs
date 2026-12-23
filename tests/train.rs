use rolling_flags::map::{read_map, GameMap};
use rolling_flags::train::{Many, ROW};

/// Everything 12 games of 8 balls answer in 2300 steps with keys that depend on the seed alone.
fn play(seed: u32, threads: usize) -> (Vec<f32>, Vec<f32>, usize) {
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/maps/twin-wells");
    let file = read_map(&std::fs::read(format!("{docs}.png")).unwrap(), &std::fs::read_to_string(format!("{docs}.json")).unwrap(), "").unwrap();
    let mut many = Many::new(GameMap::new(&file).unwrap(), 12, 8, 16, threads);
    let (mut keys, mut rows, mut rewards, mut over) = (vec![0u8; 96], vec![0f32; 96 * ROW], vec![0f32; 96], vec![0u8; 12]);
    let (mut all, mut paid, mut ends, mut chance) = (Vec::new(), Vec::new(), 0, seed);
    many.reset(seed, &mut rows);
    for step in 0..2300 {
        for key in keys.iter_mut() {
            chance = chance.wrapping_mul(1664525).wrapping_add(1013904223);
            *key = (chance >> 24) as u8 & 31;
        }
        many.step(&keys, &mut rows, &mut rewards, &mut over);
        ends += over.iter().filter(|o| **o > 0).count();
        paid.extend_from_slice(&rewards);
        if step % 10 == 0 {
            all.extend_from_slice(&rows);
        }
    }
    (all, paid, ends)
}

#[test]
fn the_same_seed_and_keys_give_the_same_games_on_one_core_and_on_many() {
    let (one, many, other) = (play(7, 1), play(7, 4), play(8, 4));
    assert!(one == many, "the same seed gave another game");
    assert!(one.0 != other.0, "another seed gave the same game");
    assert!(one.0.iter().all(|n| n.is_finite()) && one.1.iter().any(|r| *r != 0.0));
    assert!(one.2 > 0, "no game ended or was cut short, so no new one was started");
}
