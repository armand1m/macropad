// Host test: runs the real engine.c against the built-in default blob.
//   make -C firmware test
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include "engine.h"
#include "hal.h"

extern const uint8_t default_blob[];
extern const uint16_t default_blob_len;

static char log_buf[8192];
static int booted, fails;
static uint8_t last_rgb[12];

void hal_send_keyboard(uint8_t mods, uint8_t *k) {
  char s[64];
  snprintf(s, sizeof s, "KB m=%02x k=%02x%02x ", mods, k[0], k[1]);
  strcat(log_buf, s);
}
void hal_send_consumer(uint16_t u) { char s[32]; snprintf(s, sizeof s, "CC %04x ", u); strcat(log_buf, s); }
void hal_send_mouse(uint8_t b, int8_t x, int8_t y, int8_t w) {
  char s[48]; snprintf(s, sizeof s, "MS %d %d %d %d ", b, x, y, w); strcat(log_buf, s);
}
void hal_leds(uint8_t *rgb) { memcpy(last_rgb, rgb, 12); }
void hal_bootloader(void) { booted = 1; strcat(log_buf, "BOOT "); }

static void run(uint8_t keys, int ticks) { while(ticks--) engine_tick(keys); }
static void clear(void) { log_buf[0] = 0; }

static void expect(const char *name, int cond) {
  printf("%s %s\n", cond ? "ok  " : "FAIL", name);
  if(!cond) { fails++; printf("     log: %s\n", log_buf); }
}

int main(void) {
  memcpy(cfg, default_blob, default_blob_len);
  expect("default blob verifies", engine_verify());
  engine_start();
  run(0, 5);
  expect("layer 0 at start", engine_layer() == 0);
  expect("LEDs lit (dim blue)", last_rgb[2] > 0 && last_rgb[0] == 0);

  clear(); run(2, 4); run(0, 4);              // key 2 = play/pause
  expect("key 2 sends play/pause then release", strstr(log_buf, "CC 00cd") && strstr(log_buf, "CC 0000"));

  clear(); run(8, 4); run(0, 4);              // tap key 4
  expect("tap key 4 -> layer 1", engine_layer() == 1 && !booted);
  run(8, 4); run(0, 4); run(8, 4); run(0, 4); // -> layer 3
  expect("two more taps -> layer 3", engine_layer() == 3);
  run(8, 4); run(0, 4);
  expect("wraps to layer 0", engine_layer() == 0);
  run(8, 4); run(0, 4); run(8, 4); run(0, 4); // -> layer 2 (edit)

  clear(); run(1, 4); run(0, 4);              // cmd+c
  expect("layer 2 key 1 sends cmd+c", strstr(log_buf, "KB m=08 k=0600") && strstr(log_buf, "KB m=00 k=0000"));

  clear(); run(8, 100); run(0, 4);            // hold 0.5 s: hold starts, released -> cancelled
  expect("short hold of key 4 doesn't boot or switch", !booted && engine_layer() == 2);

  clear(); run(8, 700);                       // hold > 3 s
  expect("holding key 4 for 3 s enters the bootloader", booted);

  // corrupted blob must be rejected
  cfg[default_blob_len - 1] ^= 0xFF;
  expect("corrupted blob rejected", !engine_verify());

  printf("%s\n", fails ? "FAILED" : "all passed");
  return fails ? 1 : 0;
}
