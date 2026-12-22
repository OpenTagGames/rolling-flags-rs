//! The rules. One Game is one round on one map. The server runs it, a browser runs it alone for a game against bots, and
//! an online player's browser runs it a little ahead of the server (see docs/session.js).
use crate::box2d::{Body, World};
use crate::map::{GameMap, Kind, OPEN};
use crate::numbers::{touch, *};
use crate::physics::{blast, boost, key, on_team_tile, pull, push};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// The three power-ups: a place in Ball::powers.
pub const QUICK: usize = 0;
pub const BLAST: usize = 1;
pub const TAG: usize = 2;

pub struct Ball {
    pub id: usize,
    pub team: u8,
    pub name: String,
    pub keys: u8,
    pub alive: bool,
    /// the tick of the respawn
    pub back_at: i32,
    /// the flag piece it carries
    pub flag: Option<usize>,
    /// nobody can tag it before this tick
    pub shield: i32,
    /// the tick each power-up ends
    pub powers: [i32; 3],
    /// the tick from which it may enter a portal
    pub portal: i32,
    /// in overtime
    pub pops: i32,
    pub body: Body,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Play,
    Overtime,
    Over,
}

/// What happened in a tick, for sounds and messages.
#[derive(Clone, Serialize)]
pub struct Event {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub ball: Option<usize>,
    pub team: u8,
}

/// Everything that changes, small enough to send many times a second.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub tick: i32,
    pub ends_at: i32,
    pub phase: Phase,
    pub score: [i32; 3],
    pub seed: u32,
    /// piece and tick, for the pieces that are not there
    pub rests: Vec<(usize, i32)>,
    /// piece and state, for the gates that are not as usual
    pub gates: Vec<(usize, u8)>,
    pub offers: Vec<u8>,
    pub balls: Vec<Row>,
}
/// One ball: id, team, name, keys, alive, back at, flag, shield, power-ups, portal, pops, then the six numbers of its body.
#[derive(Serialize, Deserialize)]
pub struct Row(usize, u8, String, u8, bool, i32, Option<usize>, i32, [i32; 3], i32, i32, [f64; 6]);

const BALLS_MAX: usize = 32;

pub struct Game {
    pub map: GameMap,
    pub tick: i32,
    pub phase: Phase,
    pub ends_at: i32,
    /// by team, the first place is not used
    pub score: [i32; 3],
    pub balls: Vec<Ball>,
    /// for each piece, the tick at which it is there again
    pub ready_at: Vec<i32>,
    /// for each piece, the state of a gate
    pub gates: Vec<u8>,
    /// for each piece, the kind of a power-up that lies there
    pub offers: Vec<u8>,
    /// what happened in the last tick
    pub events: Vec<Event>,
    /// an online player's own copy: it moves balls, but leaves pops, flags and points to the server
    pub guess: bool,
    world: World,
    seed: u32,
}

fn far(b: &Body, x: f64, y: f64) -> f64 {
    (b.x - x).hypot(b.y - y)
}

impl Game {
    pub fn new(map: GameMap, seed: u32) -> Game {
        let mut game = Game {
            tick: 0,
            phase: Phase::Play,
            ends_at: time::GAME,
            score: [0; 3],
            balls: Vec::new(),
            ready_at: vec![0; map.pieces.len()],
            gates: map.pieces.iter().map(|p| p.gate).collect(),
            offers: vec![0; map.pieces.len()],
            events: Vec::new(),
            guess: false,
            world: World::new(&map.walls),
            seed,
            map,
        };
        for i in 0..game.map.pieces.len() {
            if game.map.pieces[i].kind == Kind::Power {
                game.offers[i] = game.random_power();
            }
        }
        game
    }

    /// chance: always the same for the same seed, so a test can play a game twice
    fn random(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed as f64 / 4294967296.0
    }

    fn random_power(&mut self) -> u8 {
        (self.random() * 3.0) as u8
    }

