//! Simple bots. Each one picks a place to go to, finds the way over the tiles, and presses the keys that lead there.
use crate::game::{Ball, Game};
use crate::map::{GameMap, Kind, Piece, OPEN};
use crate::outline::is_wall;
use crate::physics::key;
use std::collections::HashMap;
use std::rc::Rc;

pub const NAMES: [&str; 12] = ["Ash", "Birch", "Cedar", "Elm", "Fern", "Hazel", "Ivy", "Juniper", "Laurel", "Maple", "Olive", "Willow"];

/// ticks, about as fast as a person reacts
const THINK_EVERY: i32 = 6;
const STEPS: [(i64, i64, f64); 8] = [(1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 1.42), (1, -1, 1.42), (-1, 1, 1.42), (-1, -1, 1.42)];

#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
}
fn at(b: &Ball) -> Place {
    Place { x: b.body.x, y: b.body.y }
}
fn on(p: &Piece) -> Place {
    Place { x: p.x, y: p.y }
}
fn far(a: Place, b: Place) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn middle(width: usize, tile: usize) -> Place {
    Place { x: (tile % width) as f64 + 0.5, y: (tile / width) as f64 + 0.5 }
}
/// The tile beside this one, when there is one.
fn beside(map: &GameMap, tile: usize, dx: i64, dy: i64) -> Option<usize> {
    let (x, y) = ((tile % map.width) as i64 + dx, (tile / map.width) as i64 + dy);
    (x >= 0 && y >= 0 && x < map.width as i64 && y < map.height as i64).then(|| y as usize * map.width + x as usize)
}

/// What a tile costs a ball of this team: 0 is closed.
fn costs(game: &Game, team: u8) -> Vec<f32> {
    let map = &game.map;
    let kind = |tile: usize| map.piece_on(tile).map(|i| map.pieces[i].kind);
    let closed = |tile: usize| {
        let gate = map.piece_on(tile).map_or(OPEN, |i| game.gates[i]);
        map.tiles[tile] == b' ' || is_wall(map.tiles[tile]) || matches!(kind(tile), Some(Kind::Spike | Kind::Well)) || (gate != OPEN && gate != team)
    };
    (0..map.tiles.len()).map(|tile| {
        if closed(tile) {
            return 0.0;
        }
        let mut cost = match kind(tile) {
            Some(Kind::Bomb | Kind::Portal) => 6.0,
            Some(Kind::Gate) => 3.0,
            _ => 1.0,
        };
        if map.pieces.iter().any(|p| p.kind == Kind::Well && far(on(p), middle(map.width, tile)) < 3.0) {
            cost += 5.0;
        }
        // keep off the edges of things that pop, a ball is nearly as wide as a tile
        for next in STEPS.iter().filter_map(|&(dx, dy, _)| beside(map, tile, dx, dy)) {
            if kind(next) == Some(Kind::Spike) || (kind(next) == Some(Kind::Gate) && closed(next)) {
                cost += 5.0;
            }
        }
        cost
    }).collect()
}

/// For every tile, how far it is to the goal. Spreads out from the goal like water, cheapest tiles first, and back
/// through the portals.
fn distances(map: &GameMap, team: u8, cost: &[f32], goal: usize) -> Vec<f32> {
    let tile = |p: &Piece| map.tile_index(p.x, p.y).unwrap();
    let portals: Vec<(usize, usize)> = map.pieces.iter().filter(|p| p.team == 0 || p.team == team).filter_map(|p| Some((tile(p), tile(&map.pieces[p.to?])))).collect();
    let mut dist = vec![f64::INFINITY; cost.len()];
    let mut rings: Vec<Vec<usize>> = vec![vec![goal]];
    dist[goal] = 0.0;
    let mut ring = 0;
    while ring < rings.len() {
        let mut k = 0;
        while let Some(&here) = rings[ring].get(k) {
            k += 1;
            if dist[here] as usize != ring {
                continue;
            }
            let from = dist[here];
            let mut reach = |next: usize, d: f64| {
                if d < dist[next] - 1e-4 {
                    dist[next] = d;
                    if rings.len() <= d as usize {
                        rings.resize(d as usize + 1, Vec::new());
                    }
                    rings[d as usize].push(next);
                }
            };
            for &(dx, dy, length) in &STEPS {
                let Some(next) = beside(map, here, dx, dy).filter(|&next| cost[next] > 0.0) else { continue };
                // no cutting of corners
                let free = |dx, dy| beside(map, here, dx, dy).is_some_and(|side| cost[side] > 0.0);
                if dx == 0 || dy == 0 || (free(dx, 0) && free(0, dy)) {
                    reach(next, from + length * cost[next] as f64);
                }
            }
            for &(entry, exit) in &portals {
                if exit == here {
                    reach(entry, from + cost[entry] as f64);
                }
            }
        }
        ring += 1;
    }
    dist.into_iter().map(|d| d as f32).collect()
}

