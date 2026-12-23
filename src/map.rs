//! Reads a map: a PNG with one pixel for each tile, and a JSON file with buttons, gates, portals and starting places.
//! In the files the two teams are red and blue. Here they are 1 and 2.
use crate::outline::{is_wall, outline, Loop};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SIDE_MAX: u32 = 200;

/// What travels over the net: the tiles as text and the JSON as it was.
#[derive(Clone, Serialize, Deserialize)]
pub struct MapFile {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub tiles: String,
    pub json: Value,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Flag,
    Boost,
    Bomb,
    Spike,
    Portal,
    Power,
    Well,
    Button,
    Gate,
    End,
    Tile,
}

/// A gate holds the number of the team that may pass, or one of these.
pub const OPEN: u8 = 0;
pub const CLOSED: u8 = 3;

#[derive(Clone, Serialize)]
pub struct Piece {
    pub kind: Kind,
    /// 0: for everyone
    pub team: u8,
    /// the middle
    pub x: f64,
    pub y: f64,
    /// a portal's exit
    pub to: Option<usize>,
    /// a portal's rest after a trip, in ticks
    #[serde(skip)]
    pub rest: i32,
    /// the gates and bombs of a button
    #[serde(skip)]
    pub works: Vec<usize>,
    /// a gate as it is when nobody presses a button
    #[serde(skip)]
    pub gate: u8,
}

#[derive(Clone)]
pub struct Spawn {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub weight: f64,
}

#[derive(Clone)]
pub struct GameMap {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<u8>,
    pub walls: Vec<Loop>,
    pub pieces: Vec<Piece>,
    /// for each tile, the piece on it
    piece_at: Vec<Option<u16>>,
    /// by team, the first place is not used
    pub spawns: [Vec<Spawn>; 3],
}

/// color in the picture, and the character used here
const COLORS: [([i32; 3], u8); 33] = [
    ([212, 212, 212], b'.'), ([255, 255, 255], b'.'), ([0, 0, 0], b' '), ([120, 120, 120], b'#'),
    ([64, 128, 80], b'7'), ([64, 80, 128], b'9'), ([128, 64, 112], b'3'), ([128, 112, 64], b'1'),
    ([255, 0, 0], b'R'), ([0, 0, 255], b'B'), ([128, 128, 0], b'Y'),
    ([255, 128, 128], b'R'), ([128, 128, 255], b'B'), ([101, 101, 0], b'Y'),
    ([185, 0, 0], b'['), ([25, 0, 148], b']'), ([155, 0, 0], b'r'), ([0, 0, 155], b'b'),
    ([255, 255, 0], b'o'), ([255, 115, 115], b'm'), ([115, 115, 255], b'n'),
    ([202, 192, 0], b'p'), ([204, 51, 0], b'u'), ([0, 102, 204], b'v'),
    ([0, 255, 0], b'%'), ([55, 55, 55], b'*'), ([255, 128, 0], b'@'), ([32, 32, 32], b'G'),
    ([185, 122, 87], b'x'), ([0, 117, 0], b'g'),
    ([220, 186, 186], b'('), ([187, 184, 221], b')'), ([220, 220, 186], b'='),
];

fn piece_of(tile: u8) -> Option<(Kind, u8)> {
    Some(match tile {
        b'R' => (Kind::Flag, 1),
        b'B' => (Kind::Flag, 2),
        b'Y' => (Kind::Flag, 0),
        b'[' => (Kind::End, 1),
        b']' => (Kind::End, 2),
        b'o' => (Kind::Boost, 0),
        b'm' => (Kind::Boost, 1),
        b'n' => (Kind::Boost, 2),
        b'p' => (Kind::Portal, 0),
        b'u' => (Kind::Portal, 1),
        b'v' => (Kind::Portal, 2),
        b'%' => (Kind::Power, 0),
        b'*' => (Kind::Spike, 0),
        b'@' => (Kind::Bomb, 0),
        b'G' => (Kind::Well, 0),
        b'x' => (Kind::Button, 0),
        b'g' => (Kind::Gate, 0),
        b'(' => (Kind::Tile, 1),
        b')' => (Kind::Tile, 2),
        b'=' => (Kind::Tile, 0),
        _ => return None,
    })
}

/// Some drawing programs change a color by a shade: a color a few steps off still counts. Any other is a wall.
fn tile_of(pixel: [u8; 4]) -> u8 {
    if pixel[3] < 128 {
        return b' ';
    }
    let off = |rgb: &[i32; 3]| (0..3).map(|k| (pixel[k] as i32 - rgb[k]).abs()).sum::<i32>();
    let (rgb, tile) = COLORS.iter().min_by_key(|(rgb, _)| off(rgb)).unwrap();
    if off(rgb) < 25 { *tile } else { b'#' }
}

