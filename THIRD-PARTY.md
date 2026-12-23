# What this project is made with

| Part | Licence | Where it is |
|---|---|---|
| [Box2D](https://github.com/erincatto/box2d) v3.2.0 by Erin Catto | MIT, [text](native/box2d/LICENSE) | `native/box2d/`, unchanged, and inside `docs/game.wasm` |
| [Flag texture packs](https://github.com/OpenTagGames/flag-texture-packs) | CC BY 4.0, [text](docs/packs/LICENSE.txt) for the pictures, MIT for `docs/page/walls.js` | ten packs in `docs/packs/`, unchanged, without the splats |
| The rotation maps | they belong to their makers, see [MAPS.md](MAPS.md) | `docs/maps/r*.png` and `.json` |
| [musl](https://musl.libc.org) and [wasi-libc](https://github.com/WebAssembly/wasi-libc), through Zig | MIT | a few math and memory functions inside `docs/game.wasm` |
| [png](https://crates.io/crates/png), [serde](https://crates.io/crates/serde), [serde_json](https://crates.io/crates/serde_json) and what they need | MIT or Apache 2.0, at your choice | fetched by cargo, and inside `docs/game.wasm` |
| [tungstenite](https://crates.io/crates/tungstenite) | MIT or Apache 2.0, at your choice | fetched by cargo, used by the server |
| [rayon](https://crates.io/crates/rayon) | MIT or Apache 2.0, at your choice | fetched by cargo, shares the games out over the cores |
| [cc](https://crates.io/crates/cc) | MIT or Apache 2.0, at your choice | fetched by cargo, compiles Box2D |

All crates that cargo fetches, also those further down, can be used under the MIT licence, but for two: `zlib-rs` (Zlib licence) and `unicode-ident` (MIT and Unicode 3.0, only used while building). `cargo metadata` lists them all with their licences.

The sounds are tones made by `docs/page/sound.js`. There are no fonts.
