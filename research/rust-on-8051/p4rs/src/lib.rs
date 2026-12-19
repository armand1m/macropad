//! Two engine.c functions in Rust, for the Rust -> LLVM IR -> llvm-cbe -> SDCC experiment.
#![no_std]

/// engine.c scale8: c * s / 256.
#[no_mangle]
pub extern "C" fn p4_scale8(c: u8, s: u8) -> u8 {
    ((c as u16 * s as u16) >> 8) as u8
}

/// engine.c hue_rgb: colour wheel in thirds, scaled by v.
#[no_mangle]
pub extern "C" fn p4_hue_rgb(hue: u8, v: u8, out: &mut [u8; 3]) {
    let (r, g, b) = if hue < 85 {
        let x = hue * 3;
        (255 - x, x, 0)
    } else if hue < 170 {
        let x = (hue - 85) * 3;
        (0, 255 - x, x)
    } else {
        let x = (hue - 170) * 3;
        (x, 0, 255 - x)
    };
    *out = [p4_scale8(r, v), p4_scale8(g, v), p4_scale8(b, v)];
}

/// engine.c crc16: CRC-16/CCITT-FALSE over len bytes.
#[no_mangle]
pub extern "C" fn p4_crc16(p: *const u8, len: u16) -> u16 {
    // SAFETY: the caller passes a valid buffer of `len` bytes.
    let data = unsafe { core::slice::from_raw_parts(p, len as usize) };
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8u8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
