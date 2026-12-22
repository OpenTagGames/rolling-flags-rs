use rolling_flags::game::{Ball, Game};
use rolling_flags::map::{GameMap, MapFile};
use serde_json::Value;

/// A game on a map written as text. The characters are those of src/map.rs.
pub fn game_on(rows: &[String], json: Value) -> Game {
    let file = MapFile { name: "Test".into(), width: rows[0].len(), height: rows.len(), tiles: rows.concat(), json };
    Game::new(GameMap::new(&file).unwrap(), 1)
}

/// An empty hall, 40 by 20, with these pieces in it.
pub fn hall(pieces: &[(usize, usize, char)], json: Value) -> Game {
    let tile = |x: usize, y: usize| {
        let edge = x == 0 || y == 0 || x == 39 || y == 19;
        if edge { '#' } else { pieces.iter().find(|p| (p.0, p.1) == (x, y)).map_or('.', |p| p.2) }
    };
    game_on(&(0..20).map(|y| (0..40).map(|x| tile(x, y)).collect()).collect::<Vec<String>>(), json)
}

/// A new ball at this place with this speed. Gives its id.
pub fn put(game: &mut Game, team: u8, x: f64, y: f64, vx: f64, vy: f64) -> usize {
    let id = game.add("Test", team).unwrap();
    place(game, id, x, y, vx, vy);
    id
}
pub fn place(game: &mut Game, id: usize, x: f64, y: f64, vx: f64, vy: f64) {
    let body = &mut game.ball_mut(id).unwrap().body;
    (body.x, body.y, body.vx, body.vy) = (x, y, vx, vy);
}
pub fn ball(game: &Game, id: usize) -> &Ball {
    game.ball(id).unwrap()
}
pub fn run(game: &mut Game, ticks: i32) {
    (0..ticks).for_each(|_| game.step());
}
#[allow(dead_code)]
pub fn close(is: f64, should: f64, by: f64, what: &str) {
    assert!((is - should).abs() <= by, "{what} is {is:.3}, should be {should} within {by}");
}
