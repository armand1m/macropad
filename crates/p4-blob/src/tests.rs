use super::*;
use std::path::Path;

#[test]
fn crc_matches_reference_check_value() {
    // CRC-16/CCITT-FALSE check value for "123456789"
    assert_eq!(crc16(b"123456789"), 0x29B1);
}

#[test]
fn default_config_encodes_and_verifies() {
    let blob = builtin_default().encode().unwrap();
    assert!(blob.len() <= MAX_BLOB, "default blob is {} bytes", blob.len());
    assert_eq!(&blob[..2], b"P4");
    assert_eq!(blob[hdr::N_LAYERS], 4);
    assert_eq!(u16::from_le_bytes([blob[4], blob[5]]) as usize, blob.len());
    verify(&blob).unwrap();
}

#[test]
fn corruption_is_detected() {
    let mut blob = builtin_default().encode().unwrap();
    let last = blob.len() - 1;
    blob[last] ^= 0xFF;
    assert!(matches!(verify(&blob), Err(BlobError::Crc { .. })));
}

#[test]
fn binding_offsets_point_at_binding_records() {
    let blob = builtin_default().encode().unwrap();
    let n = blob[hdr::N_LAYERS] as usize;
    for l in 0..n {
        let rec = HEADER_SIZE + l * LAYER_SIZE + lyr::BINDINGS;
        for k in 0..NUM_KEYS {
            let off = u16::from_le_bytes([blob[rec + 2 * k], blob[rec + 2 * k + 1]]) as usize;
            assert!(off >= HEADER_SIZE + n * LAYER_SIZE && off < blob.len());
            assert!(matches!(blob[off], bind::SIMPLE | bind::TAPHOLD));
        }
    }
}

#[test]
fn too_large_config_is_rejected() {
    let mut cfg = builtin_default();
    cfg.layers[0].keys[0] = Some(Binding::Simple {
        press: vec![Op::Type(vec![b'x'; 255]), Op::Type(vec![b'y'; 255])],
        release: vec![],
        repeat_ticks: 0,
    });
    assert!(matches!(cfg.encode(), Err(BlobError::TooLarge { .. })));
}

#[test]
fn checked_in_c_files_are_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/src");
    let header = std::fs::read_to_string(dir.join("blob_format.h")).unwrap_or_default();
    let blob = std::fs::read_to_string(dir.join("default_blob.c")).unwrap_or_default();
    assert!(
        header == c_header() && blob == c_default_blob(&builtin_default()).unwrap(),
        "firmware C files are stale: run `cargo run -p p4-blob --bin gen-header`"
    );
}
