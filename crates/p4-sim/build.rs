//! Compile the firmware's engine.c for the host: the same file SDCC builds for the chip.
use std::path::Path;

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/src");
    cc::Build::new()
        .file(src.join("engine.c"))
        .include(&src)
        .std("c99")
        .warnings(true)
        .flag("-Wpedantic")
        .flag("-Wshadow")
        .warnings_into_errors(true)
        .compile("p4engine");
    for f in ["engine.c", "engine.h", "hal.h", "port.h", "blob_format.h"] {
        println!("cargo:rerun-if-changed={}", src.join(f).display());
    }
}
