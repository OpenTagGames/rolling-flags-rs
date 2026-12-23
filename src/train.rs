//! Many games side by side on all cores, without page or network, to train a bot with. python/rolling_flags.py calls it
//! through the C interface at the end of this file; from Rust, use Many.
//!
//! Every ball sees a row of ROW numbers. Places are relative to the ball, distances in tens of tiles, speeds in tens of
//! tiles a second, times as a share of the longest. What is not there is all zeros. In this order:
//!
//!   0  the ball itself: alive, speed x, y, spin, carries a flag, quick, blast, tag, shielded, time to the respawn,
//!      points ahead, time left
//!  12  three spots of 4: there, x, y, carried by somebody. The nearest flag to take, the place to bring it, the own flag
//!  24  seven balls of 8: there, same team, x, y, speed x, y, carries a flag, has the tag power-up. Team mates first
//!  80  how far the nearest wall is in 16 directions, clockwise from the right, 1 is 10 tiles or more
//!  96  boost, bomb, spike, portal, power-up and button, of each the 2 nearest that work now: there, x, y.
//!      Closed gates and gravity wells count as spikes
use crate::game::{Ball, Game, Phase};
use crate::map::{read_map, GameMap, Kind, OPEN};
use crate::numbers::{time, CAPTURES_TO_WIN, TICKS};
use crate::outline::is_wall;
use rayon::prelude::*;
use std::f64::consts::TAU;

pub const BALLS_MAX: usize = 8;
const OTHERS: usize = 24;
const WALLS: usize = OTHERS + (BALLS_MAX - 1) * 8;
const RAYS: usize = 16;
const PIECES: usize = WALLS + RAYS;
const KINDS: [Kind; 6] = [Kind::Boost, Kind::Bomb, Kind::Spike, Kind::Portal, Kind::Power, Kind::Button];
pub const ROW: usize = PIECES + KINDS.len() * 2 * 3;
const FAR: f64 = 10.0;

/// The rewards. Change them here.
pub const CAPTURE: f32 = 1.0; // to the whole team, and as much taken from the other
pub const GRAB: f32 = 0.1; // to the ball that takes a flag
pub const POP: f32 = -0.1; // to the ball that pops
pub const RETURN: f32 = 0.1; // to each opponent of a ball that pops with a flag

/// Overtime has no end when nobody scores, so a game is cut short after ten minutes.
pub const LONGEST: i32 = 10 * 60 * TICKS;

/// One game. Balls 0, 2, 4, 6 are team 1, balls 1, 3, 5, 7 are team 2.
pub struct Single {
    pub game: Game,
    balls: usize,
}

impl Single {
    pub fn new(map: &GameMap, seed: u32, balls: usize) -> Single {
        assert!((1..=BALLS_MAX).contains(&balls), "1 to {BALLS_MAX} balls");
        let mut game = Game::new(map.clone(), seed);
        for i in 0..balls {
            game.add("", 1 + (i % 2) as u8);
        }
        Single { game, balls }
    }

    /// Holds these keys (see physics::key) for so many ticks, a sixtieth of a second each. Gives 1 when the game is over, 2 when
    /// it is cut short, else 0.
    pub fn step(&mut self, keys: &[u8], hold: usize, rewards: &mut [f32]) -> u8 {
        rewards.fill(0.0);
        for (ball, keys) in self.game.balls.iter_mut().zip(keys) {
            ball.keys = *keys;
        }
        let mut carries = [false; BALLS_MAX];
        for _ in 0..hold {
            for ball in &self.game.balls {
                carries[ball.id] = ball.flag.is_some();
            }
            self.game.step();
            for event in &self.game.events {
                let Some(id) = event.ball else { continue };
                match event.kind {
                    "capture" => rewards.iter_mut().enumerate().for_each(|(i, r)| *r += if i % 2 == id % 2 { CAPTURE } else { -CAPTURE }),
                    "grab" => {
                        carries[id] = true;
                        rewards[id] += GRAB;
                    }
                    "pop" => {
                        rewards[id] += POP;
                        if carries[id] {
                            rewards.iter_mut().skip(1 - id % 2).step_by(2).for_each(|r| *r += RETURN);
                        }
                    }
                    _ => {}
                }
            }
            if self.game.phase == Phase::Over {
                return 1;
            }
            if self.game.tick >= LONGEST {
                return 2;
            }
        }
        0
    }

    /// What every ball sees, one row after the other.
    pub fn look(&self, rows: &mut [f32]) {
        for (id, row) in rows.chunks_exact_mut(ROW).enumerate().take(self.balls) {
            row.fill(0.0);
            see(&self.game, &self.game.balls[id], row);
        }
    }
}

fn put(row: &mut [f32], numbers: &[f64]) {
    for (to, from) in row.iter_mut().zip(numbers) {
        *to = *from as f32;
    }
}
fn yes(b: bool) -> f64 {
    b as u8 as f64
}

