use super::*;

/// A small config exercising both binding kinds, shared programs and a combo.
fn sample() -> Config {
    let media =
        |u| Some(Binding::Simple { press: vec![Op::MediaDown(u)], release: vec![Op::MediaUp], repeat_ticks: 0 });
    let layer = |color| Layer {
        color,
        idle: Effect { kind: idle::SOLID, speed: 0, color, param: 0 },
        press: Effect { kind: press::FADE, speed: 30, color, param: 0 },
        flags: 0,
        keys: [
            media(0xB6),
            media(0xCD),
            Some(Binding::Simple {
                press: vec![Op::KeyDown { mods: mods::GUI, usage: 0x06 }],
                release: vec![Op::KeyUp { mods: mods::GUI, usage: 0x06 }],
                repeat_ticks: 0,
            }),
            Some(Binding::TapHold {
                tap_press: vec![Op::Layer { op: layer_op::NEXT, layer: 0 }],
                tap_release: vec![],
                hold_press: vec![Op::Wait(250), Op::Bootloader],
                hold_release: vec![],
            }),
        ],
    };
    Config {
        tapping_term_ticks: 40,
        combo_term_ticks: 10,
        brightness: 160,
        layers: vec![layer(Rgb(0, 80, 255)), layer(Rgb(255, 200, 0))],
        combos: vec![Combo {
            mask: 0b0101,
            binding: Binding::Simple { press: vec![Op::MediaDown(0xE2)], release: vec![Op::MediaUp], repeat_ticks: 0 },
        }],
    }
}

#[test]
fn crc_matches_reference_check_value() {
    // CRC-16/CCITT-FALSE check value for "123456789"
    assert_eq!(crc16(b"123456789"), 0x29B1);
}

#[test]
fn sample_config_encodes_and_verifies() {
    let blob = sample().encode().unwrap();
    assert!(blob.len() <= MAX_BLOB, "default blob is {} bytes", blob.len());
    assert_eq!(&blob[..2], b"P4");
    assert_eq!(blob[hdr::N_LAYERS], 2);
    assert_eq!(u16::from_le_bytes([blob[4], blob[5]]) as usize, blob.len());
    verify(&blob).unwrap();
}

#[test]
fn corruption_is_detected() {
    let mut blob = sample().encode().unwrap();
    let last = blob.len() - 1;
    blob[last] ^= 0xFF;
    assert!(matches!(verify(&blob), Err(BlobError::Crc { .. })));
}

#[test]
fn binding_offsets_point_at_binding_records() {
    let blob = sample().encode().unwrap();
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
    let mut cfg = sample();
    cfg.layers[0].keys[0] = Some(Binding::Simple {
        press: vec![Op::Type(vec![b'x'; 255]), Op::Type(vec![b'y'; 255])],
        release: vec![],
        repeat_ticks: 0,
    });
    assert!(matches!(cfg.encode(), Err(BlobError::TooLarge { .. })));
}

#[test]
fn midi_ops_encode_as_four_bytes() {
    let mut out = Vec::new();
    encode_op(&Op::Midi { status: midi::NOTE_ON | 2, data1: 60, data2: 100 }, &mut out).unwrap();
    assert_eq!(out, [op::MIDI, 0x92, 60, 100]);
}

#[test]
fn opcodes_lists_what_the_programs_use() {
    let blob = sample().encode().unwrap();
    let used = opcodes(&blob).unwrap();
    let expect = [op::KEY_DOWN, op::KEY_UP, op::MEDIA_DOWN, op::MEDIA_UP, op::WAIT, op::LAYER, op::BOOTLOADER];
    assert_eq!(used, expect.into_iter().collect());

    let mut c = sample();
    c.combos[0].binding = Binding::Simple {
        press: vec![Op::Type(b"hi".to_vec()), Op::Midi { status: midi::NOTE_ON, data1: 60, data2: 100 }],
        release: vec![Op::Midi { status: midi::NOTE_OFF, data1: 60, data2: 0 }],
        repeat_ticks: 0,
    };
    let used = opcodes(&c.encode().unwrap()).unwrap();
    assert!(used.contains(&op::MIDI) && used.contains(&op::TYPE), "{used:?}");
}