    // Players

    /// Gives the id of the new ball, or nothing when the game is full.
    pub fn add(&mut self, name: &str, team: u8) -> Option<usize> {
        let id = (0..BALLS_MAX).find(|&id| self.ball(id).is_none())?;
        self.balls.push(Ball {
            id, team, name: name.into(), keys: 0, alive: false, back_at: 0, flag: None, shield: 0, powers: [0; 3], portal: 0, pops: 0, body: Body::default(),
        });
        self.respawn(self.balls.len() - 1);
        Some(id)
    }
    pub fn remove(&mut self, id: usize) {
        if self.ball(id).is_some_and(|b| b.alive) {
            self.world.remove(id);
        }
        self.balls.retain(|b| b.id != id);
    }
    pub fn ball(&self, id: usize) -> Option<&Ball> {
        self.balls.iter().find(|b| b.id == id)
    }
    pub fn ball_mut(&mut self, id: usize) -> Option<&mut Ball> {
        self.balls.iter_mut().find(|b| b.id == id)
    }
    pub fn count(&self, team: u8) -> usize {
        self.balls.iter().filter(|b| b.team == team).count()
    }
    pub fn smaller_team(&self) -> u8 {
        if self.count(1) <= self.count(2) { 1 } else { 2 }
    }

    /// From here on, a and b are places in the list of balls, not ids.
    fn respawn(&mut self, b: usize) {
        let spawns = self.map.spawns[self.balls[b].team as usize].clone();
        let mut pick = self.random() * spawns.iter().map(|s| s.weight).sum::<f64>();
        let spawn = spawns.iter().find(|s| { pick -= s.weight; pick < 0.0 }).unwrap_or(&spawns[0]);
        let (mut x, mut y) = (spawn.x, spawn.y);
        for tries in 0..200 {
            let angle = self.random() * TAU;
            let out = self.random().sqrt() * (spawn.radius + tries as f64 / 50.0);
            (x, y) = (spawn.x + angle.cos() * out, spawn.y + angle.sin() * out);
            let taken = self.balls.iter().enumerate().any(|(o, other)| o != b && other.alive && far(&other.body, x, y) < 2.0 * RADIUS);
            if !taken && self.map.is_clear(x, y) {
                break;
            }
        }
        let ball = &mut self.balls[b];
        ball.body = Body { x, y, ..Body::default() };
        (ball.alive, ball.flag, ball.shield, ball.powers, ball.portal) = (true, None, 0, [0; 3], 0);
        self.world.add(ball.id, &ball.body);
    }

    // One tick

    pub fn step(&mut self) {
        self.tick += 1;
        self.events.clear();
        if self.phase == Phase::Over {
            return;
        }
        for b in 0..self.balls.len() {
            if !self.balls[b].alive {
                if !self.guess && self.tick >= self.balls[b].back_at {
                    self.respawn(b);
                }
                continue;
            }
            if self.balls[b].keys & key::ACTION != 0 && self.has(b, BLAST) {
                self.rolling_blast(b);
            }
            let quick = self.has(b, QUICK);
            let ball = &mut self.balls[b];
            let tile = on_team_tile(&self.map, ball.body.x, ball.body.y, ball.team, ball.flag.is_some());
            push(&mut ball.body, ball.keys, quick, tile);
            for well in self.map.pieces.iter().filter(|p| p.kind == Kind::Well) {
                pull(&mut ball.body, well.x, well.y);
            }
        }
        for ball in self.balls.iter().filter(|b| b.alive) {
            self.world.write(ball.id, &ball.body);
        }
        self.world.step(1.0 / TICKS as f32);
        for ball in self.balls.iter_mut().filter(|b| b.alive) {
            ball.body = self.world.read(ball.id);
        }

        let mut pressed = Vec::new(); // gate and team, for each button under a ball
        for b in 0..self.balls.len() {
            self.touch_pieces(b, &mut pressed);
        }
        self.set_gates(&pressed);
        if self.guess {
            return;
        }
        for a in 0..self.balls.len() {
            for b in 0..self.balls.len() {
                let (one, two) = (&self.balls[a], &self.balls[b]);
                if one.alive && two.alive && one.id < two.id && one.team != two.team && self.world.touched(one.id, two.id) {
                    self.meet(a, b);
                }
            }
        }
        self.check_end();
    }

