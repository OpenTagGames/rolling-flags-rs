/* What the page needs from the game: the Rust code in game.wasm, given a shape that is easy to use. */
let wasm;

export async function load() {
  const answer = await fetch(new URL('game.wasm', import.meta.url)), module = await WebAssembly.compile(await answer.arrayBuffer());
  /* The C library asks for files and a clock. There are none here, and 8 is its number for "no such thing". */
  const imports = {};
  for (const { module: from, name } of WebAssembly.Module.imports(module)) (imports[from] ??= {})[name] = () => 8;
  wasm = (await WebAssembly.instantiate(module, imports)).exports;
  wasm._initialize?.();
}

const bytes = (value) => (value instanceof Uint8Array ? value : new TextEncoder().encode(value));
/* the memory can grow and then moves, so it is asked for again each time */
function write(...parts) {
  const all = parts.map(bytes);
  let at = wasm.input(all.reduce((sum, part) => sum + part.length, 0));
  for (const part of all) {
    new Uint8Array(wasm.memory.buffer).set(part, at);
    at += part.length;
  }
  return all.map((part) => part.length);
}
function answer() {
  const value = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, wasm.output(), wasm.output_length())));
  if (value.error) throw new Error(value.error);
  return value;
}

export async function readMap(png, json = '{}', name = 'Unnamed map') {
  const [pngLength, jsonLength] = write(png, json, name);
  wasm.map_read(pngLength, jsonLength);
  return answer();
}

/* One game in Rust, and a copy of its state for the page. */
class Room {
  constructor(file, guess) {
    write(JSON.stringify(file));
    this.id = wasm.room_new(Date.now() >>> 0, guess);
    const pieces = answer().map((p) => ({ ...p, to: p.to ?? -1 }));
    this.map = { ...file, pieces };
    this.balls = new Map();
  }
  /* reads the state, gives what happened */
  update() {
    wasm.room_state(this.id);
    const [state, events] = answer(), { pieces } = this.map;
    Object.assign(this, { tick: state.tick, endsAt: state.endsAt, phase: state.phase, score: state.score, offers: state.offers });
    this.readyAt = pieces.map(() => 0);
    this.gates = pieces.map(() => 0);
    for (const [i, at] of state.rests) this.readyAt[i] = at;
    for (const [i, gate] of state.gates) this.gates[i] = gate;
    this.balls = new Map(state.balls.map(([id, team, name, , alive, , flag, , powers, , , [x, y, , , angle]]) => [id, { id, team, name, alive, flag: flag ?? -1, powers, x, y, angle }]));
    return events;
  }
  isHome(flag) { return ![...this.balls.values()].some((b) => b.alive && b.flag === flag); }
  free() { wasm.room_free(this.id); }
}

/* A game on this page: either alone against bots, or online. Both have the same shape, so the page need not care. */
export class LocalSession {
  constructor(file, plays) {
    Object.assign(this, { file, botsOn: true, me: plays ? 0 : -1 });
    this.fresh();
  }
  fresh() {
    this.game = new Room(this.file, false);
    wasm.room_fill(this.game.id, this.me >= 0);
    this.game.update();
    if (this.wanted) this.setBots(this.wanted);
  }
  /* how many bots play on each team: { 1: red, 2: blue } */
  bots() { return Object.fromEntries([1, 2].map((team) => [team, [...this.game.balls.values()].filter((b) => b.team === team && b.id !== this.me).length])); }
  /* takes bots away or adds new ones, in the middle of a game: the state goes out of the room, is changed and goes back in */
  setBots(wanted) {
    this.wanted = { ...wanted };
    wasm.room_state(this.game.id);
    const [state] = answer();
    for (const team of [1, 2]) {
      const there = state.balls.filter(([id, of]) => of === team && id !== this.me);
      const gone = new Set(there.slice(wanted[team]).map(([id]) => id));
      state.balls = state.balls.filter(([id]) => !gone.has(id));
      for (let n = there.length; n < wanted[team]; n++) {
        const ids = new Set(state.balls.map(([id]) => id)), names = new Set(state.balls.map(([, , name]) => name));
        let id = 0;
        while (ids.has(id) || (id === 0 && this.me >= 0)) id++;
        /* not alive yet: the game itself puts the new ball at a start of its team on the next tick */
        state.balls.push([id, team, BOT_NAMES.find((name) => !names.has(name)) ?? `Bot ${id}`, 0, false, state.tick + 1, null, 0, [0, 0, 0], 0, 0, [0, 0, 0, 0, 0, 0]]);
      }
    }
    write(JSON.stringify(state));
    wasm.room_load(this.game.id);
    this.game.update();
  }
  step(keys) {
    wasm.room_step(this.game.id, this.me, keys, this.botsOn);
    const events = this.game.update();
    if (this.game.phase === 'over' && this.game.tick >= this.game.endsAt) {
      this.game.free();
      this.fresh();
    }
    return events;
  }
  offset() { return NOWHERE; }
  close() { this.game.free(); }
}
const NOWHERE = { x: 0, y: 0 };
const BOT_NAMES = ['Ash', 'Birch', 'Cedar', 'Elm', 'Fern', 'Hazel', 'Ivy', 'Juniper', 'Laurel', 'Maple', 'Olive', 'Willow'];

/* Online, the server decides. To feel no delay, this page moves your ball at once and keeps the keys it has sent. When
   news from the server comes, it sets every ball to what the server says and plays the keys again that the server had not
   seen yet. If that ends in another place than before, the ball glides there over some ticks and does not jump. */
export class OnlineSession {
  /* started: called at each new game, the first time when there is something to show */
  constructor(address, name, started, ended) {
    Object.assign(this, { me: -1, sent: [], count: 0, events: [], off: new Map() });
    this.socket = new WebSocket(address);
    this.socket.onopen = () => this.socket.send(JSON.stringify({ type: 'join', name }));
    this.socket.onclose = ended;
    this.socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.type === 'start') {
        this.game?.free();
        this.game = new Room(message.map, true);
        this.game.update();
        this.me = message.me;
        this.sent = [];
        this.off.clear();
        started();
      } else if (message.type === 'state') this.news(message);
    };
  }
  news({ state, ack, events }) {
    const { game } = this, before = new Map([...game.balls.values()].filter((b) => b.alive).map((b) => [b.id, { x: b.x + this.offset(b.id).x, y: b.y + this.offset(b.id).y }]));
    write(JSON.stringify(state));
    wasm.room_load(game.id);
    this.sent = this.sent.filter((s) => s.n > ack);
    for (const { keys } of this.sent) wasm.room_guess(game.id, this.me, keys);
    game.update();
    for (const b of game.balls.values()) {
      const was = before.get(b.id), x = (was?.x ?? b.x) - b.x, y = (was?.y ?? b.y) - b.y;
      this.off.set(b.id, Math.hypot(x, y) < 3 ? { x, y } : { x: 0, y: 0 });
    }
    this.events.push(...events);
  }
  step(keys) {
    this.sent.push({ n: ++this.count, keys });
    if (this.sent.length > 60) this.sent.shift(); // the line is dead for a second: stop running ahead
    if (this.socket.readyState === 1) this.socket.send(JSON.stringify({ type: 'keys', n: this.count, keys }));
    wasm.room_guess(this.game.id, this.me, keys);
    this.game.update();
    for (const o of this.off.values()) [o.x, o.y] = [o.x * 0.85, o.y * 0.85];
    return this.events.splice(0);
  }
  offset(ball) { return this.off.get(ball) ?? NOWHERE; }
  close() {
    this.socket.onclose = null;
    this.socket.close();
    this.game?.free();
  }
}