fn nearest(me: Place, places: impl Iterator<Item = Place>) -> Option<Place> {
    places.min_by(|&a, &b| far(me, a).total_cmp(&far(me, b)))
}

fn goal_of(game: &Game, me: &Ball) -> Place {
    let (map, here) = (&game.map, at(me));
    let balls = || game.balls.iter().filter(|b| b.alive);
    let enemies = || balls().filter(|b| b.team != me.team);
    let flags = || map.pieces.iter().enumerate().filter(|(_, p)| p.kind == Kind::Flag);
    let home = flags().find(|(_, p)| p.team == me.team).map(|(i, p)| (i, on(p)));

    if me.flag.is_some() {
        if let Some(end) = nearest(here, map.pieces.iter().filter(|p| p.kind == Kind::End && p.team == me.team).map(on)) {
            return end;
        }
        if let Some((_, place)) = home.filter(|&(i, place)| game.is_home(i) || far(here, place) > 5.0) {
            return place;
        }
        // our own flag is gone: stay near home, away from whoever comes
        return match nearest(here, enemies().map(at)) {
            Some(danger) if far(here, danger) < 7.0 => Place { x: 2.0 * here.x - danger.x, y: 2.0 * here.y - danger.y },
            _ => home.map_or(here, |(_, place)| place),
        };
    }
    let carrier = enemies().filter(|b| b.flag.is_some()).min_by(|a, b| far(here, at(a)).total_cmp(&far(here, at(b))));
    // half a second ahead of the one we chase
    let ahead = carrier.map(|c| Place { x: c.body.x + c.body.vx * 0.5, y: c.body.y + c.body.vy * 0.5 });
    // every second bot of a team defends
    let defends = game.balls.iter().filter(|b| b.team == me.team).position(|b| b.id == me.id).unwrap_or(0) % 2 == 1;
    if let (Some(ahead), Some(carrier)) = (ahead, carrier) {
        if defends || far(here, at(carrier)) < 10.0 {
            return ahead;
        }
    }
    let powers = map.pieces.iter().enumerate().filter(|&(i, p)| p.kind == Kind::Power && game.ready_at[i] <= game.tick);
    if let Some(power) = nearest(here, powers.map(|(_, p)| on(p)).filter(|&p| far(here, p) < 6.0)) {
        return power;
    }
    if let (true, Some((_, home))) = (defends, home) {
        // between the flag and whoever is nearest to it, but not on the flag: there nobody could ever take it
        let center = Place { x: map.width as f64 / 2.0, y: map.height as f64 / 2.0 };
        let threat = nearest(home, enemies().map(at)).unwrap_or(center);
        let gap = far(threat, home).max(1e-6);
        let off = (gap / 2.0).clamp(2.5, 5.0);
        return Place { x: home.x + (threat.x - home.x) / gap * off, y: home.y + (threat.y - home.y) / gap * off };
    }
    let open = nearest(here, flags().filter(|&(i, p)| p.team != me.team && game.is_home(i)).map(|(_, p)| on(p)));
    let friend = || nearest(here, balls().filter(|b| b.team == me.team && b.flag.is_some()).map(at));
    open.or(ahead).or_else(friend).or(home.map(|(_, place)| place)).unwrap_or(here)
}

/// The team, the gates, and the goal, if any.
type Key = (u8, Vec<u8>, Option<usize>);

#[derive(Default)]
pub struct Bots {
    keys: HashMap<usize, u8>,
    /// Costs change only with the gates, and distances only with the goal, so both are kept for a while.
    known: HashMap<Key, Rc<Vec<f32>>>,
}

impl Bots {
    fn keep(&mut self, key: Key, make: impl FnOnce() -> Vec<f32>) -> Rc<Vec<f32>> {
        if let Some(value) = self.known.get(&key) {
            return value.clone();
        }
        if self.known.len() >= 30 {
            self.known.clear();
        }
        self.known.entry(key).or_insert(Rc::new(make())).clone()
    }

    /// the keys of one bot for this tick
    pub fn think(&mut self, game: &Game, me: &Ball) -> u8 {
        if (game.tick + me.id as i32) % THINK_EVERY == 0 {
            let keys = if me.alive { self.steer(game, me) } else { 0 };
            self.keys.insert(me.id, keys);
        }
        self.keys.get(&me.id).copied().unwrap_or(0)
    }
    /// sets the keys of every ball for which `is_bot` holds
    pub fn think_all(&mut self, game: &mut Game, is_bot: impl Fn(usize) -> bool) {
        for b in 0..game.balls.len() {
            if is_bot(game.balls[b].id) {
                game.balls[b].keys = self.think(game, &game.balls[b]);
            }
        }
    }

