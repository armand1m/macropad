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
static __xdata uint8_t report[8];

void hal_send_keyboard(uint8_t mods, __xdata uint8_t *keys6) {
  uint8_t i;
  report[0] = REPORT_ID_KEYBOARD;
  report[1] = mods;
  report[2] = 0;
  for(i = 0; i < 5; i++) report[3 + i] = keys6[i];  // report has 5 key slots
  HID_sendReport(report, 8);
}

void hal_send_consumer(uint16_t usage) {
  report[0] = REPORT_ID_CONSUMER;
  report[1] = (uint8_t)usage;
  report[2] = (uint8_t)(usage >> 8);
  HID_sendReport(report, 3);
}

void hal_send_mouse(uint8_t buttons, int8_t dx, int8_t dy, int8_t wheel) {
  report[0] = REPORT_ID_MOUSE;
  report[1] = buttons;
  report[2] = (uint8_t)dx;
  report[3] = (uint8_t)dy;
  report[4] = (uint8_t)wheel;
  HID_sendReport(report, 5);
}

void hal_leds(__xdata uint8_t *rgb) {
  uint8_t i;
  for(i = 0; i < NEO_COUNT; i++) NEO_writeColor(i, rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]);
  NEO_update();
}

static void leds_fill(uint8_t r, uint8_t g, uint8_t b) {
  uint8_t i;
  for(i = 0; i < NEO_COUNT; i++) NEO_writeColor(i, r, g, b);
  NEO_update();
}

void hal_bootloader(void) {
  leds_fill(60, 15, 0);  // orange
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

    if(boot_countdown && !--boot_countdown) hal_bootloader();
  }
}