    fn has(&self, b: usize, power: usize) -> bool {
        self.balls[b].powers[power] > self.tick
    }
    fn say(&mut self, kind: &'static str, x: f64, y: f64, b: Option<usize>, team: u8) {
        let ball = b.map(|b| self.balls[b].id);
        self.events.push(Event { kind, x, y, ball, team });
    }
    fn say_ball(&mut self, kind: &'static str, b: usize) {
        let Ball { team, body, .. } = self.balls[b];
        self.say(kind, body.x, body.y, Some(b), team);
    }

    // Pieces of the map

    fn touch_pieces(&mut self, b: usize, pressed: &mut Vec<(usize, u8)>) {
        let (x, y) = (self.balls[b].body.x, self.balls[b].body.y);
        for dy in [-1.0, 0.0, 1.0] {
            for dx in [-1.0, 0.0, 1.0] {
                if let (true, Some(i)) = (self.balls[b].alive, self.map.piece_index(x + dx, y + dy)) {
                    self.touch_piece(b, i, pressed);
                }
            }
        }
    }

    fn touch_piece(&mut self, b: usize, i: usize, pressed: &mut Vec<(usize, u8)>) {
        let (tick, ready) = (self.tick, self.ready_at[i] <= self.tick);
        let p = &self.map.pieces[i];
        let (kind, team, x, y) = (p.kind, p.team, p.x, p.y);
        let ball = &mut self.balls[b];
        let (gap, allowed) = (far(&ball.body, x, y), team == 0 || team == ball.team);
        match kind {
            Kind::Boost => {
                if ready && allowed && gap <= touch::BOOST && boost(&mut ball.body) {
                    self.ready_at[i] = tick + time::BOOST;
                    self.say("boost", x, y, Some(b), 0);
                }
            }
            Kind::Bomb => {
                if ready && gap <= touch::BOMB {
                    self.bomb(i);
                }
            }
            Kind::Portal => {
                let Some(to) = p.to.filter(|_| ready && allowed && gap <= touch::PORTAL) else { return };
                // a ball that just came out must first leave the exit
                if tick < ball.portal {
                    ball.portal = tick + time::PORTAL_REST;
                    return;
                }
                let (exit_x, exit_y, rest) = (self.map.pieces[to].x, self.map.pieces[to].y, p.rest);
                (ball.body.x, ball.body.y, ball.portal) = (exit_x, exit_y, tick + time::PORTAL_REST);
                (self.ready_at[i], self.ready_at[to]) = (tick + rest, tick + rest);
                self.blast_all(exit_x, exit_y, EXIT, Some(b));
                self.say("portal", exit_x, exit_y, Some(b), 0);
            }
            Kind::Button => {
                if gap > touch::BUTTON {
                    return;
                }
                let team = ball.team;
                for target in p.works.clone() {
                    if self.map.pieces[target].kind != Kind::Bomb {
                        pressed.push((target, team));
                    } else if self.ready_at[target] <= tick {
                        self.bomb(target);
                    }
                }
            }
            Kind::Spike | Kind::Well => {
                if gap <= touch::SPIKE {
                    self.pop(b);
                }
            }
            Kind::Power => {
                if !self.guess && ready && gap <= touch::POWER {
                    self.balls[b].powers[self.offers[i] as usize] = tick + time::POWER_LASTS;
                    self.offers[i] = self.random_power();
                    self.ready_at[i] = tick + time::POWER;
                    self.say("power", x, y, Some(b), 0);
                }
            }
            Kind::Flag => {
                if !self.guess && gap <= touch::FLAG {
                    self.touch_flag(b, i);
                }
            }
            Kind::End => {
                let inside = (ball.body.x - x).abs() < 0.5 && (ball.body.y - y).abs() < 0.5;
                if !self.guess && ball.flag.is_some() && team == ball.team && inside {
                    self.capture(b);
                }
            }
            Kind::Gate | Kind::Tile => {}
        }
    }

