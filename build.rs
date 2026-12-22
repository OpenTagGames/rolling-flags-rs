//! Compiles Box2D and the bridge to it (native/flag.c) for this computer. For WebAssembly, native/build.sh does it.
fn main() {
    println!("cargo:rerun-if-changed=native/flag.c");
    println!("cargo:rerun-if-changed=native/box2d");
    if std::env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "wasm32" {
        return;
    }
    let sources = std::fs::read_dir("native/box2d/src").unwrap().map(|entry| entry.unwrap().path());
    cc::Build::new()
        .files(sources.filter(|path| path.extension().is_some_and(|end| end == "c")))
        .file("native/flag.c")
        .include("native/box2d/include")
        .include("native/box2d/src")
        .define("NDEBUG", None)
        .define("B2_MAX_WORLDS", "8192")
        .std("gnu17")
        .flag_if_supported("-ffp-contract=off") // the same results on every machine
        .opt_level(2)
        .warnings(false)
        .compile("flag");
}
