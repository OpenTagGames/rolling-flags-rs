//! The physics engine: worlds that hold walls and balls. The C side is native/flag.c.
//! Worlds may live on several threads, each used by one at a time. They are made and removed one after the other.
use crate::outline::Loop;
use std::ffi::{c_float, c_int};
use std::sync::{Mutex, PoisonError};

static DOOR: Mutex<()> = Mutex::new(());

/// A moving ball as Box2D knows it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Body {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub angle: f64,
    pub spin: f64,
}

extern "C" {
    fn shared_buffer() -> *mut c_float;
    fn world_new() -> c_int;
    fn world_free(world: c_int);
    fn wall_add(world: c_int, corners: c_int);
    fn ball_add(world: c_int, ball: c_int);
    fn ball_remove(world: c_int, ball: c_int);
    fn ball_write(world: c_int, ball: c_int);
    fn ball_read(world: c_int, ball: c_int);
    fn world_step(world: c_int, seconds: c_float);
    fn ball_touched(world: c_int, ball: c_int) -> u32;
}

/// The buffer through which numbers go to C and back. Each thread has its own.
fn buffer(length: usize) -> &'static mut [f32] {
    unsafe { std::slice::from_raw_parts_mut(shared_buffer(), length) }
}

pub struct World(c_int);

impl World {
    pub fn new(walls: &[Loop]) -> World {
        let id = {
            let _alone = DOOR.lock().unwrap_or_else(PoisonError::into_inner);
            unsafe { world_new() }
        };
        assert!(id >= 0, "too many games at once");
        for corners in walls {
            assert!(corners.len() <= 16000, "this map has too many corners");
            for (to, from) in buffer(corners.len() * 2).iter_mut().zip(corners.iter().flatten()) {
                *to = *from as f32;
            }
            unsafe { wall_add(id, corners.len() as c_int) };
        }
        World(id)
    }
    pub fn add(&self, ball: usize, body: &Body) {
        unsafe { ball_add(self.0, ball as c_int) };
        self.write(ball, body);
    }
    pub fn remove(&self, ball: usize) {
        unsafe { ball_remove(self.0, ball as c_int) }
    }
    pub fn write(&self, ball: usize, b: &Body) {
        buffer(6).copy_from_slice(&[b.x, b.y, b.vx, b.vy, b.angle, b.spin].map(|n| n as f32));
        unsafe { ball_write(self.0, ball as c_int) }
    }
    pub fn read(&self, ball: usize) -> Body {
        unsafe { ball_read(self.0, ball as c_int) };
        let n = |i: usize| buffer(6)[i] as f64;
        Body { x: n(0), y: n(1), vx: n(2), vy: n(3), angle: n(4), spin: n(5) }
    }
    pub fn step(&self, seconds: f32) {
        unsafe { world_step(self.0, seconds) }
    }
    /// Did these two balls touch in the last step?
    pub fn touched(&self, a: usize, b: usize) -> bool {
        unsafe { ball_touched(self.0, a as c_int) >> b & 1 == 1 }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _alone = DOOR.lock().unwrap_or_else(PoisonError::into_inner);
        unsafe { world_free(self.0) }
    }
}