    fn set_gates(&mut self, pressed: &[(usize, u8)]) {
        for i in 0..self.map.pieces.len() {
            let p = &self.map.pieces[i];
            if p.kind != Kind::Gate {
                continue;
            }
            // a pressed gate belongs to the team that presses. When both press, it is as it was.
            let by = |team: u8| pressed.contains(&(i, team));
            let gate = match (by(1), by(2)) {
                (true, false) => 1,
                (false, true) => 2,
                _ => p.gate,
            };
            self.gates[i] = gate;
            if gate == OPEN {
                continue;
            }
            let (x, y) = (p.x, p.y);
            for b in 0..self.balls.len() {
                let Ball { alive, team, body, .. } = self.balls[b];
                let (dx, dy) = (((body.x - x).abs() - 0.485).max(0.0), ((body.y - y).abs() - 0.485).max(0.0));
                if alive && gate != team && dx.hypot(dy) < RADIUS {
                    self.pop(b);
                }
            }
        }
    }

    fn blast_all(&mut self, x: f64, y: f64, force: Blast, but: Option<usize>) {
        for (b, ball) in self.balls.iter_mut().enumerate() {
            if ball.alive && Some(b) != but {
                blast(&mut ball.body, x, y, force);
            }
        }
    }
    fn bomb(&mut self, i: usize) {
        let (x, y) = (self.map.pieces[i].x, self.map.pieces[i].y);
        self.ready_at[i] = self.tick + time::BOMB;
        self.blast_all(x, y, BOMB, None);
        self.say("bomb", x, y, None, 0);
    }
    fn rolling_blast(&mut self, b: usize) {
        self.balls[b].powers[BLAST] = 0;
        let Body { x, y, .. } = self.balls[b].body;
        self.blast_all(x, y, ROLLING, Some(b));
        self.say("bomb", x, y, Some(b), 0);
    }

    // Flags

    pub fn is_home(&self, flag: usize) -> bool {
        !self.balls.iter().any(|b| b.alive && b.flag == Some(flag))
    }
    fn touch_flag(&mut self, b: usize, i: usize) {
        if !self.is_home(i) {
            return;
        }
        match (self.map.pieces[i].team == self.balls[b].team, self.balls[b].flag) {
            (true, Some(_)) => self.capture(b),
            (false, None) => self.grab(b, i),
            _ => {}
        }
    }
    fn grab(&mut self, b: usize, flag: usize) {
        self.balls[b].flag = Some(flag);
        self.balls[b].shield = self.tick + time::SHIELD;
        self.say_ball("grab", b);
    }
    fn capture(&mut self, b: usize) {
        self.balls[b].flag = None;
        self.score[self.balls[b].team as usize] += 1;
        self.say_ball("capture", b);
    }

    // Tagging

