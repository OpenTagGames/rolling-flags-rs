//! The game as WebAssembly for the page. docs/engine.js calls these functions.
//! Text goes in through `input` and comes back through `output`. A room is one game with its bots.
use crate::bots::{Bots, NAMES};
use crate::game::{Event, Game, State};
use crate::map::{read_map, GameMap, MapFile};
use serde::Serialize;
use std::cell::RefCell;

struct Room {
    game: Game,
    bots: Bots,
    events: Vec<Event>,
}

#[derive(Default)]
struct Page {
    input: Vec<u8>,
    output: Vec<u8>,
    rooms: Vec<Option<Room>>,
}

thread_local!(static PAGE: RefCell<Page> = RefCell::default());

fn with<T>(work: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with(|page| work(&mut page.borrow_mut()))
}

impl Page {
    fn answer(&mut self, value: &impl Serialize) {
        self.output.clear();
        serde_json::to_writer(&mut self.output, value).unwrap();
    }
    fn room(&mut self, room: usize) -> &mut Room {
        self.rooms[room].as_mut().unwrap()
    }
}

/// Makes room for text of this length and tells where to write it.
#[no_mangle]
pub extern "C" fn input(length: usize) -> *mut u8 {
    with(|page| {
        page.input.resize(length, 0);
        page.input.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn output() -> *const u8 {
    with(|page| page.output.as_ptr())
}
#[no_mangle]
pub extern "C" fn output_length() -> usize {
    with(|page| page.output.len())
}

/// In: the PNG, the JSON and a name, one after the other. Out: the map as one JSON text, or `{"error": ...}`.
#[no_mangle]
pub extern "C" fn map_read(png: usize, json: usize) {
    with(|page| {
        let (picture, rest) = page.input.split_at(png);
        let (json, name) = rest.split_at(json);
        match read_map(picture, &String::from_utf8_lossy(json), &String::from_utf8_lossy(name)) {
            Ok(map) => page.answer(&map),
            Err(error) => page.answer(&serde_json::json!({ "error": error })),
        }
    })
}

/// In: a map from `map_read` or from the server. Out: its pieces, for drawing. Gives the number of the room, or -1.
#[no_mangle]
pub extern "C" fn room_new(seed: u32, guess: bool) -> i32 {
    with(|page| {
        let map = serde_json::from_slice::<MapFile>(&page.input).map_err(|e| e.to_string()).and_then(|file| GameMap::new(&file));
        let map = match map {
            Ok(map) => map,
            Err(error) => {
                page.answer(&serde_json::json!({ "error": error }));
                return -1;
            }
        };
        page.answer(&map.pieces);
        let mut game = Game::new(map, seed);
        game.guess = guess;
        let room = Some(Room { game, bots: Bots::default(), events: Vec::new() });
        let place = page.rooms.iter().position(Option::is_none).unwrap_or(page.rooms.len());
        page.rooms.resize_with(page.rooms.len().max(place + 1), || None);
        page.rooms[place] = room;
        place as i32
    })
}
#[no_mangle]
pub extern "C" fn room_free(room: usize) {
    with(|page| page.rooms[room] = None)
}

/// Adds a person first, if wanted, and then bots until there are eight balls. The person gets the number 0.
#[no_mangle]
pub extern "C" fn room_fill(room: usize, person: bool) {
    with(|page| {
        let game = &mut page.room(room).game;
        if person {
            game.add("You", game.smaller_team());
        }
        for name in NAMES {
            if game.balls.len() < 8 {
                game.add(name, game.smaller_team());
            }
        }
    })
}

/// One tick. `me` is the person's ball, -1: none. Everybody else is a bot, or, when `bots` is false, keeps still.
#[no_mangle]
pub extern "C" fn room_step(room: usize, me: i32, keys: u8, bots: bool) {
    with(|page| {
        let Room { game, bots: brain, events } = page.room(room);
        for b in 0..game.balls.len() {
            let ball = &game.balls[b];
            game.balls[b].keys = if ball.id as i32 == me { keys } else if bots { brain.think(game, ball) } else { 0 };
        }
        game.step();
        events.append(&mut game.events);
    })
}

/// Online: goes on from the news with this person's own keys. The keys of the others stay as the server said.
#[no_mangle]
pub extern "C" fn room_guess(room: usize, me: usize, keys: u8) {
    with(|page| {
        let game = &mut page.room(room).game;
        if let Some(ball) = game.ball_mut(me) {
            ball.keys = keys;
        }
        game.step();
    })
}
/// In: a state from the server.
#[no_mangle]
pub extern "C" fn room_load(room: usize) {
    with(|page| {
        if let Ok(state) = serde_json::from_slice::<State>(&page.input) {
            page.room(room).game.load(state);
        }
    })
}

/// Out: the state, and what happened since the last time.
#[no_mangle]
pub extern "C" fn room_state(room: usize) {
    with(|page| {
        let Room { game, events, .. } = page.room(room);
        let news = (game.save(), std::mem::take(events));
        page.answer(&news)
    })
}
