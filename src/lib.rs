//! Capture the flag with rolling balls. Start reading in game.rs, the rules are there.
pub mod bots;
pub mod box2d;
pub mod game;
pub mod map;
pub mod numbers;
pub mod outline;
pub mod page;
pub mod physics;
#[cfg(not(target_arch = "wasm32"))]
pub mod room;
#[cfg(not(target_arch = "wasm32"))]
pub mod train;