    /// Two balls of different teams touch. Who carries a flag pops, and so does everyone who touches a ball with the tag
    /// power-up. The blast power-up saves its holder once.
    fn meet(&mut self, a: usize, b: usize) {
        let hits = |v: usize, by: usize| (self.balls[v].flag.is_some() || self.has(by, TAG)) && self.balls[v].shield <= self.tick;
        let (pop_a, pop_b) = (hits(a, b), hits(b, a));
        if pop_a {
            self.tag(a, b, pop_b);
        }
        if pop_b {
            self.tag(b, a, pop_a);
        }
    }
    fn tag(&mut self, b: usize, by: usize, both: bool) {
        if self.has(b, BLAST) {
            return self.rolling_blast(b);
        }
        let flag = self.balls[b].flag;
        self.pop(b);
        // a neutral flag goes to the ball that tagged
        if let Some(flag) = flag {
            if self.map.pieces[flag].team == 0 && !both && self.balls[by].alive && self.balls[by].flag.is_none() {
                self.grab(by, flag);
            }
        }
    }
    fn pop(&mut self, b: usize) {
        let ball = &mut self.balls[b];
        if self.guess || !ball.alive {
            return;
        }
        if self.phase == Phase::Overtime {
            ball.pops += 1;
        }
        (ball.alive, ball.flag, ball.powers) = (false, None, [0; 3]);
        ball.back_at = self.tick + time::RESPAWN + ball.pops * time::OVERTIME_RESPAWN;
        let Body { x, y, .. } = ball.body;
        self.world.remove(ball.id);
        self.blast_all(x, y, POP, None);
        self.say_ball("pop", b);
    }

    // The clock

    fn check_end(&mut self) {
        let [_, one, two] = self.score;
        let late = self.tick >= self.ends_at;
        if self.phase == Phase::Play && late && one == two {
            self.phase = Phase::Overtime;
            self.say("overtime", 0.0, 0.0, None, 0);
        } else if one.max(two) >= CAPTURES_TO_WIN || (one != two && (self.phase == Phase::Overtime || late)) {
            self.phase = Phase::Over;
            self.ends_at = self.tick + time::OVER;
            self.say("over", 0.0, 0.0, None, if one > two { 1 } else { 2 });
        }
        // in overtime a ball with a flag is quick, so that somebody scores
        if self.phase == Phase::Overtime {
            for ball in self.balls.iter_mut().filter(|b| b.flag.is_some()) {
                ball.powers[QUICK] = ball.powers[QUICK].max(self.tick + 2);
            }
        }
    }

    // The whole state, for the net and for drawing

    pub fn save(&self) -> State {
        let round = |n: f64| (n * 1e4).round() / 1e4;
        State {
            tick: self.tick,
            ends_at: self.ends_at,
            phase: self.phase,
            score: self.score,
            seed: self.seed,
            rests: self.ready_at.iter().copied().enumerate().filter(|&(_, at)| at > self.tick).collect(),
            gates: self.gates.iter().copied().enumerate().filter(|&(i, gate)| gate != self.map.pieces[i].gate).collect(),
            offers: self.offers.clone(),
            balls: self.balls.iter().map(|b| {
                let body = [b.body.x, b.body.y, b.body.vx, b.body.vy, b.body.angle, b.body.spin].map(round);
                Row(b.id, b.team, b.name.clone(), b.keys, b.alive, b.back_at, b.flag, b.shield, b.powers, b.portal, b.pops, body)
            }).collect(),
        }
    }

    pub fn load(&mut self, s: State) {
        (self.tick, self.ends_at, self.phase, self.score, self.seed) = (s.tick, s.ends_at, s.phase, s.score, s.seed);
        self.ready_at.fill(0);
        self.gates = self.map.pieces.iter().map(|p| p.gate).collect();
        self.offers = s.offers;
        for (i, at) in s.rests {
            self.ready_at[i] = at;
        }
        for (i, gate) in s.gates {
            self.gates[i] = gate;
        }
        for ball in self.balls.iter().filter(|b| b.alive) {
            self.world.remove(ball.id);
        }
        self.balls = s.balls.into_iter().map(|row| {
            let Row(id, team, name, keys, alive, back_at, flag, shield, powers, portal, pops, [x, y, vx, vy, angle, spin]) = row;
            Ball { id, team, name, keys, alive, back_at, flag, shield, powers, portal, pops, body: Body { x, y, vx, vy, angle, spin } }
        }).collect();
        for ball in self.balls.iter().filter(|b| b.alive) {
            self.world.add(ball.id, &ball.body);
        }
    }
}