pub fn read_map(png: &[u8], json: &str, name: &str) -> Result<MapFile, String> {
    let mut decoder = png::Decoder::new(png);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| "This is not a PNG picture.")?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > SIDE_MAX || height > SIDE_MAX {
        return Err(format!("This picture is {width} by {height}. A map has one pixel a tile and is at most {SIDE_MAX} by {SIDE_MAX}."));
    }
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).map_err(|_| "This PNG is broken.")?;
    let samples = info.color_type.samples();
    let tiles = data[..info.buffer_size()].chunks(samples).map(|p| {
        tile_of(match samples {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        }) as char
    });
    let json: Value = serde_json::from_str(json).map_err(|_| "The JSON file is broken.")?;
    if !json.is_object() {
        return Err("The JSON file does not hold a map.".into());
    }
    let title = json["info"]["name"].as_str().filter(|title| !title.is_empty()).unwrap_or(name);
    Ok(MapFile { name: title.chars().take(60).collect(), width: width as usize, height: height as usize, tiles: tiles.collect(), json })
}

impl GameMap {
    pub fn new(file: &MapFile) -> Result<GameMap, String> {
        let (width, height, tiles) = (file.width, file.height, file.tiles.as_bytes().to_vec());
        if tiles.len() != width * height {
            return Err("The number of tiles does not fit the size.".into());
        }
        let json = &file.json; // what is missing in it reads as null
        let mut pieces = Vec::new();
        let mut piece_at = vec![None; tiles.len()];
        let mut spawns: [Vec<Spawn>; 3] = Default::default();

        for (i, &tile) in tiles.iter().enumerate() {
            let (x, y) = ((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
            if tile == b'r' || tile == b'b' {
                spawns[if tile == b'r' { 1 } else { 2 }].push(Spawn { x, y, radius: 1.0, weight: 1.0 });
            }
            if let Some((kind, team)) = piece_of(tile) {
                piece_at[i] = Some(pieces.len() as u16);
                pieces.push(Piece { kind, team, x, y, to: None, rest: 0, works: Vec::new(), gate: OPEN });
            }
        }
        let mut map = GameMap { width, height, tiles, walls: Vec::new(), pieces, piece_at, spawns };
        map.walls = outline(width, &map.tiles);

        let index = |spot: &Value| map.piece_index(spot["x"].as_f64()? + 0.5, spot["y"].as_f64()? + 0.5);
        let mut settled = map.pieces.clone();
        for (i, piece) in settled.iter_mut().enumerate() {
            let key = format!("{},{}", piece.x - 0.5, piece.y - 0.5);
            match piece.kind {
                Kind::Gate => {
                    piece.gate = match json["fields"][&key]["defaultState"].as_str() {
                        Some("on") => CLOSED,
                        Some("red") => 1,
                        Some("blue") => 2,
                        _ => OPEN,
                    }
                }
                Kind::Button => {
                    let targets = json["switches"][&key]["toggle"].as_array().into_iter().flatten();
                    piece.works = targets.filter_map(|target| index(&target["pos"])).collect();
                }
                Kind::Portal => {
                    let portal = &json["portals"][&key];
                    piece.to = index(&portal["destination"]).filter(|&to| to != i && map.pieces[to].kind == Kind::Portal);
                    piece.rest = (portal["cooldown"].as_f64().unwrap_or(0.0) / 1000.0 * 60.0).round() as i32;
                }
                _ => {}
            }
        }
        map.pieces = settled;

        // starting places: from the JSON, else the tiles, else around the team's flag or end zone
        for (team, color) in [(1, "red"), (2, "blue")] {
            let given = json["spawnPoints"][color].as_array().into_iter().flatten().filter_map(|spot| {
                let number = |name: &str| spot[name].as_f64();
                Some(Spawn { x: number("x")? + 0.5, y: number("y")? + 0.5, radius: number("radius").unwrap_or(1.0), weight: number("weight").unwrap_or(1.0) })
            });
            let given: Vec<Spawn> = given.collect();
            if !given.is_empty() {
                map.spawns[team] = given;
            }
            if map.spawns[team].is_empty() {
                let home = map.pieces.iter().find(|p| p.team as usize == team && matches!(p.kind, Kind::Flag | Kind::End));
                let (x, y) = home.map_or((width as f64 / 2.0, height as f64 / 2.0), |p| (p.x, p.y));
                map.spawns[team] = vec![Spawn { x, y, radius: 4.0, weight: 1.0 }];
            }
        }
        Ok(map)
    }

    /// the number of the tile at this place
    pub fn tile_index(&self, x: f64, y: f64) -> Option<usize> {
        let inside = x >= 0.0 && y >= 0.0 && x < self.width as f64 && y < self.height as f64;
        inside.then(|| y as usize * self.width + x as usize)
    }
    pub fn piece_on(&self, tile: usize) -> Option<usize> {
        self.piece_at.get(tile).copied().flatten().map(usize::from)
    }
    pub fn piece_index(&self, x: f64, y: f64) -> Option<usize> {
        self.piece_on(self.tile_index(x, y)?)
    }

    /// Is the ground around this point free: no wall, no empty space, and nothing that would pop a ball?
    pub fn is_clear(&self, x: f64, y: f64) -> bool {
        [-0.5, 0.0, 0.5].iter().all(|dx| {
            [-0.5, 0.0, 0.5].iter().all(|dy| {
                self.tile_index(x + dx, y + dy).is_some_and(|i| !is_wall(self.tiles[i]) && !b" *gG@".contains(&self.tiles[i]))
            })
        })
    }
}
