//! What moves a ball besides rolling and bouncing, which Box2D does: keys, boosts, blasts and gravity wells.
use crate::box2d::Body;
use crate::map::{GameMap, Kind};
use crate::numbers::*;

pub mod key {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
    pub const ACTION: u8 = 16;
}

/// A tile of your team makes you faster, but not while you carry a flag.
pub fn on_team_tile(map: &GameMap, x: f64, y: f64, team: u8, carries: bool) -> bool {
    let piece = map.piece_index(x, y).map(|i| &map.pieces[i]);
    !carries && piece.is_some_and(|p| p.kind == Kind::Tile && (p.team == 0 || p.team == team))
}

/// The held keys push on each axis by itself, so a ball is faster on a diagonal. Above the top speed a key does nothing,
/// but it does not brake either: a boost carries on.
pub fn push(b: &mut Body, keys: u8, quick: bool, tile: bool) {
    let top = if tile { TILE_TOP } else { TOP };
    let by = match (tile, quick) {
        (true, true) => QUICK_TILE_PUSH,
        (true, false) => TILE_PUSH,
        (false, true) => QUICK_PUSH,
        (false, false) => PUSH,
    } / TICKS as f64;
    if keys & key::RIGHT != 0 && b.vx < top { b.vx += by }
    if keys & key::LEFT != 0 && b.vx > -top { b.vx -= by }
    if keys & key::DOWN != 0 && b.vy < top { b.vy += by }
    if keys & key::UP != 0 && b.vy > -top { b.vy -= by }
}

/// A boost keeps the direction and sets the speed. Gives false for a ball that stands still.
pub fn boost(b: &mut Body) -> bool {
    let faster = b.vx.abs().max(b.vy.abs());
    if faster < 0.01 {
        return false;
    }
    b.vx *= BOOST / faster;
    b.vy *= BOOST / faster;
    true
}

pub fn blast(b: &mut Body, x: f64, y: f64, force: Blast) {
    let (dx, dy) = (b.x - x, b.y - y);
    let far = dx.hypot(dy);
    if far >= force.reach || far < 1e-4 {
        return;
    }
    let by = force.strength * (1.0 - far / force.reach);
    b.vx += dx / far * by;
    b.vy += dy / far * by;
}

pub fn pull(b: &mut Body, x: f64, y: f64) {
    let (dx, dy) = (x - b.x, y - b.y);
    let far = dx.hypot(dy);
    if far >= WELL.reach || far < 1e-4 {
        return;
    }
    let by = WELL.strength / (far * far) / TICKS as f64;
    b.vx += dx / far * by;
    b.vy += dy / far * by;
}
