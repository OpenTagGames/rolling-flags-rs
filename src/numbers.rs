//! Every number of the game in one place. Lengths are in tiles, speeds in tiles a second, y grows downward.
//! Times are in ticks. PHYSICS.md tells where the numbers come from. The ball's weight, bounce and friction are in
//! native/flag.c, because Box2D needs them there.

pub const TICKS: i32 = 60;
pub const RADIUS: f64 = 0.475;

/// A held key, on each axis by itself: how hard it pushes, and up to which speed.
pub const PUSH: f64 = 3.75;
pub const TOP: f64 = 6.25;
/// with the quick power-up
pub const QUICK_PUSH: f64 = 4.65;
/// on a tile of your team, without a flag
pub const TILE_PUSH: f64 = 5.55;
pub const TILE_TOP: f64 = 12.5;
pub const QUICK_TILE_PUSH: f64 = 6.45;

/// the faster axis leaves a boost at this speed
pub const BOOST: f64 = 18.75;

/// A blast pushes every ball near it straight away: strength in the middle, falling evenly to nothing at reach.
#[derive(Clone, Copy)]
pub struct Blast {
    pub strength: f64,
    pub reach: f64,
}
pub const BOMB: Blast = Blast { strength: 27.5, reach: 7.0 };
/// the blast power-up
pub const ROLLING: Blast = Blast { strength: 14.1, reach: 4.25 };
pub const POP: Blast = Blast { strength: 5.46, reach: 3.5 };
/// at the exit of a portal, for the balls around it
pub const EXIT: Blast = Blast { strength: 5.44, reach: 4.0 };
/// The pull of a gravity well is strength / distance². Its middle pops, like a spike.
pub const WELL: Blast = Blast { strength: 56.25, reach: 3.5 };

/// How close the middle of a ball must come to the middle of a piece.
pub mod touch {
    pub const FLAG: f64 = 0.82;
    pub const SPIKE: f64 = 0.82;
    pub const BOOST: f64 = 0.835;
    pub const BOMB: f64 = 0.84;
    pub const PORTAL: f64 = 0.85;
    pub const BUTTON: f64 = 0.695;
    pub const POWER: f64 = 0.825;
}

pub mod time {
    use super::TICKS;
    pub const RESPAWN: i32 = 3 * TICKS;
    /// added for each time you popped in overtime
    pub const OVERTIME_RESPAWN: i32 = 3 * TICKS;
    /// after a grab nobody can tag you
    pub const SHIELD: i32 = 15;
    pub const BOOST: i32 = 10 * TICKS;
    pub const BOMB: i32 = 30 * TICKS;
    /// a ball that came out of a portal must be off the exit for so long before it can go in again
    pub const PORTAL_REST: i32 = 12;
    pub const POWER: i32 = 60 * TICKS;
    pub const POWER_LASTS: i32 = 20 * TICKS;
    pub const GAME: i32 = 6 * 60 * TICKS;
    /// the result is shown before the next game
    pub const OVER: i32 = 6 * TICKS;
}
pub const CAPTURES_TO_WIN: i32 = 3;
