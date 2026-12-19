//! Compile the firmware's engine.c for the host: the same file SDCC builds for the chip.
use std::path::Path;

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/src");
    let mut build = cc::Build::new();
    build.file(src.join("engine.c")).include(&src).std("c99");
    // GCC and Clang get the strict host build. MSVC's `cl` rejects the GCC-only
    // spelling of these flags, so Windows builds the engine with its defaults.
    if !build.get_compiler().is_like_msvc() {
        build.warnings(true).warnings_into_errors(true).flag("-Wpedantic").flag("-Wshadow");
    }
    build.compile("p4engine");
    for f in ["engine.c", "engine.h", "hal.h", "port.h", "blob_format.h"] {
        println!("cargo:rerun-if-changed={}", src.join(f).display());
    }
}
