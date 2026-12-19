//! Regenerate the C files the firmware and its tests include, from the format
//! definition and the example configs:
//!   cargo run -p p4-lang --bin gen-header
use std::fs;

fn main() {
    for (path, text) in p4_lang::generated_c_files() {
        fs::write(p4_lang::firmware_dir().join(path), text).unwrap_or_else(|e| panic!("write {path}: {e}"));
        println!("wrote firmware/{path}");
    }
}
