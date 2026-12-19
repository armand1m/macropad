// Host test: runs the real engine.c against the built-in default and demo blobs.
//   make -C firmware test
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include "engine.h"
#include "hal.h"

extern const uint8_t default_blob[];
extern const uint16_t default_blob_len;
extern const uint8_t demo_blob[];
extern const uint16_t demo_blob_len;

static char log_buf[8192];
static int booted, fails;
static uint8_t last_rgb[12];

void hal_send_keyboard(uint8_t mods, uint8_t *k) {
  char s[64];
  snprintf(s, sizeof s, "KB m=%02x k=%02x%02x ", mods, k[0], k[1]);
  strcat(log_buf, s);
}
void hal_send_consumer(uint16_t u) {
  char s[32];
  snprintf(s, sizeof s, "CC %04x ", u);
  strcat(log_buf, s);
}
void hal_send_mouse(uint8_t b, int8_t x, int8_t y, int8_t w) {
  char s[48];
  snprintf(s, sizeof s, "MS %d %d %d %d ", b, x, y, w);
  strcat(log_buf, s);
}
void hal_midi(uint8_t status, uint8_t d1, uint8_t d2) {
  char s[32];
  snprintf(s, sizeof s, "MIDI %02x %02x %02x ", status, d1, d2);
  strcat(log_buf, s);
}
void hal_leds(uint8_t *rgb) {
  memcpy(last_rgb, rgb, 12);
}
void hal_bootloader(void) {
  booted = 1;
  strcat(log_buf, "BOOT ");
}

static void run(uint8_t keys, int ticks) {
  while(ticks--) engine_tick(keys);
}
static void clear(void) {
  log_buf[0] = 0;
}

static int count(const char *needle) {
  int n = 0;
  for(const char *p = log_buf; (p = strstr(p, needle)); p++) n++;
  return n;
}

// The press reached the host: `down` was reported, and a release came after it.
static int pressed_and_released(const char *down) {
  const char *p = strstr(log_buf, down);
  return p && strstr(p, "CC 0000");
}

static void load(const uint8_t *blob, uint16_t len) {
  memcpy(cfg, blob, len);
  engine_start();
  run(0, 5);
}

static void expect(const char *name, int cond) {
  printf("%s %s\n", cond ? "ok  " : "FAIL", name);
  if(!cond) {
    fails++;
    printf("     log: %s\n", log_buf);
  }
}

int main(void) {
  memcpy(cfg, default_blob, default_blob_len);
  expect("default blob verifies", engine_verify());
  load(default_blob, default_blob_len);
  expect("layer 0 at start", engine_layer() == 0);
  expect("LEDs lit (dim blue)", last_rgb[2] > 0 && last_rgb[0] == 0);

  clear();
  run(2, 4);
  run(0, 4);  // key 2 = play/pause
  expect("key 2 sends play/pause then release",
         strstr(log_buf, "CC 00cd") && strstr(log_buf, "CC 0000"));

  clear();
  run(8, 4);
  run(0, 4);  // tap key 4
  expect("tap key 4 -> layer 1", engine_layer() == 1 && !booted);
  run(8, 4);
  run(0, 4);
  run(8, 4);
  run(0, 4);  // -> layer 3
  expect("two more taps -> layer 3", engine_layer() == 3);
  run(8, 4);
  run(0, 4);
  expect("wraps to layer 0", engine_layer() == 0);
  run(8, 4);
  run(0, 4);
  run(8, 4);
  run(0, 4);  // -> layer 2 (edit)

  clear();
  run(1, 4);
  run(0, 4);  // cmd+c
  expect("layer 2 key 1 sends cmd+c",
         strstr(log_buf, "KB m=08 k=0600") && strstr(log_buf, "KB m=00 k=0000"));

  clear();
  run(8, 100);
  run(0, 4);  // hold 0.5 s: hold starts, released -> cancelled
  expect("short hold of key 4 doesn't boot or switch", !booted && engine_layer() == 2);

  clear();
  run(8, 700);  // hold > 3 s
  expect("holding key 4 for 3 s enters the bootloader", booted);

  // ---- demo config: keys 1 + 3 form a combo (mute), so they are held back for the
  // combo window before acting. Regression: a tap released inside that window replayed
  // press and release in the same tick, the host only saw the release, and the key
  // seemed to need 3-4 presses.
  booted = 0;
  load(demo_blob, demo_blob_len);
  expect("demo blob verifies", engine_verify());
  {
    static const struct {
      uint8_t bit;
      const char *usage;
    } k[] = {
      { 1, "CC 00ea" },
      { 2, "CC 00cd" },
      { 4, "CC 00e9" },  // vol-, play, vol+
    };
    char name[96];
    int i, d, all = 1;
    for(i = 0; i < 3; i++)
      for(d = 1; d <= 14; d++) {  // every press length up to 70 ms
        clear();
        run(k[i].bit, d);
        run(0, 20);
        if(!pressed_and_released(k[i].usage)) {
          all = 0;
          snprintf(name, sizeof name, "key %d tapped for %d ticks reaches the host", i + 1, d);
          expect(name, 0);
        }
      }
    expect("every tap length on combo and plain keys reaches the host", all);
  }

  clear();
  for(int i = 0; i < 10; i++) {  // 10 fast taps, 15 ms apart
    run(1, 1);
    run(0, 2);
  }
  run(0, 20);
  expect("10 fast taps on a combo key send 10 presses", count("CC 00ea") == 10);

  clear();
  run(1 | 4, 4);
  run(0, 20);  // keys 1 + 3 together
  expect("keys 1+3 together fire the combo once",
         count("CC 00e2") == 1 && !strstr(log_buf, "CC 00ea") && !strstr(log_buf, "CC 00e9"));

  clear();
  run(1, 3);
  run(1 | 4, 4);
  run(0, 20);  // key 3 joins 15 ms later
  expect("key 3 joining within the window still fires the combo",
         count("CC 00e2") == 1 && !strstr(log_buf, "CC 00ea"));

  clear();
  run(1, 20);
  run(0, 20);  // held past the window
  expect("holding key 1 past the window acts as volume down", pressed_and_released("CC 00ea"));

  run(8, 4);
  run(0, 4);
  run(8, 4);
  run(0, 4);  // -> layer 2: prev / play / next
  expect("demo key 4 taps reach layer 2", engine_layer() == 2 && !booted);
  clear();
  for(int i = 0; i < 5; i++) {
    run(4, 1);
    run(0, 3);
  }
  run(0, 20);
  expect("5 fast taps on next track send 5 presses", count("CC 00b5") == 5);

  // corrupted blob must be rejected
  load(default_blob, default_blob_len);
  cfg[default_blob_len - 1] ^= 0xFF;
  expect("corrupted blob rejected", !engine_verify());

  printf("%s\n", fails ? "FAILED" : "all passed");
  return fails ? 1 : 0;
}
