//! Turns wall tiles into closed outlines, for the physics and for drawing. Tiles that lie side by side become one shape.
use std::collections::{HashMap, HashSet};

pub type Point = [f64; 2];
pub type Loop = Vec<Point>;
type Corner = (i32, i32);

/// The corners of each wall tile, in the order that keeps the solid side on the left.
fn corners(tile: u8) -> &'static [Corner] {
    match tile {
        b'#' => &[(0, 0), (1, 0), (1, 1), (0, 1)],
        b'7' => &[(0, 0), (1, 0), (0, 1)],
        b'9' => &[(0, 0), (1, 0), (1, 1)],
        b'3' => &[(1, 0), (1, 1), (0, 1)],
        b'1' => &[(0, 0), (1, 1), (0, 1)],
        _ => &[],
    }
}
pub fn is_wall(tile: u8) -> bool {
    !corners(tile).is_empty()
}

fn turn(a: Corner, b: Corner, c: Corner) -> f64 {
    let (ux, uy, vx, vy) = (b.0 - a.0, b.1 - a.1, c.0 - b.0, c.1 - b.1);
    ((ux * vy - uy * vx) as f64).atan2((ux * vx + uy * vy) as f64)
}

pub fn outline(width: usize, tiles: &[u8]) -> Vec<Loop> {
    // All sides of all wall tiles. A side that two tiles share appears once in each direction: both go.
    let mut sides: Vec<(Corner, Corner)> = Vec::new();
    for (i, &tile) in tiles.iter().enumerate() {
        let (x, y, all) = ((i % width) as i32, (i / width) as i32, corners(tile));
        for (k, a) in all.iter().enumerate() {
            let b = all[(k + 1) % all.len()];
            sides.push(((x + a.0, y + a.1), (x + b.0, y + b.1)));
        }
    }
    let every: HashSet<_> = sides.iter().copied().collect();
    sides.retain(|&(a, b)| !every.contains(&(b, a)));
    let mut from: HashMap<Corner, Vec<Corner>> = HashMap::new();
    for &(a, b) in &sides {
        from.entry(a).or_default().push(b);
    }

    // Walk along the sides until each walk is back where it began.
    let mut loops = Vec::new();
    for &(start, second) in &sides {
        if !from[&start].contains(&second) {
            continue;
        }
        let (mut path, mut at, mut next) = (vec![start], start, second);
        loop {
            from.get_mut(&at).unwrap().retain(|&p| p != next);
            if next == start {
                break;
            }
            path.push(next);
            // where two walls meet at one corner, stay with the wall we are on
            let ways = &from[&next];
            let onward = ways.iter().copied().max_by(|&p, &q| turn(at, next, p).total_cmp(&turn(at, next, q))).unwrap();
            (at, next) = (next, onward);
        }
        loops.push(tidy(&path));
    }
    loops
}

/// Leaves out corners on a straight line. Box2D wants four corners or more, so a lone triangle gets one in a side.
fn tidy(path: &[Corner]) -> Loop {
    let n = path.len();
    let bends = |i: usize| turn(path[(i + n - 1) % n], path[i], path[(i + 1) % n]).abs() > 1e-6;
    let mut out: Loop = (0..n).filter(|&i| bends(i)).map(|i| [path[i].0 as f64, path[i].1 as f64]).collect();
    if out.len() == 3 {
        out.push([(out[2][0] + out[0][0]) / 2.0, (out[2][1] + out[0][1]) / 2.0]);
    }
    out
}
