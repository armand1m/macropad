// ===================================================================================
// Push-4 Layers: 4-key layered HID macropad firmware for the Concept & Code Push-4
// (CH552G). Keys 1-3 send the current layer's actions, key 4 switches layers and all
// LEDs show the current layer's color. See keymap.h to change the layout.
//
// USB/HID/NeoPixel framework by Stefan Wagner (github.com/wagiminator), as shipped in
// concept-code-design/push-n-turn legacy-arduino/macropad-hid-src.
// ===================================================================================

#include "config.h"
#include "system.h"
#include "gpio.h"
#include "delay.h"
#include "neo.h"
#include "usb_hid.h"
#include "usb_handler.h"
#include "keymap.h"

#define NUM_KEYS        4
#define LAYER_KEY       3         // index of the layer key (key 4)
#define TICK_MS         5         // main loop period
#define DEBOUNCE_TICKS  2         // state must be stable this many ticks (10 ms)
#define BOOT_HOLD_TICKS (3000 / TICK_MS)
#define WARN_HOLD_TICKS (1000 / TICK_MS)

#define DIM_SHIFT       3         // idle brightness = color / 8
#define PRESS_SHIFT     0         // pressed key brightness = full color

// ===================================================================================
// USB interrupt
// ===================================================================================
void USB_interrupt(void);
void USB_ISR(void) __interrupt(INT_NO_USB) {
  USB_interrupt();
}

// ===================================================================================
// Keymap and layer state
// ===================================================================================
__code action_t keymap[NUM_LAYERS][NUM_KEYS] = KEYMAP;
__code uint8_t layerColor[NUM_LAYERS][3] = LAYER_COLORS;

__data uint8_t layer = 0;

// ===================================================================================
// HID reports (report IDs match usb_descr.c: 1 = keyboard, 2 = consumer)
// ===================================================================================
__xdata uint8_t kbdReport[8] = {1, 0, 0, 0, 0, 0, 0, 0};  // id, mods, reserved, 5 keys
__xdata uint8_t conReport[3] = {2, 0, 0};                 // id, usage LSB, usage MSB

// The action a physical key started on press, so release undoes the same action even
// if the layer changed in between.
__xdata action_t active[NUM_KEYS];

static void kbdUpdateMods(void) {
  uint8_t i, m = 0;
  for(i = 0; i < NUM_KEYS; i++)
    if(active[i].type == ACT_KEY) m |= active[i].mods;
  kbdReport[1] = m;
}

static void actionPress(uint8_t k) {
  __xdata action_t *a = &active[k];
  uint8_t i;
  switch(a->type) {
    case ACT_KEY:
      for(i = 3; i < 8; i++) {
        if(kbdReport[i] == 0) { kbdReport[i] = a->code; break; }
      }
      kbdUpdateMods();
      HID_sendReport(kbdReport, sizeof(kbdReport));
      break;
    case ACT_MEDIA:
      conReport[1] = a->code;
      HID_sendReport(conReport, sizeof(conReport));
      break;
  }
}

static void actionRelease(uint8_t k) {
  __xdata action_t *a = &active[k];
  uint8_t i, type = a->type;
  a->type = ACT_NONE;                       // remove before recomputing modifiers
  switch(type) {
    case ACT_KEY:
      for(i = 3; i < 8; i++) {
        if(kbdReport[i] == a->code) { kbdReport[i] = 0; break; }
      }
      kbdUpdateMods();
      HID_sendReport(kbdReport, sizeof(kbdReport));
      break;
    case ACT_MEDIA:
      conReport[1] = 0;
      HID_sendReport(conReport, sizeof(conReport));
      break;
  }
}

// ===================================================================================
// LEDs
// ===================================================================================
static void ledsShowLayer(uint8_t pressedMask) {
  uint8_t i, s;
  for(i = 0; i < NUM_KEYS; i++) {
    s = (pressedMask & (1 << i)) ? PRESS_SHIFT : DIM_SHIFT;
    NEO_writeColor(i, layerColor[layer][0] >> s,
                      layerColor[layer][1] >> s,
                      layerColor[layer][2] >> s);
  }
  NEO_update();
}

static void ledsFill(uint8_t r, uint8_t g, uint8_t b) {
  uint8_t i;
  for(i = 0; i < NUM_KEYS; i++) NEO_writeColor(i, r, g, b);
  NEO_update();
}

static void enterBootloader(void) {
  ledsFill(60, 15, 0);                      // orange: bootloader
  DLY_ms(10);
  BOOT_now();
}

// ===================================================================================
// Keys
// ===================================================================================
static uint8_t readKeysRaw(void) {
  uint8_t m = 0;
  if(!PIN_read(PIN_KEY1)) m |= 1;
  if(!PIN_read(PIN_KEY2)) m |= 2;
  if(!PIN_read(PIN_KEY3)) m |= 4;
  if(!PIN_read(PIN_KEY4)) m |= 8;
  return m;
}

// ===================================================================================
// Main
// ===================================================================================
void main(void) {
  uint8_t raw, last = 0, stable = 0, prev = 0, changed, i, cnt = 0;
  uint16_t layerHold = 0;
  __bit warned = 0;

  CLK_config();
  DLY_ms(5);

  PIN_input_PU(PIN_KEY1);
  PIN_input_PU(PIN_KEY2);
  PIN_input_PU(PIN_KEY3);
  PIN_input_PU(PIN_KEY4);
  NEO_init();
  DLY_ms(2);

  // Key 1 held while plugging in -> bootloader (same boot key as the stock firmware)
  if(!PIN_read(PIN_KEY1)) enterBootloader();

  for(i = 0; i < NUM_KEYS; i++) active[i].type = ACT_NONE;

  HID_init();
  DLY_ms(5);
  ledsShowLayer(0);

  while(1) {
    DLY_ms(TICK_MS);

    // ---- debounce ----
    raw = readKeysRaw();
    if(raw != last) { last = raw; cnt = 0; }
    else if(cnt < DEBOUNCE_TICKS) {
      if(++cnt == DEBOUNCE_TICKS) stable = raw;
    }

    changed = stable ^ prev;

    // ---- keys 1..3 (and key 4 if it is not the layer key on this layer) ----
    for(i = 0; i < NUM_KEYS; i++) {
      if(!(changed & (1 << i))) continue;
      if(stable & (1 << i)) {               // pressed
        active[i] = keymap[layer][i];
        if(active[i].type == ACT_LAYER) layerHold = 1;
        else actionPress(i);
      }
      else {                                // released
        if(active[i].type == ACT_LAYER) {
          active[i].type = ACT_NONE;
          if(layerHold && layerHold < WARN_HOLD_TICKS) {   // tap -> next layer
            layer++;
            if(layer >= NUM_LAYERS) layer = 0;
          }
          layerHold = 0;
          warned = 0;
        }
        else actionRelease(i);
      }
    }

    // ---- layer key hold -> bootloader ----
    if(layerHold) {
      layerHold++;
      if(layerHold >= BOOT_HOLD_TICKS) {
        for(i = 3; i < 8; i++) kbdReport[i] = 0;
        kbdReport[1] = 0;
        HID_sendReport(kbdReport, sizeof(kbdReport));
        conReport[1] = 0;
        HID_sendReport(conReport, sizeof(conReport));
        DLY_ms(20);
        enterBootloader();
      }
      if(layerHold >= WARN_HOLD_TICKS && !warned) {
        warned = 1;
        ledsFill(40, 8, 0);                 // dim orange: keep holding to flash
      }
    }

    if(changed && !warned) ledsShowLayer(stable);
    prev = stable;
  }
}