fn see(game: &Game, me: &Ball, row: &mut [f32]) {
    let (x, y) = (me.body.x, me.body.y);
    let left = |until: i32, longest: i32| (until - game.tick).max(0) as f64 / longest as f64;
    let ahead = game.score[me.team as usize] - game.score[3 - me.team as usize];
    let [quick, blast, tag] = me.powers.map(|until| left(until, time::POWER_LASTS));
    put(row, &[
        yes(me.alive), me.body.vx / 10.0, me.body.vy / 10.0, me.body.spin / 10.0, yes(me.flag.is_some()), quick, blast, tag,
        left(me.shield, time::SHIELD), if me.alive { 0.0 } else { left(me.back_at, time::RESPAWN) },
        ahead as f64 / CAPTURES_TO_WIN as f64, left(game.ends_at, time::GAME),
    ]);

    // for each spot and each kind of piece, the nearest ones: distance, x, y, carried
    const NONE: (f64, f64, f64, bool) = (f64::MAX, 0.0, 0.0, false);
    let (mut spots, mut near) = ([NONE; 3], [[NONE; 2]; KINDS.len()]);
    for (i, p) in game.map.pieces.iter().enumerate() {
        let mut found = ((p.x - x).hypot(p.y - y), p.x - x, p.y - y, false);
        let mut spot = |place: usize, found: (f64, f64, f64, bool)| if found.0 < spots[place].0 { spots[place] = found };
        let kind = match p.kind {
            Kind::Flag => {
                if p.team == me.team {
                    spot(1, found);
                }
                if let Some(who) = game.balls.iter().find(|b| b.alive && b.flag == Some(i)) {
                    let (dx, dy) = (who.body.x - x, who.body.y - y);
                    found = (dx.hypot(dy), dx, dy, true);
                }
                spot(if p.team == me.team { 2 } else { 0 }, found);
                continue;
            }
            Kind::End => {
                if p.team == me.team {
                    spot(1, found);
                }
                continue;
            }
            Kind::Tile => continue,
            Kind::Gate if game.gates[i] == OPEN || game.gates[i] == me.team => continue,
            Kind::Gate | Kind::Well => Kind::Spike,
            Kind::Boost | Kind::Portal if p.team != 0 && p.team != me.team => continue,
            Kind::Portal if p.to.is_none() => continue,
            kind => kind,
        };
        if game.ready_at[i] > game.tick {
            continue;
        }
        let [first, second] = &mut near[KINDS.iter().position(|k| *k == kind).unwrap()];
        if found.0 < first.0 {
            (*first, *second) = (found, *first);
        } else if found.0 < second.0 {
            *second = found;
        }
    }
    for (to, s) in row[12..].chunks_exact_mut(4).zip(spots.iter()).filter(|(_, s)| s.0 < f64::MAX) {
        put(to, &[1.0, s.1 / 10.0, s.2 / 10.0, yes(s.3)]);
    }
    for (to, s) in row[PIECES..].chunks_exact_mut(3).zip(near.iter().flatten()).filter(|(_, s)| s.0 < f64::MAX) {
        put(to, &[1.0, s.1 / 10.0, s.2 / 10.0]);
    }

    let (mut mates, mut others) = (0, BALLS_MAX / 2 - 1);
    for b in game.balls.iter().filter(|b| b.id != me.id) {
        let place = if b.team == me.team { &mut mates } else { &mut others };
        let to = &mut row[OTHERS + *place * 8..];
        *place += 1;
        if b.alive {
            let tag = b.powers[crate::game::TAG] > game.tick;
            put(to, &[1.0, yes(b.team == me.team), (b.body.x - x) / 10.0, (b.body.y - y) / 10.0, b.body.vx / 10.0, b.body.vy / 10.0, yes(b.flag.is_some()), yes(tag)]);
        }
    }
    for (i, to) in row[WALLS..PIECES].iter_mut().enumerate() {
        let angle = i as f64 / RAYS as f64 * TAU;
        *to = (free(&game.map, x, y, angle.cos(), angle.sin()) / FAR) as f32;
    }
}

/// How far one can go from here in this direction before the next tile with a wall on it.
fn free(map: &GameMap, x: f64, y: f64, dx: f64, dy: f64) -> f64 {
    let (mut tile_x, mut tile_y, mut gone) = (x.floor(), y.floor(), 0.0);
    // the way to the first border, and from one border to the next, on each axis
    let first = |at: f64, d: f64| if d.abs() < 1e-9 { f64::MAX } else if d > 0.0 { (at.floor() + 1.0 - at) / d } else { (at.floor() - at) / d };
    let (mut next_x, mut next_y) = (first(x, dx), first(y, dy));
    while gone < FAR {
        if map.tile_index(tile_x, tile_y).map_or(true, |i| is_wall(map.tiles[i])) {
            return gone;
        }
        if next_x < next_y {
            (gone, next_x, tile_x) = (next_x, next_x + 1.0 / dx.abs(), tile_x + dx.signum());
        } else {
            (gone, next_y, tile_y) = (next_y, next_y + 1.0 / dy.abs(), tile_y + dy.signum());
        }
    }
    FAR
}

