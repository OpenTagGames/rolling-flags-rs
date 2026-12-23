//! What a room costs on this computer: cargo run --release --bin bench. It prints a table and takes about six minutes.
//!
//! (a) the rules and the physics alone, 8 balls with keys that were recorded before
//! (b) the same with 8 bots that think
//! (c) 8 people over WebSocket who send keys and get news, no bots
//! (d) 1 person over WebSocket and 7 bots
//!
//! The people of (c) and (d) are a second process of this program. On a machine with one core it takes a share of that
//! core. To leave the core to the rooms, let another computer play the people:
//!
//!   cargo run --release --bin bench -- --listen 9000            on the machine that is measured
//!   cargo run --release --bin bench -- --play <address>:9000    on the other one
use rolling_flags::bots::Bots;
use rolling_flags::game::Game;
use rolling_flags::map::{read_map, GameMap, MapFile};
use rolling_flags::room::{Room, Socket};
use serde::{Deserialize, Serialize};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::{accept_hdr, client, Message};

const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// twenty seconds
const KEYS: usize = 1200;
/// Box2D is built here for 8192 worlds
const MOST: usize = 8000;
type Keys = Vec<Vec<u8>>;

fn main() {
    let option = |name: &str| std::env::args().skip_while(|arg| arg != name).nth(1);
    if let Some(address) = option("--play") {
        // each row is a new process that must be found again
        let mut misses = 0;
        while misses < 15 {
            misses = if play_people(&address).is_some() { 0 } else { misses + 1 };
            sleep(Duration::from_secs(1));
        }
        return;
    }
    let seconds = option("--seconds").unwrap_or("4".into());
    match option("--row") {
        Some(row) => measure(&ROWS[row.parse::<usize>().unwrap()], option("--listen"), seconds.parse().unwrap()),
        None => measure_all(option("--listen"), &seconds),
    }
}

/// Each row runs in a process of its own, so that no row stands on memory that an earlier one left behind.
fn measure_all(listen: Option<String>, seconds: &str) {
    if let Some(port) = &listen {
        println!("Now start the people on another computer: cargo run --release --bin bench -- --play <address of this one>:{port}");
    }
    let mut lines = String::new();
    for row in ["0", "1", "2", "3"] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--row", row, "--seconds", seconds]).stderr(Stdio::inherit());
        if let Some(port) = &listen {
            command.args(["--listen", port]);
        }
        let answer = command.output().unwrap();
        if !answer.status.success() {
            std::process::exit(1);
        }
        let line = String::from_utf8_lossy(&answer.stdout).to_string();
        print!("{line}");
        lines += &line;
    }
    let place = if listen.is_some() { "another" } else { "this" };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    println!("\nRust, {}, {cores} cores, {} {}, people on {place} computer\n", processor(), std::env::consts::OS, std::env::consts::ARCH);
    println!("| | step, mean ms | step, slowest in 100, ms | rooms on a core | memory a room, MB | KB a second to each player |\n|---|---|---|---|---|---|");
    print!("{lines}");
}

// The people: they connect, press the recorded keys 60 times a second, and read what comes

#[derive(Default, Serialize, Deserialize)]
struct Order {
    rooms: usize,
    each: usize,
    keys: Keys,
}

