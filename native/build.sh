#!/bin/sh
# Makes docs/game.wasm from the Rust code, Box2D and flag.c. The page needs it, the server does not.
# Needs Rust with its WebAssembly target (rustup target add wasm32-unknown-unknown) and Zig 0.13 (ziglang.org), which
# brings a C compiler for WebAssembly. Set ZIG when it is not on your path, and WASM_OPT to make the file smaller.
set -eu
cd "$(dirname "$0")/.."
RUSTFLAGS="--remap-path-prefix=$PWD=. --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo" \
  cargo build --release --lib --target wasm32-unknown-unknown
exports=$(sed -n 's/^pub extern "C" fn \([a-z_]*\).*/-Wl,--export=\1/p' src/page.rs)
# shellcheck disable=SC2086
"${ZIG:-zig}" cc -target wasm32-wasi -mexec-model=reactor -O2 -DNDEBUG -DBOX2D_DISABLE_SIMD -DB2_MAX_WORLDS=1024 -ffp-contract=off -std=gnu17 -w -g0 \
  -I native/box2d/include -I native/box2d/src native/box2d/src/*.c native/flag.c "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/librolling_flags.a" \
  $exports -Wl,--strip-all -o docs/game.wasm
# only what every browser has had for years: wasm-opt must not write anything newer
old="--mvp-features --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals --enable-multivalue --enable-reference-types"
# shellcheck disable=SC2086
[ -z "${WASM_OPT:-}" ] || "$WASM_OPT" -O3 $old --strip-debug --strip-producers docs/game.wasm -o docs/game.wasm
ls -l docs/game.wasm
