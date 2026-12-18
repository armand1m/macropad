//! Regenerate the C files the firmware engine and its tests include:
//!   cargo run -p p4-blob --bin gen-header
use std::{fs, path::Path};

fn main() {
    let fw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware");
    fs::write(fw.join("src/blob_format.h"), p4_blob::c_header()).expect("write blob_format.h");
    let blob = p4_blob::c_default_blob(&p4_blob::builtin_default()).expect("encode default config");
    fs::write(fw.join("src/default_blob.c"), blob).expect("write default_blob.c");
    fs::write(fw.join("test/demo_blob.c"), p4_blob::demo_c_fixture()).expect("write demo_blob.c");
    println!("wrote firmware/src/blob_format.h, firmware/src/default_blob.c, firmware/test/demo_blob.c");
}
