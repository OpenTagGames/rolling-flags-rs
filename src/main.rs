//! The small server: it hands out the page and runs one game that everybody who opens it plays in.
//! cargo run --release -- [--port 8080] [--map <file.png or a number from the community's map site>] [--bots 6]
use rolling_flags::map::{read_map, MapFile};
use rolling_flags::room::{Room, Say, Socket};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Component, Path};
use std::process::Command;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

const DOCS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs");
const SITE: &str = "https://fortunatemaps.herokuapp.com";

fn main() -> Result<(), String> {
    let option = |name: &str| std::env::args().skip_while(|arg| arg != name).nth(1);
    let port = option("--port").unwrap_or("8080".into());
    let balls = option("--bots").and_then(|n| n.parse().ok()).unwrap_or(6usize).min(12);
    let map = option("--map");
    let mut turn = 0;
    let mut next_map = || {
        turn += 1;
        load_map(map.as_deref(), turn)
    };
    let mut room = Room::new(next_map()?, balls)?;

    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).map_err(|e| format!("Port {port}: {e}"))?;
    let (door, people) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || welcome(stream, &door));
        }
    });
    println!("The game runs. Open one of these addresses in a browser, also on another computer or phone in your network:");
    println!("  http://127.0.0.1:{port}");
    if let Some(address) = own_address() {
        println!("  http://{address}:{port}");
    }

    // 60 ticks a second. After a long sleep, do not hurry through all that were missed.
    let tick = Duration::from_secs(1) / 60;
    let mut due = Instant::now();
    loop {
        for (socket, name) in people.try_iter() {
            room.join(socket, &name);
        }
        room.tick();
        if room.is_over() {
            if let Err(error) = next_map().and_then(|file| room.change(file)) {
                eprintln!("{error}");
            }
        }
        due += tick;
        match due.checked_duration_since(Instant::now()) {
            Some(rest) => std::thread::sleep(rest),
            None if due.elapsed() > Duration::from_millis(500) => due = Instant::now(),
            None => {}
        }
    }
}

/// The address of this computer in its network. Nothing is sent: it only asks which way out would be taken.
fn own_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

// Maps

fn load_map(wanted: Option<&str>, turn: usize) -> Result<MapFile, String> {
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let (png, json, name) = match wanted {
        Some(number) if number.bytes().all(|b| b.is_ascii_digit()) => (from_site(number, "png")?, from_site(number, "json")?, format!("Map {number}")),
        Some(path) => (read(path)?, read(&path.replace(".png", ".json")).unwrap_or(b"{}".to_vec()), path.to_string()),
        None => {
            let list: Vec<serde_json::Value> = serde_json::from_slice(&read(&format!("{DOCS}/maps/list.json"))?).map_err(|e| e.to_string())?;
            let start = std::process::id() as usize; // another first map each time
            let file = list[(start + turn) % list.len()]["file"].as_str().ok_or("The list of maps is broken.")?;
            (read(&format!("{DOCS}/maps/{file}.png"))?, read(&format!("{DOCS}/maps/{file}.json"))?, file.to_string())
        }
    };
    read_map(&png, &String::from_utf8_lossy(&json), &name)
}

/// A page cannot read files of another site by itself, so this server fetches a map for it, with curl. The number holds
/// only digits.
fn from_site(number: &str, kind: &str) -> Result<Vec<u8>, String> {
    let address = format!("{SITE}/{kind}/{number}.{kind}");
    let answer = Command::new("curl").args(["-sfL", "--max-time", "20", &address]).output().map_err(|_| "To open a map by its number, install curl.")?;
    if answer.status.success() { Ok(answer.stdout) } else { Err(format!("There is no map {number}.")) }
}

// The net

/// A new line: somebody who asks for a file of the page, or who wants to play.
fn welcome(mut stream: TcpStream, door: &Sender<(Socket, String)>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_nodelay(true);
    // look at the request without taking it, because the WebSocket library wants to read it itself
    let mut head = [0; 4096];
    let mut length = 0;
    for _ in 0..200 {
        length = stream.peek(&mut head).unwrap_or(0);
        if length == 0 || head[..length].windows(4).any(|end| end == b"\r\n\r\n") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let request = String::from_utf8_lossy(&head[..length]).to_string();
    if request.to_ascii_lowercase().contains("upgrade: websocket") {
        let Ok(mut socket) = tungstenite::accept(stream) else { return };
        let Ok(first) = socket.read() else { return };
        if let Ok(Say::Join { name }) = serde_json::from_str(first.to_text().unwrap_or("")) {
            let _ = door.send((socket, name));
        }
        return;
    }
    let _ = stream.read(&mut head[..length]);
    let path = request.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
    let (status, kind, body) = match file(path) {
        Some((kind, body)) => ("200 OK", kind, body),
        None => ("404 Not Found", "text/plain", b"Not found".to_vec()),
    };
    let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(&body);
}

fn file(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let path = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    let kind = match Path::new(path).extension()?.to_str()? {
        "html" => "text/html",
        "js" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "png" => "image/png",
        "wasm" => "application/wasm",
        _ => "text/plain",
    };
    if let Some((number, end)) = path.strip_prefix("site/").and_then(|file| file.split_once('.')) {
        let good = (1..=8).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit()) && (end == "png" || end == "json");
        return Some((kind, from_site(if good { number } else { return None }, end).ok()?));
    }
    // nothing outside of docs/
    if !Path::new(path).components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let body = std::fs::read(Path::new(DOCS).join(path)).ok()?;
    if path == "index.html" {
        // tells the page that there is a game to join here
        return Some((kind, String::from_utf8_lossy(&body).replace("data-server=\"no\"", "data-server=\"yes\"").into_bytes()));
    }
    Some((kind, body))
}
