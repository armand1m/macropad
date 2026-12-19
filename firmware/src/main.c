// ===================================================================================
// Push-4 firmware: hardware glue around the portable engine (engine.c).
//
// Boot: key 1 held while plugging in -> USB bootloader. Otherwise load the newest
// saved config from flash (or the built-in default) and run the engine every 5 ms.
// The host changes the config live over the vendor HID interface (proto.c).
//
// USB/HID/NeoPixel framework by Stefan Wagner (github.com/wagiminator).
// ===================================================================================

#include "config.h"
#include "system.h"
#include "gpio.h"
#include "delay.h"
#include "neo.h"
#include "usb_hid.h"
#include "usb_handler.h"
#include "engine.h"
#include "hal.h"
#include "proto.h"

#define DEBOUNCE_TICKS 2

void proto_load_boot_config(void);

// SDCC's startup clears internal RAM but not xRAM, and after a jump from the bootloader
// xRAM holds its leftovers. Zero all 1 KB before C initialisation runs, so every
// uninitialised __xdata variable really starts at 0 (as it does in the host tests).
// SDCC inline assembly: clang-format can't parse it.
// clang-format off
unsigned char __sdcc_external_startup(void) __naked {
  __asm
    mov  dptr, #0x0000
00001$:
    clr  a
    movx @dptr, a
    inc  dptr
    mov  a, dph
    cjne a, #0x04, 00001$
    mov  dpl, #0x00          ; return 0: continue with normal C initialisation
    ret
  __endasm;
}
// clang-format on

void USB_interrupt(void);
void USB_ISR(void) __interrupt(INT_NO_USB) {
  USB_interrupt();
}

// ---- HAL for the engine ------------------------------------------------------------
// Reports are written straight into the EP1 buffer once the previous one has gone.
void hal_send_keyboard(uint8_t mods, __xdata uint8_t *keys6) {
  uint8_t i;
  if(!HID_ready()) return;
  EP1_buffer[0] = REPORT_ID_KEYBOARD;
  EP1_buffer[1] = mods;
  EP1_buffer[2] = 0;
  for(i = 0; i < 5; i++) EP1_buffer[3 + i] = keys6[i];  // report has 5 key slots
  HID_send(8);
}

void hal_send_consumer(uint16_t usage) {
  if(!HID_ready()) return;
  EP1_buffer[0] = REPORT_ID_CONSUMER;
  EP1_buffer[1] = (uint8_t)usage;
  EP1_buffer[2] = (uint8_t)(usage >> 8);
  HID_send(3);
}

void hal_send_mouse(uint8_t buttons, int8_t dx, int8_t dy, int8_t wheel) {
  if(!HID_ready()) return;
  EP1_buffer[0] = REPORT_ID_MOUSE;
  EP1_buffer[1] = buttons;
  EP1_buffer[2] = (uint8_t)dx;
  EP1_buffer[3] = (uint8_t)dy;
  EP1_buffer[4] = (uint8_t)wheel;
  HID_send(5);
}

// MIDI: the messages of one tick are queued as USB-MIDI event packets straight into EP2's
// buffer, and midi_flush() sends them as one packet after the tick. While the host hasn't
// read the last packet, new messages are dropped; a packet nobody reads in 100 ms (no
// MIDI app open) is discarded rather than arriving late as a stuck note.
static __xdata uint8_t midi_len, midi_stale;

void hal_midi(uint8_t status, uint8_t data1, uint8_t data2) {
  __xdata uint8_t *e = &EP2_buffer[midi_len];
  if(MIDI_busy || midi_len >= EP2_SIZE) return;
  e[0] = status >> 4;  // cable 0, code index = the channel message kind
  e[1] = status;
  e[2] = data1;
  e[3] = data2;
  midi_len += 4;
}

static void midi_flush(void) {
  if(MIDI_busy) {
    if(++midi_stale < 20) return;
    UEP2_CTRL = UEP2_CTRL & ~MASK_UEP_T_RES | UEP_T_RES_NAK;  // nobody's reading: discard
    MIDI_busy = 0;
  }
  midi_stale = 0;
  if(!midi_len) return;
  UEP2_T_LEN = midi_len;
  midi_len = 0;
  MIDI_busy = 1;
  UEP2_CTRL = UEP2_CTRL & ~MASK_UEP_T_RES | UEP_T_RES_ACK;
}

void hal_leds(__xdata uint8_t *rgb) {
  NEO_show(rgb);
}

void hal_bootloader(void) {
  NEO_fill(60, 15, 0);  // orange
  // Detach from the bus long enough for the host to see an unplug; otherwise the
  // bootloader re-attaches within a millisecond and macOS never re-enumerates.
  USB_CTRL = 0;
  UDEV_CTRL = 0;
  DLY_ms(100);
  BOOT_now();
}

// The config protocol asks for the bootloader; wait a few ticks so the host can read
// the response first.
static __xdata uint8_t boot_countdown;
void main_request_bootloader(void) {
  boot_countdown = 20;  // 100 ms
}

// ---- keys ----------------------------------------------------------------------------
static uint8_t read_keys(void) {
  uint8_t m = 0;
  if(!PIN_read(PIN_KEY1)) m |= 1;
  if(!PIN_read(PIN_KEY2)) m |= 2;
  if(!PIN_read(PIN_KEY3)) m |= 4;
  if(!PIN_read(PIN_KEY4)) m |= 8;
  return m;
}

// ---- main --------------------------------------------------------------------------------
void main(void) {
  uint8_t raw, last = 0, stable = 0, cnt = 0;

  CLK_config();
  DLY_ms(5);

  PIN_input_PU(PIN_KEY1);
  PIN_input_PU(PIN_KEY2);
  PIN_input_PU(PIN_KEY3);
  PIN_input_PU(PIN_KEY4);
  NEO_init();
  DLY_ms(2);

  if(!PIN_read(PIN_KEY1)) hal_bootloader();  // same boot key as the stock firmware

  proto_load_boot_config();
  HID_init();
  DLY_ms(5);
  engine_start();

  while(1) {
    DLY_ms(BLOB_TICK_MS);

    raw = read_keys();
    if(raw != last) {
      last = raw;
      cnt = 0;
    } else if(cnt < DEBOUNCE_TICKS && ++cnt == DEBOUNCE_TICKS)
      stable = raw;

    proto_poll();
    engine_tick(stable);
    midi_flush();

    if(boot_countdown && !--boot_countdown) hal_bootloader();
  }
}
