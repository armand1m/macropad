// ===================================================================================
// Keymap: edit this file to change what the keys do, then `make flash`.
// ===================================================================================
//
// Key 4 (rightmost) is the layer key on every layer:
//   tap          -> next layer (LEDs change to the layer's color)
//   hold 3 s     -> jump to the USB bootloader for flashing (LEDs turn orange)
//
// Actions:
//   KEY(mods, usage)  keyboard key with modifiers, e.g. KEY(CMD, HID_C) = Cmd+C
//   MEDIA(usage)      consumer/media key, e.g. MEDIA(CON_PLAY_PAUSE)
//   LAYER_NEXT        go to the next layer
//   NONE              do nothing
//
// Usage IDs: USB HID Usage Tables, "Keyboard/Keypad" (0x07) and "Consumer" (0x0C) pages.

#pragma once
#include <stdint.h>

// ---- action types -----------------------------------------------------------------
#define ACT_NONE    0
#define ACT_KEY     1
#define ACT_MEDIA   2
#define ACT_LAYER   3

typedef struct {
  uint8_t type;
  uint8_t mods;
  uint8_t code;
} action_t;

#define NONE            { ACT_NONE,  0,      0      }
#define KEY(m, c)       { ACT_KEY,   (m),    (c)    }
#define MEDIA(c)        { ACT_MEDIA, 0,      (c)    }
#define LAYER_NEXT      { ACT_LAYER, 0,      0      }

// ---- modifiers (combine with |) ---------------------------------------------------
#define CTRL    0x01
#define SHIFT   0x02
#define ALT     0x04      // Option on macOS
#define CMD     0x08      // Command on macOS / Windows key

// ---- keyboard usages (subset) -----------------------------------------------------
#define HID_A 0x04
#define HID_B 0x05
#define HID_C 0x06
#define HID_D 0x07
#define HID_E 0x08
#define HID_F 0x09
#define HID_G 0x0A
#define HID_H 0x0B
#define HID_I 0x0C
#define HID_J 0x0D
#define HID_K 0x0E
#define HID_L 0x0F
#define HID_M 0x10
#define HID_N 0x11
#define HID_O 0x12
#define HID_P 0x13
#define HID_Q 0x14
#define HID_R 0x15
#define HID_S 0x16
#define HID_T 0x17
#define HID_U 0x18
#define HID_V 0x19
#define HID_W 0x1A
#define HID_X 0x1B
#define HID_Y 0x1C
#define HID_Z 0x1D
#define HID_1 0x1E
#define HID_2 0x1F
#define HID_3 0x20
#define HID_4 0x21
#define HID_5 0x22
#define HID_6 0x23
#define HID_7 0x24
#define HID_8 0x25
#define HID_9 0x26
#define HID_0 0x27
#define HID_ENTER     0x28
#define HID_ESC       0x29
#define HID_BACKSPACE 0x2A
#define HID_TAB       0x2B
#define HID_SPACE     0x2C
#define HID_MINUS     0x2D
#define HID_EQUAL     0x2E
#define HID_LBRACKET  0x2F
#define HID_RBRACKET  0x30
#define HID_GRAVE     0x35
#define HID_F1  0x3A
#define HID_F2  0x3B
#define HID_F3  0x3C
#define HID_F4  0x3D
#define HID_F5  0x3E
#define HID_F6  0x3F
#define HID_F7  0x40
#define HID_F8  0x41
#define HID_F9  0x42
#define HID_F10 0x43
#define HID_F11 0x44
#define HID_F12 0x45
#define HID_F13 0x68
#define HID_F14 0x69
#define HID_F15 0x6A
#define HID_F16 0x6B
#define HID_F17 0x6C
#define HID_F18 0x6D
#define HID_F19 0x6E
#define HID_DELETE 0x4C
#define HID_RIGHT  0x4F
#define HID_LEFT   0x50
#define HID_DOWN   0x51
#define HID_UP     0x52

// ---- consumer usages (must be <= 0xFF) --------------------------------------------
#define CON_PLAY_PAUSE  0xCD
#define CON_NEXT        0xB5
#define CON_PREV        0xB6
#define CON_MUTE        0xE2
#define CON_VOL_UP      0xE9
#define CON_VOL_DOWN    0xEA
#define CON_BRIGHT_UP   0x6F
#define CON_BRIGHT_DOWN 0x70

// ===================================================================================
// Layers
// ===================================================================================
#define NUM_LAYERS 4

// LED color per layer {R, G, B} at full brightness (dimmed at runtime)
#define LAYER_COLORS {        \
  {   0,  80, 255 },  /* 0 Media   - blue   */ \
  {   0, 255,  60 },  /* 1 Volume  - green  */ \
  { 255, 200,   0 },  /* 2 Edit    - yellow */ \
  { 180,   0, 255 },  /* 3 System  - purple */ \
}

//                  key 1                    key 2                    key 3                   key 4
#define KEYMAP {                                                                                          \
  /* 0 Media  */ { MEDIA(CON_PREV),         MEDIA(CON_PLAY_PAUSE),   MEDIA(CON_NEXT),         LAYER_NEXT }, \
  /* 1 Volume */ { MEDIA(CON_VOL_DOWN),     MEDIA(CON_MUTE),         MEDIA(CON_VOL_UP),       LAYER_NEXT }, \
  /* 2 Edit   */ { KEY(CMD, HID_C),         KEY(CMD, HID_V),         KEY(CMD, HID_Z),         LAYER_NEXT }, \
  /* 3 System */ { KEY(CMD, HID_SPACE),     KEY(CMD|SHIFT, HID_4),   KEY(CTRL|CMD, HID_Q),    LAYER_NEXT }, \
}
// Layer 3: Spotlight, screenshot (selection), lock screen.
