//! Regenerate the C files the firmware engine includes:
//!   cargo run -p p4-blob --bin gen-header
use std::{fs, path::Path};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/src");
    fs::write(dir.join("blob_format.h"), p4_blob::c_header()).expect("write blob_format.h");
    let blob = p4_blob::c_default_blob(&p4_blob::builtin_default()).expect("encode default config");
    fs::write(dir.join("default_blob.c"), blob).expect("write default_blob.c");
    println!("wrote firmware/src/blob_format.h and firmware/src/default_blob.c");
}