/// Many games on one map, shared out over the cores.
pub struct Many {
    map: GameMap,
    games: Vec<(Single, bool)>,
    balls: usize,
    hold: usize,
    /// the seed of the next new game
    seed: u32,
    pool: rayon::ThreadPool,
}

impl Many {
    /// hold: for how many ticks each step holds its keys. threads: 0 for one on every core.
    pub fn new(map: GameMap, count: usize, balls: usize, hold: usize, threads: usize) -> Many {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("no threads");
        let mut many = Many { map, games: Vec::with_capacity(count), balls, hold, seed: 0, pool };
        many.games.extend((0..count).map(|i| (Single::new(&many.map, i as u32, balls), false)));
        many
    }

    /// Starts all games anew. rows has room for games x balls x ROW numbers.
    pub fn reset(&mut self, seed: u32, rows: &mut [f32]) {
        let Many { map, games, balls, pool, .. } = self;
        pool.install(|| {
            games.par_iter_mut().zip(rows.par_chunks_exact_mut(*balls * ROW)).enumerate().for_each(|(i, (game, rows))| {
                *game = (Single::new(map, seed.wrapping_add(i as u32), *balls), false);
                game.0.look(rows);
            })
        });
        self.seed = seed.wrapping_add(self.games.len() as u32);
    }

    /// keys and rewards: games x balls. over: one for each game, 1 when it is over, 2 when it is
    /// cut short. The step after a game's end starts a new one, and its
    /// keys do not count.
    pub fn step(&mut self, keys: &[u8], rows: &mut [f32], rewards: &mut [f32], over: &mut [u8]) {
        // given out here, one after the other, so that it does not depend on which core is first
        let seeds: Vec<u32> = self.games.iter().map(|(_, ended)| { self.seed = self.seed.wrapping_add(*ended as u32); self.seed.wrapping_sub(1) }).collect();
        let Many { map, games, balls, hold, pool, .. } = self;
        let n = *balls;
        pool.install(|| {
            let answers = rows.par_chunks_exact_mut(n * ROW).zip(rewards.par_chunks_exact_mut(n)).zip(over.par_iter_mut());
            games.par_iter_mut().zip(keys.par_chunks_exact(n)).zip(seeds).zip(answers).for_each(|((((game, ended), keys), seed), ((rows, rewards), over))| {
                *over = 0;
                if *ended {
                    *game = Single::new(map, seed, n);
                    rewards.fill(0.0);
                    *ended = false;
                } else {
                    *over = game.step(keys, *hold, rewards);
                    *ended = *over != 0;
                }
                game.look(rows);
            })
        });
    }
}

// The C interface. A shared library with it: cargo rustc --release --lib --crate-type cdylib

#[no_mangle]
pub extern "C" fn train_row() -> usize {
    ROW
}

/// Gives null when the files are not a map or a number is out of range.
/// # Safety
/// png and json must point to so many bytes.
#[no_mangle]
pub unsafe extern "C" fn train_new(png: *const u8, png_size: usize, json: *const u8, json_size: usize, count: usize, balls: usize, hold: usize, threads: usize) -> *mut Many {
    let (png, json) = (std::slice::from_raw_parts(png, png_size), std::slice::from_raw_parts(json, json_size));
    let map = std::str::from_utf8(json).ok().and_then(|json| read_map(png, json, "").ok()).and_then(|file| GameMap::new(&file).ok());
    match map {
        Some(map) if (1..=8000).contains(&count) && (1..=BALLS_MAX).contains(&balls) && hold > 0 => Box::into_raw(Box::new(Many::new(map, count, balls, hold, threads))),
        _ => std::ptr::null_mut(),
    }
}

/// # Safety
/// many comes from train_new, rows has room for games x balls x train_row() numbers.
#[no_mangle]
pub unsafe extern "C" fn train_reset(many: *mut Many, seed: u32, rows: *mut f32) {
    let many = &mut *many;
    let size = many.games.len() * many.balls * ROW;
    many.reset(seed, std::slice::from_raw_parts_mut(rows, size));
}

/// # Safety
/// As above; keys and rewards have games x balls places, over has one for each game.
#[no_mangle]
pub unsafe extern "C" fn train_step(many: *mut Many, keys: *const u8, rows: *mut f32, rewards: *mut f32, over: *mut u8) {
    use std::slice::{from_raw_parts, from_raw_parts_mut};
    let many = &mut *many;
    let (games, balls) = (many.games.len(), many.games.len() * many.balls);
    many.step(from_raw_parts(keys, balls), from_raw_parts_mut(rows, balls * ROW), from_raw_parts_mut(rewards, balls), from_raw_parts_mut(over, games));
}

/// # Safety
/// many comes from train_new and is not used again.
#[no_mangle]
pub unsafe extern "C" fn train_free(many: *mut Many) {
    drop(Box::from_raw(many));
}