/// Gives nothing when nobody answers at this address.
fn play_people(address: &str) -> Option<()> {
    let connect = |path: &str| {
        let stream = TcpStream::connect(address).ok()?;
        stream.set_nodelay(true).ok()?;
        let (socket, _) = client(format!("ws://{address}/{path}"), stream).ok()?;
        Some(socket)
    };
    let mut control = connect("control")?;
    control.get_ref().set_nonblocking(true).unwrap();
    let (mut people, mut order, mut n) = (Vec::new(), Order::default(), 0);
    let mut due = Instant::now();
    loop {
        match control.read() {
            Ok(Message::Text(text)) => {
                order = serde_json::from_str(&text).unwrap();
                people.clear();
                for i in 0..order.rooms * order.each {
                    // when very many come at once some are turned away: they knock again
                    let knock = |_| connect(&(i / order.each).to_string()).or_else(|| { sleep(Duration::from_millis(50)); None });
                    let Some(mut person) = (0..100).find_map(knock) else { break };
                    let _ = person.send(Message::Text(r#"{"type":"join","name":"Player"}"#.into()));
                    let _ = person.get_ref().set_nonblocking(true);
                    people.push(person);
                }
                due = Instant::now();
            }
            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => return Some(()),
            Ok(_) => {}
        }
        for (i, person) in people.iter_mut().enumerate() {
            while person.read().is_ok() {}
            let _ = person.send(Message::Text(format!(r#"{{"type":"keys","n":{n},"keys":{}}}"#, order.keys[i % 8][n % KEYS])));
        }
        n += 1;
        due += TICK;
        sleep(due.saturating_duration_since(Instant::now()));
    }
}

// The rooms

trait Table {
    fn tick(&mut self);
    fn bytes(&self) -> usize {
        0
    }
}
struct Bare {
    game: Game,
    bots: Bots,
    recorded: Option<Keys>,
}
impl Bare {
    fn new(file: &MapFile, seed: u32, recorded: Option<Keys>) -> Bare {
        let mut game = Game::new(GameMap::new(file).unwrap(), seed);
        for i in 0..8 {
            game.add(&format!("Bot {i}"), game.smaller_team());
        }
        Bare { game, bots: Bots::default(), recorded }
    }
}
impl Table for Bare {
    fn tick(&mut self) {
        let tick = self.game.tick as usize % KEYS;
        match &self.recorded {
            Some(keys) => self.game.balls.iter_mut().for_each(|ball| ball.keys = keys[ball.id][tick]),
            None => self.bots.think_all(&mut self.game, |_| true),
        }
        // a game that is over stands still and would cost nothing
        self.game.score = [0; 3];
        self.game.ends_at = self.game.tick + 1000;
        self.game.step();
    }
}
impl Table for Room {
    fn tick(&mut self) {
        Room::tick(self);
        self.game.score = [0; 3];
        self.game.ends_at = self.game.tick + 1000;
    }
    fn bytes(&self) -> usize {
        self.bytes
    }
}

struct Run {
    busy: f64,
    late: f64,
    mean: f64,
    slow: f64,
    bytes: f64,
    memory: f64,
}
impl Run {
    fn fits(&self) -> bool {
        self.busy <= 0.75 && self.late <= 0.01
    }
}
struct Row {
    name: &'static str,
    people: usize,
    bots: bool,
}
const ROWS: [Row; 4] = [
    Row { name: "(a) rules and physics only", people: 0, bots: false },
    Row { name: "(b) with 8 bots", people: 0, bots: true },
    Row { name: "(c) 8 people online, no bots", people: 8, bots: false },
    Row { name: "(d) 1 person online, 7 bots", people: 1, bots: true },
];

fn measure(row: &Row, listen: Option<String>, seconds: f64) {
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/maps/twin-wells");
    let file = read_map(&std::fs::read(format!("{docs}.png")).unwrap(), &std::fs::read_to_string(format!("{docs}.json")).unwrap(), "").unwrap();

    // the recorded keys: twenty seconds of eight bots
    let mut model = Bare::new(&file, 1, None);
    let mut keys: Keys = vec![Vec::new(); 8];
    for _ in 0..KEYS {
        model.tick();
        model.game.balls.iter().for_each(|ball| keys[ball.id].push(ball.keys));
    }

    let host = if listen.is_some() { "0.0.0.0" } else { "127.0.0.1" };
    let listener = TcpListener::bind(format!("{host}:{}", listen.as_deref().unwrap_or("0"))).expect("this port is taken");
    let port = listener.local_addr().unwrap().port();
    let (door, people) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || welcome(stream, &door));
        }
    });
    let mut players = Command::new(std::env::current_exe().unwrap());
    let players = listen.is_none().then(|| players.args(["--play", &format!("127.0.0.1:{port}")]).spawn().unwrap());
    let (_, control) = people.recv().unwrap();
    let mut bench = Bench { file, keys, people, control, seconds };

    bench.run(row, 1); // so that everything is loaded before memory is measured
    let few = bench.run(row, 40);
    // the most rooms that leave a quarter of the core free and are not late more than once in a hundred steps
    let (mut good, mut bad) = (0, usize::MAX);
    let mut count = ((0.6 / few.busy * 40.0) as usize).max(1);
    while good < MOST && (good == 0 || bad - good > (good / 25).max(1)) {
        count = count.min(MOST);
        let mut run = bench.run(row, count);
        if !run.fits() {
            run = bench.run(row, count); // another program may have been in the way: only two misses count
        }
        if run.fits() { good = count } else { bad = count }
        if bad <= 1 {
            break;
        }
        count = match (good, bad) {
            (_, usize::MAX) => (count as f64 * (0.74 / run.busy).clamp(1.05, 1.5)).ceil() as usize,
            (0, _) => (bad as f64 * 0.7) as usize,
            _ => (good + bad) / 2,
        };
    }
    let bytes = if row.people > 0 { format!("{:.1}", few.bytes / 1000.0) } else { "-".into() };
    println!("| {} | {:.3} | {:.3} | {good} | {:.2} | {bytes} |", row.name, few.mean, few.slow, few.memory);
    if let Some(mut players) = players {
        let _ = players.kill();
        let _ = players.wait();
    }
}

/// A new line: the path says for which room, or that it is the one that takes orders.
fn welcome(stream: TcpStream, door: &Sender<(Option<usize>, Socket)>) {
    let _ = stream.set_nodelay(true);
    let mut room = None;
    let look = |request: &Request, response: Response| {
        room = request.uri().path().trim_start_matches('/').parse().ok();
        Ok(response)
    };
    let Ok(mut socket) = accept_hdr(stream, look) else { return };
    if room.is_none() || socket.read().is_ok() {
        let _ = door.send((room, socket));
    }
}

struct Bench {
    file: MapFile,
    keys: Keys,
    people: Receiver<(Option<usize>, Socket)>,
    control: Socket,
    seconds: f64,
}

impl Bench {
    fn order(&mut self, rooms: usize, each: usize) {
        let order = Order { rooms, each, keys: self.keys.clone() };
        self.control.send(Message::Text(serde_json::to_string(&order).unwrap())).expect("the people are gone");
    }

    /// So many rooms together for some seconds.
    fn run(&mut self, row: &Row, count: usize) -> Run {
        let before = memory();
        let mut rooms: Vec<Box<dyn Table>> = if row.people > 0 {
            let balls = if row.bots { 8 } else { 0 };
            let mut rooms: Vec<Room> = (0..count).map(|_| Room::new(self.file.clone(), balls).unwrap()).collect();
            self.order(count, row.people);
            for _ in 0..count * row.people {
                let Ok((room, socket)) = self.people.recv_timeout(Duration::from_secs(5)) else {
                    panic!("Not all {} people could connect. Allow more open files: ulimit -n 20000", count * row.people);
                };
                rooms[room.unwrap()].join(socket, "Player");
            }
            rooms.into_iter().map(|room| Box::new(room) as Box<dyn Table>).collect()
        } else {
            (0..count).map(|i| Box::new(Bare::new(&self.file, i as u32 + 1, (!row.bots).then(|| self.keys.clone()))) as Box<dyn Table>).collect()
        };
        steps(&mut rooms, 2.0, count * row.people);
        let mut run = steps(&mut rooms, self.seconds, count * row.people);
        run.memory = (memory() - before) / count as f64;
        if row.people > 0 {
            self.order(0, 1);
        }
        run
    }
}

/// Every room does a step 60 times a second. busy: the share of the time in which this thread worked, the net included.
/// late: the share of the steps that were not over when the next ones were due.
fn steps(rooms: &mut [Box<dyn Table>], seconds: f64, people: usize) -> Run {
    let total = (seconds * 60.0) as usize;
    let sent = |rooms: &[Box<dyn Table>]| rooms.iter().map(|room| room.bytes()).sum::<usize>();
    let (mut times, mut late, bytes, begin) = (Vec::with_capacity(total * rooms.len()), 0, sent(rooms), Instant::now());
    for n in 0..total {
        let due = begin + TICK * n as u32;
        sleep(due.saturating_duration_since(Instant::now()));
        for room in rooms.iter_mut() {
            let start = Instant::now();
            room.tick();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        if Instant::now() > due + TICK {
            late += 1;
        }
    }
    let spent = begin.elapsed().as_secs_f64().max(seconds);
    let sum: f64 = times.iter().sum();
    times.sort_by(f64::total_cmp);
    Run {
        busy: sum / 1000.0 / spent,
        late: late as f64 / total as f64,
        mean: sum / times.len() as f64,
        slow: times[times.len() * 99 / 100],
        bytes: (sent(rooms) - bytes) as f64 / people.max(1) as f64 / spent,
        memory: 0.0,
    }
}

// This computer

/// What this process holds in memory, in MB.
fn memory() -> f64 {
    let ask = Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    ask.ok().and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok()).unwrap_or(0.0) * 1024.0 / 1e6
}
fn processor() -> String {
    let mac = Command::new("sysctl").args(["-n", "machdep.cpu.brand_string"]).output();
    let linux = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let name = linux.lines().find_map(|line| line.strip_prefix("model name")?.split(": ").nth(1).map(String::from));
    name.or_else(|| Some(String::from_utf8_lossy(&mac.ok()?.stdout).trim().to_string())).unwrap_or("unknown processor".into())
}