    fn steer(&mut self, game: &Game, me: &Ball) -> u8 {
        let (map, place) = (&game.map, at(me));
        let Some(here) = map.tile_index(place.x, place.y) else { return 0 };
        let cost = self.keep((me.team, game.gates.clone(), None), || costs(game, me.team));
        let goal = goal_of(game, me);
        let mid = |tile: usize| middle(map.width, tile);
        let mut target = map.tile_index(goal.x, goal.y).unwrap_or(here);
        if cost[target] == 0.0 {
            let open = (0..cost.len()).filter(|&tile| cost[tile] > 0.0);
            target = open.min_by(|&a, &b| far(goal, mid(a)).total_cmp(&far(goal, mid(b)))).unwrap_or(here);
        }

        // follow the way for as long as we can see it, and aim at the last tile we see
        let dist = self.keep((me.team, game.gates.clone(), Some(target)), || distances(map, me.team, &cost, target));
        let (mut tile, mut aim) = (here, goal);
        for n in 0..8 {
            if tile == target {
                break;
            }
            let ways = STEPS.iter().filter_map(|&(dx, dy, _)| beside(map, tile, dx, dy));
            let next = ways.fold(tile, |best, way| if dist[way] < dist[best] { way } else { best });
            if next == tile || (n > 0 && !sees(map, &cost, place, mid(next))) {
                break;
            }
            (tile, aim) = (next, mid(next));
        }
        if tile == target && sees(map, &cost, place, goal) {
            aim = goal;
        }

        // an opponent stands in the way: try to get past, now on one side, now on the other
        let (ax, ay) = (aim.x - place.x, aim.y - place.y);
        let blocker = game.balls.iter().filter(|b| b.alive && b.team != me.team && b.flag.is_none()).map(at).find(|&b| {
            far(b, place) < 2.5 && far(b, goal) > 0.6 && (b.x - place.x) * ax + (b.y - place.y) * ay > 0.0
        });
        if let Some(b) = blocker {
            let side = if (me.id as i32 + game.tick / 80) % 2 == 1 { 1.0 } else { -1.0 };
            let past = Place { x: b.x - (b.y - place.y) * side, y: b.y + (b.x - place.x) * side };
            if sees(map, &cost, place, past) {
                aim = past;
            }
        }

        // the speed we want, and a key for each axis on which we are off it
        let gap = far(place, aim).max(1e-6);
        let want = 6.5 * (gap / 1.5).min(1.0);
        let (wx, wy) = ((aim.x - place.x) / gap * want - me.body.vx, (aim.y - place.y) / gap * want - me.body.vy);
        let press = |off: f64, less: u8, more: u8| if off > 0.5 { more } else if off < -0.5 { less } else { 0 };
        let keys = press(wx, key::LEFT, key::RIGHT) | press(wy, key::UP, key::DOWN);

        // about to roll into something that pops: brake
        let danger = [0.15, 0.3, 0.45].iter().any(|seconds| {
            let soon = map.tile_index(place.x + me.body.vx * seconds, place.y + me.body.vy * seconds);
            soon.is_some_and(|tile| match map.piece_on(tile).map(|i| map.pieces[i].kind) {
                Some(Kind::Spike | Kind::Well) => true,
                Some(Kind::Gate) => cost[tile] == 0.0,
                _ => false,
            })
        });
        if danger {
            return if me.body.vx > 0.0 { key::LEFT } else { key::RIGHT } | if me.body.vy > 0.0 { key::UP } else { key::DOWN };
        }
        keys
    }
}

/// Is the straight way free?
fn sees(map: &GameMap, cost: &[f32], from: Place, to: Place) -> bool {
    let gap = far(from, to).max(1e-6);
    let (side_x, side_y) = ((to.y - from.y) / gap * 0.4, (to.x - from.x) / gap * -0.4);
    let n = (gap * 3.0).ceil();
    (1..=n as i32).all(|k| {
        [-1.0, 1.0].iter().all(|side| {
            let part = k as f64 / n;
            let tile = map.tile_index(from.x + (to.x - from.x) * part + side_x * side, from.y + (to.y - from.y) * part + side_y * side);
            tile.is_some_and(|tile| cost[tile] > 0.0 && cost[tile] <= 5.0)
        })
    })
}
