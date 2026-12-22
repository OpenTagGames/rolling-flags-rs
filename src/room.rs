//! One game on the server, with the people who play in it and the bots that fill the empty places.
//! Sockets never wait: whatever has come is read at the start of a tick, and news is written at its end.
use crate::bots::{Bots, NAMES};
use crate::game::{Event, Game, Phase};
use crate::map::{GameMap, MapFile};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};
use tungstenite::{Error, Message, WebSocket};

pub type Socket = WebSocket<TcpStream>;

struct Player {
    socket: Socket,
    name: String,
    ball: usize,
    waiting: VecDeque<(u32, u8)>,
    ack: u32,
}

/// What a page may send.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Say {
    Join { name: String },
    Keys { n: u32, keys: u8 },
}

#[derive(Serialize)]
struct Start<'a> {
    r#type: &'a str,
    map: &'a MapFile,
    me: usize,
}

pub struct Room {
    pub game: Game,
    /// sent so far
    pub bytes: usize,
    file: MapFile,
    players: Vec<Player>,
    bots: Bots,
    /// how many balls there should be, people and bots together
    balls: usize,
    events: Vec<Event>,
}

fn seed() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |now| now.as_millis() as u32)
}

impl Room {
    pub fn new(file: MapFile, balls: usize) -> Result<Room, String> {
        let game = Game::new(GameMap::new(&file)?, seed());
        Ok(Room { game, bytes: 0, file, players: Vec::new(), bots: Bots::default(), balls, events: Vec::new() })
    }

    /// The next game, on another map.
    pub fn change(&mut self, file: MapFile) -> Result<(), String> {
        self.game = Game::new(GameMap::new(&file)?, seed());
        self.file = file;
        for p in 0..self.players.len() {
            self.start(p);
        }
        Ok(())
    }
    /// The game is over and its result was shown long enough.
    pub fn is_over(&self) -> bool {
        self.game.phase == Phase::Over && self.game.tick >= self.game.ends_at
    }

    pub fn join(&mut self, socket: Socket, name: &str) {
        if self.players.len() < 16 && socket.get_ref().set_nonblocking(true).is_ok() {
            self.players.push(Player { socket, name: name.chars().take(16).collect(), ball: 0, waiting: VecDeque::new(), ack: 0 });
            self.start(self.players.len() - 1);
        }
    }
    fn start(&mut self, p: usize) {
        let team = self.game.smaller_team();
        let player = &mut self.players[p];
        if let Some(ball) = self.game.add(&player.name, team) {
            player.ball = ball;
            player.waiting.clear();
            let text = serde_json::to_string(&Start { r#type: "start", map: &self.file, me: ball }).unwrap();
            self.bytes += text.len();
            let _ = player.socket.send(Message::Text(text)); // a broken line shows itself at the next read
        }
    }

    /// Reads what people sent, and takes out who is gone.
    fn listen(&mut self) {
        let game = &mut self.game;
        self.players.retain_mut(|player| loop {
            match player.socket.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(Say::Keys { n, keys }) = serde_json::from_str(&text) {
                        player.waiting.push_back((n, keys & 31));
                    }
                }
                Ok(_) => {}
                Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
                Err(_) => {
                    game.remove(player.ball);
                    return false;
                }
            }
        });
        for player in &mut self.players {
            // One press of keys for each tick. A few may wait, for a line that stutters, but not many: waiting is delay.
            while player.waiting.len() > 8 {
                player.ack = player.waiting.pop_front().unwrap().0;
            }
            if let (Some((n, keys)), Some(ball)) = (player.waiting.pop_front(), game.ball_mut(player.ball)) {
                (player.ack, ball.keys) = (n, keys);
            }
        }
    }

    /// Bots fill the empty places, on the side that has fewer balls.
    fn fill(&mut self) {
        let is_bot = |id: usize| self.players.iter().all(|p| p.ball != id);
        let bots: Vec<(usize, u8)> = self.game.balls.iter().filter(|b| is_bot(b.id)).map(|b| (b.id, b.team)).collect();
        let (one, two) = (self.game.count(1), self.game.count(2));
        let wanted = self.balls.saturating_sub(self.players.len());
        if bots.len() > wanted || (!bots.is_empty() && one.abs_diff(two) > 1) {
            let crowded = if one > two { 1 } else { 2 };
            let out = bots.iter().find(|(_, team)| *team == crowded).unwrap_or(&bots[0]).0;
            self.game.remove(out);
        } else if bots.len() < wanted {
            let name = NAMES.iter().find(|name| self.game.balls.iter().all(|b| b.name != **name)).unwrap_or(&"Bot");
            self.game.add(name, self.game.smaller_team());
        }
    }

    pub fn tick(&mut self) {
        self.listen();
        self.fill();
        let players = &self.players;
        self.bots.think_all(&mut self.game, |id| players.iter().all(|p| p.ball != id));
        self.game.step();
        self.events.append(&mut self.game.events);
        if self.game.tick % 2 == 0 && !self.players.is_empty() {
            // the same for everybody but the first number, so it is written only once
            let state = serde_json::to_string(&self.game.save()).unwrap();
            let events = serde_json::to_string(&self.events).unwrap();
            for player in &mut self.players {
                let text = format!(r#"{{"type":"state","ack":{},"state":{state},"events":{events}}}"#, player.ack);
                self.bytes += text.len();
                let _ = player.socket.send(Message::Text(text));
            }
        }
        if self.game.tick % 2 == 0 {
            self.events.clear();
        }
    }
}
