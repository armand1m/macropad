// ===================================================================================
// Push-4 engine: runs a config blob (format: crates/p4-blob/src/lib.rs)
//
// Portable C (SDCC on the CH552, clang on the host simulator). Called every
// BLOB_TICK_MS with the debounced key mask; talks to the hardware only via hal.h.
//
//   keys     per-key state machine: simple / tap-hold / combo, repeat while held
//   tasks    byte-code programs run cooperatively, yielding after each HID change
//   hid      keyboard (refcounted modifiers), consumer and mouse state -> reports;
//            MIDI messages go straight to the HAL
//   leds     idle effect per layer + press effect per key, global brightness cap
//
// Written for the 8051: state lives in structs reached through one pointer, the
// active layer record is cached as a pointer, and there is no 32-bit arithmetic.
// ===================================================================================

#include "engine.h"
#include "hal.h"

XDATA uint8_t cfg[BLOB_MAX];

#define NKEYS       BLOB_NUM_KEYS
#define NTASKS      6
#define MSTACK      4
#define COMBO_OWNER 0x10

// key states
#define KS_IDLE    0
#define KS_SIMPLE  1
#define KS_TH_WAIT 2  // tap-hold, not decided yet
#define KS_TH_HOLD 3
#define KS_COMBO   4  // consumed by a combo

typedef struct {
  uint8_t state, timer, task;
  uint16_t bind;  // binding offset captured at press
  uint8_t fx_level, fx_step, fx_delay, fx_pending;
} key_t;

typedef struct {
  uint16_t pc, next;             // pc 0 = free; next = program chained after END
  uint8_t wait, sub, up, owner;  // up: a KEY_TAP / TYPE char is down, release next tick
} task_t;

// ---- state --------------------------------------------------------------------------
static XDATA key_t K[NKEYS];
static XDATA task_t T[NTASKS];
// The task being run, copied out of T: the 8051 reaches directly addressed internal RAM
// with far smaller code than fields behind an xRAM pointer.
static DATA task_t cur;
static XDATA uint8_t n_layers, base_layer, toggle_prev, msp, mstack[MSTACK];
static XDATA uint16_t blob_len;
static XDATA uint8_t prev_keys, combo_keys, pend_mask, pend_timer, combo_mask, combo_task;
static XDATA uint16_t combo_bind, combo_table;

static XDATA uint8_t kb_keys[6], mod_cnt[8];
static XDATA uint16_t consumer;
static XDATA uint8_t mouse_btn;
static XDATA int8_t mouse_dx, mouse_dy, mouse_wheel;
static XDATA uint8_t dirty;  // bit0 keyboard, bit1 consumer, bit2 mouse

static XDATA uint8_t frame[NKEYS * 3], last_frame[NKEYS * 3];
static XDATA uint16_t breathe_acc, breathe_step, hue_acc;
static XDATA uint8_t paused, identify;

static XDATA uint8_t *L;  // active layer record

// ASCII -> HID usage (bit 7 = needs shift), US layout. From wagiminator's CH55x HID lib.
static CODE const uint8_t ascii_map[128] = {
  0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2a, 0x2b, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00,
  0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
  0x2c, 0x9e, 0xb4, 0xa0, 0xa1, 0xa2, 0xa4, 0x34, 0xa6, 0xa7, 0xa5, 0xae, 0x36, 0x2d, 0x37, 0x38,
  0x27, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0xb3, 0x33, 0xb6, 0x2e, 0xb7, 0xb8,
  0x9f, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f, 0x90, 0x91, 0x92,
  0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x2f, 0x31, 0x30, 0xa3, 0xad,
  0x35, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12,
  0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0xaf, 0xb1, 0xb0, 0xb5, 0x00
};

// ---- blob access ----------------------------------------------------------------------
static uint16_t rd16p(XDATA uint8_t *p) {
  return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

#define RD16(off) rd16p(&cfg[off])

uint8_t engine_layer(void) {
  return msp ? mstack[msp - 1] : base_layer;
}

uint16_t engine_blob_len(void) {
  return blob_len;
}

// layer l's record: header + l * 24 (l <= 16, so l * 3 fits a byte)
static XDATA uint8_t *layer_ptr(uint8_t l) {
  return &cfg[BLOB_HEADER_SIZE + ((uint16_t)(uint8_t)(l * 3) << 3)];
}

static void layer_changed(void) {
  uint8_t speed;
  L = layer_ptr(engine_layer());
  speed = L[LYR_IDLE + FX_SPEED];
  // breathe: one 16-bit phase wrap per period (speed x 100 ms = speed x 20 ticks)
  breathe_step = 65535u / ((uint16_t)(speed ? speed : 20) * 20);
}

// CRC-16/CCITT-FALSE, same as p4_blob::crc16
static uint16_t crc16(uint16_t len) {
  XDATA uint8_t *p = &cfg[BLOB_CRC_START];
  uint16_t crc = 0xFFFF, n = len - BLOB_CRC_START;
  uint8_t i;
  while(n--) {
    crc ^= (uint16_t)(*p++) << 8;
    for(i = 0; i < 8; i++) crc = (crc & 0x8000) ? (crc << 1) ^ 0x1021 : crc << 1;
  }
  return crc;
}

uint8_t engine_verify(void) {
  uint16_t len = RD16(HDR_LENGTH);
  if(cfg[0] != BLOB_MAGIC0 || cfg[1] != BLOB_MAGIC1 || cfg[HDR_VERSION] != BLOB_VERSION) return 0;
  if(len < BLOB_HEADER_SIZE || len > BLOB_MAX) return 0;
  if(cfg[HDR_N_LAYERS] == 0 || cfg[HDR_N_LAYERS] > BLOB_MAX_LAYERS) return 0;
  if(cfg[HDR_N_COMBOS] > BLOB_MAX_COMBOS) return 0;
  return crc16(len) == RD16(HDR_CRC);
}

// ---- HID state ------------------------------------------------------------------------
static void kbd_change(uint8_t mods, uint8_t usage, uint8_t down) {
  uint8_t i, bit = 1, free_slot = 0xFF;
  for(i = 0; i < 8; i++, bit <<= 1) {
    if(!(mods & bit)) continue;
    if(down)
      mod_cnt[i]++;
    else if(mod_cnt[i])
      mod_cnt[i]--;
  }
  if(usage) {
    for(i = 0; i < 6; i++) {
      if(kb_keys[i] == usage) {
        if(!down) kb_keys[i] = 0;
        free_slot = 0xFE;
      } else if(!kb_keys[i] && free_slot == 0xFF)
        free_slot = i;
    }
    if(down && free_slot < 6) kb_keys[free_slot] = usage;
  }
  dirty |= 1;
}

static void hid_flush(void) {
  uint8_t i, m = 0, bit = 1;
  if(dirty & 1) {
    for(i = 0; i < 8; i++, bit <<= 1)
      if(mod_cnt[i]) m |= bit;
    hal_send_keyboard(m, kb_keys);
  }
  if(dirty & 2) hal_send_consumer(consumer);
  if((dirty & 4) || mouse_dx || mouse_dy || mouse_wheel) {
    hal_send_mouse(mouse_btn, mouse_dx, mouse_dy, mouse_wheel);
    mouse_dx = mouse_dy = mouse_wheel = 0;
  }
  dirty = 0;
}

static void hid_release_all(void) {
  uint8_t i;
  for(i = 0; i < 8; i++) mod_cnt[i] = 0;
  for(i = 0; i < 6; i++) kb_keys[i] = 0;
  consumer = 0;
  mouse_btn = 0;
  mouse_dx = mouse_dy = mouse_wheel = 0;
  dirty = 7;
  hid_flush();
}

// a + b, kept within -127..127, in 8-bit arithmetic
static int8_t sat_add(int8_t a, int8_t b) {
  int8_t s = (int8_t)(uint8_t)((uint8_t)a + (uint8_t)b);
  if((a ^ s) & (b ^ s) & 0x80) return a < 0 ? -127 : 127;  // overflowed
  return s == -128 ? -127 : s;
}

// ---- layers ---------------------------------------------------------------------------
static void layer_op(uint8_t sub, uint8_t l) {
  uint8_t i, b = base_layer, n = n_layers;  // locals: far smaller than xRAM on the 8051
  if(l >= n) l = 0;
  // clang-format off
  switch(sub) {
    case LAYER_NEXT: if(++b >= n) b = 0; break;
    case LAYER_PREV: b = (b ? b : n) - 1; break;
    case LAYER_TO:   b = l; break;
    case LAYER_PUSH: if(msp < MSTACK) mstack[msp++] = l; break;
    case LAYER_POP:                                   // remove the topmost l
      for(i = msp; i; i--) {
        if(mstack[i - 1] == l) {
          for(; i < msp; i++) mstack[i - 1] = mstack[i];
          msp--;
          break;
        }
      }
      break;
    case LAYER_TOGGLE:
      if(b == l) b = toggle_prev;
      else { toggle_prev = b; b = l; }
      break;
  }
  // clang-format on
  base_layer = b;
  layer_changed();
}

// ---- tasks (byte-code programs) -------------------------------------------------------
// Start the program whose offset is at b + first, then (if `second`) the one at
// b + second. Offsets into a binding are never 0 (that's its kind byte), so 0 = none.
static uint8_t spawn(XDATA uint8_t *b, uint8_t first, uint8_t second, uint8_t owner) {
  XDATA task_t *t = T;
  uint16_t pc = rd16p(b + first), next = second ? rd16p(b + second) : 0;
  uint8_t i;
  if(!pc) {
    pc = next;
    next = 0;
  }
  if(!pc) return 0xFF;
  for(i = 0; i < NTASKS; i++, t++) {
    if(!t->pc) {
      t->pc = pc;
      t->next = next;
      t->wait = 0;
      t->sub = 0;
      t->up = 0;
      t->owner = owner;
      return i;
    }
  }
  return 0xFF;  // all busy: drop
}

// The usage/mods the KEY_TAP at p, or character `sub` of the TYPE at p, holds down.
static void task_key(XDATA uint8_t *p, uint8_t sub, uint8_t down) {
  uint8_t m;
  if(p[0] == OP_KEY_TAP) {
    kbd_change(p[1], p[2], down);
    return;
  }
  m = ascii_map[p[2 + sub] & 0x7F];
  kbd_change((m & 0x80) ? 0x02 : 0, m & 0x7F, down);
}

static void task_kill(uint8_t i, uint8_t owner) {
  XDATA task_t *t = &T[i];
  if(i >= NTASKS || !t->pc || t->owner != owner) return;
  if(t->up) task_key(&cfg[t->pc], t->sub, 0);
  t->pc = 0;
}

// Advance past the current TYPE character; past the op after the last one.
static uint16_t type_next(XDATA uint8_t *p, uint16_t pc) {
  if(++cur.sub >= p[1]) {
    cur.sub = 0;
    pc += 2 + p[1];
  }
  return pc;
}

// Copy T[i] into cur (back = 0), or cur back into T[i].
static void task_copy(uint8_t i, uint8_t back) {
  DATA uint8_t *c = (DATA uint8_t *)&cur;
  XDATA uint8_t *x = (XDATA uint8_t *)&T[i];
  uint8_t n;
  for(n = sizeof(task_t); n; n--, c++, x++)
    if(back)
      *x = *c;
    else
      *c = *x;
}

// Bytes in each opcode, to step past it once it has run. TYPE is variable (type_next).
static CODE const uint8_t op_len[] = { 1, 3, 3, 3, 3, 1, 2, 2, 3, 2, 2, 0, 3, 1, 4 };

// Run the task in `cur` until it yields: after a WAIT, after anything that changes a HID
// report (so every state reaches the host), or at END.
static void task_run(void) {
  XDATA uint8_t *p;
  uint16_t pc = cur.pc;
  uint8_t guard = 32, op;

  if(cur.wait) {
    cur.wait--;
    return;
  }

  while(pc && guard--) {
    if(pc >= blob_len) {  // corrupt program: stop
      pc = 0;
      break;
    }
    p = &cfg[pc];
    op = p[0];

    // finish a KEY_TAP or TYPE character started on the previous tick
    if(cur.up) {
      task_key(p, cur.sub, 0);
      cur.up = 0;
      pc = op == OP_KEY_TAP ? pc + 3 : type_next(p, pc);
      break;
    }

    // clang-format off
    switch(op) {
      case OP_END:        pc = cur.next; cur.next = 0; continue;  // chained program, if any
      case OP_KEY_DOWN:
      case OP_KEY_UP:     kbd_change(p[1], p[2], op == OP_KEY_DOWN); break;
      case OP_KEY_TAP:    kbd_change(p[1], p[2], 1); cur.up = 1; goto out;
      case OP_MEDIA_DOWN: consumer = rd16p(p + 1); dirty |= 2; break;
      case OP_MEDIA_UP:   consumer = 0;            dirty |= 2; break;
      case OP_MOUSE_DOWN: mouse_btn |= p[1];       dirty |= 4; break;
      case OP_MOUSE_UP:   mouse_btn &= ~p[1];      dirty |= 4; break;
      case OP_MOUSE_MOVE:
        mouse_dx = sat_add(mouse_dx, (int8_t)p[1]);
        mouse_dy = sat_add(mouse_dy, (int8_t)p[2]);
        break;
      case OP_MOUSE_WHEEL: mouse_wheel = sat_add(mouse_wheel, (int8_t)p[1]); break;
      case OP_WAIT:        cur.wait = p[1] ? p[1] - 1 : 0; break;
      case OP_TYPE:
        if(!p[1]) { pc += 2; continue; }
        if(ascii_map[p[2 + cur.sub] & 0x7F]) { task_key(p, cur.sub, 1); cur.up = 1; goto out; }
        pc = type_next(p, pc);                       // unmappable char: skip
        continue;
      case OP_LAYER:      layer_op(p[1], p[2]); pc += 3; continue;
      case OP_MIDI:        hal_midi(p[1], p[2], p[3]); break;
      case OP_BOOTLOADER:
        hid_release_all();
        hal_bootloader();
        pc = 0;
        goto out;
      default:            pc = 0; goto out;             // unknown opcode: stop
    }
    // clang-format on
    pc += op_len[op];  // the op changed a report: yield until the next tick
    break;
  }
out:
  cur.pc = pc;
}

// ---- LEDs -----------------------------------------------------------------------------
static void press_fx_start(uint8_t k) {
  XDATA key_t *key = K;
  uint8_t kind = L[LYR_PRESS + FX_KIND], speed = L[LYR_PRESS + FX_SPEED], j, d, step;
  if(kind == PRESS_NONE) return;
  // speed is 10 ms units = 2 ticks: step = 255 / (2 * speed) ~= 128 / speed
  step = speed ? 128 / speed : 255;
  if(!step) step = 1;
  for(j = 0; j < NKEYS; j++, key++) {
    if(j == k) {
      key->fx_level = 255;
      key->fx_step = step;
    } else if(kind == PRESS_RIPPLE) {
      d = j > k ? j - k : k - j;
      key->fx_delay = d * 6;  // 30 ms per hop
      key->fx_pending = 255 - d * 70;
      key->fx_step = step;
    }
  }
}

static uint8_t scale8(uint8_t c, uint8_t s) {
  return (uint8_t)(((uint16_t)c * s) >> 8);
}

// a -> b by t/256
static uint8_t blend8(uint8_t a, uint8_t b, uint8_t t) {
  return scale8(a, 255 - t) + scale8(b, t);
}

// Every idle effect is one blend per channel, c = blend8(a, b, t):
//   solid, breathe   a = 0             b = effect color     t = level (255 for solid)
//   gradient         a = layer color   b = effect color     t = k * 85 across the keys
//   rainbow          a = 0             b = hue channel      t = effect param (level)
//   off, unknown     t = 0
// The rainbow hue is 3 segments of 85; in each, one channel falls (255 - x), the next
// one round rises (x) and the third is off.
static void leds_render(uint8_t keys) {
  XDATA key_t *key = K;
  XDATA uint8_t *px = frame;
  XDATA uint8_t *idle = L + LYR_IDLE, *press = L + LYR_PRESS;
  uint8_t k, i, c, a, b, t, fx, level, seg, x, hue, kind = idle[FX_KIND], pkind = press[FX_KIND],
                                                    changed = 0, bright = cfg[HDR_BRIGHTNESS];

  breathe_acc += breathe_step;
  hue_acc += idle[FX_SPEED];
  level = (uint8_t)((breathe_acc & 0x8000 ? ~breathe_acc : breathe_acc) >> 7);  // triangle
  level = scale8(level, level) | 8;  // rough gamma, never fully dark
  if(kind != IDLE_BREATHE) level = 255;
  if(kind == IDLE_RAINBOW) level = idle[FX_PARAM];

  for(k = 0; k < NKEYS; k++, key++) {
    if(key->fx_delay && !--key->fx_delay) key->fx_level = key->fx_pending;
    fx = key->fx_level;
    t = kind == IDLE_GRADIENT ? k * 85 : (kind && kind <= IDLE_RAINBOW ? level : 0);
    hue = (uint8_t)(hue_acc >> 4) + (k << 6);
    seg = hue < 85 ? 0 : (hue < 170 ? 1 : 2);
    x = (hue - seg * 85) * 3;
    for(i = 0; i < 3; i++, px++) {
      a = kind == IDLE_GRADIENT ? L[LYR_COLOR + i] : 0;
      b = idle[FX_COLOR + i];
      if(kind == IDLE_RAINBOW) {
        c = seg + 3 - i;  // which part of the segment channel i is in
        if(c >= 3) c -= 3;
        b = c == 0 ? 255 - x : (c == 2 ? x : 0);
      }
      c = blend8(a, b, t);
      if(fx) c = pkind == PRESS_FLASH ? press[FX_COLOR + i] : blend8(c, press[FX_COLOR + i], fx);
      *px = c;
    }
    // the press effect holds full level while the key is down (ripple always decays)
    if(fx && (!(keys & 1) || pkind == PRESS_RIPPLE))
      key->fx_level = fx > key->fx_step ? fx - key->fx_step : 0;
    keys >>= 1;
  }

  px = frame;
  for(i = 0; i < NKEYS * 3; i++, px++) {
    if(paused) *px = (i % 3) ? 60 : 0;               // cyan: config upload in progress
    if(identify) *px = (identify & 0x10) ? 255 : 0;  // blink white
    *px = scale8(*px, bright);
    if(*px != last_frame[i]) {
      last_frame[i] = *px;
      changed = 1;
    }
  }
  if(identify) identify--;
  if(changed) hal_leds(frame);
}

// ---- keys -----------------------------------------------------------------------------
static void key_press(uint8_t k) {
  XDATA key_t *key = &K[k];
  uint16_t off = rd16p(L + LYR_BINDINGS + (k << 1));
  key->bind = off;
  key->timer = 0;
  key->task = 0xFF;
  key->state = KS_IDLE;
  press_fx_start(k);
  if(!off || off >= blob_len) return;
  if(cfg[off] == BIND_SIMPLE) {
    key->state = KS_SIMPLE;
    key->task = spawn(&cfg[off], 1, 0, k + 1);
  } else if(cfg[off] == BIND_TAPHOLD)
    key->state = KS_TH_WAIT;
}

// Start binding b's release program. If its press program (task) hasn't finished, as when
// a key or combo presses and releases in the same tick, run the release after it rather
// than beside it: otherwise both change the report in one tick and the host only ever
// sees the release.
static void spawn_release(uint8_t task, XDATA uint8_t *b, uint8_t owner) {
  XDATA task_t *t = &T[task];
  if(task < NTASKS && t->pc && t->owner == owner && !t->next)
    t->next = rd16p(b + 3);
  else
    spawn(b, 3, 0, owner);
}

static void key_release(uint8_t k) {
  XDATA key_t *key = &K[k];
  XDATA uint8_t *b = &cfg[key->bind];
  switch(key->state) {
    case KS_SIMPLE: spawn_release(key->task, b, k + 1); break;
    case KS_TH_WAIT: spawn(b, 1, 3, k + 1); break;  // tap
    case KS_TH_HOLD:
      task_kill(key->task, k + 1);                  // e.g. cancel "hold 3 s -> bootloader"
      spawn(b, 7, 0, k + 1);
      break;
  }
  key->state = KS_IDLE;
}

static void key_held(uint8_t k) {
  XDATA key_t *key = &K[k];
  XDATA uint8_t *b = &cfg[key->bind];
  if(key->state == KS_SIMPLE) {
    if(b[5] && ++key->timer >= b[5]) {  // repeat while held
      key->timer = 0;
      spawn(b, 1, 0, k + 1);
    }
  } else if(key->state == KS_TH_WAIT && ++key->timer >= cfg[HDR_TAPPING_TERM]) {
    key->state = KS_TH_HOLD;
    key->task = spawn(b, 5, 0, k + 1);
  }
}

static uint16_t combo_find(uint8_t mask) {
  XDATA uint8_t *c = &cfg[combo_table];
  uint8_t i;
  for(i = cfg[HDR_N_COMBOS]; i; i--, c += BLOB_COMBO_SIZE)
    if(c[0] == mask) return rd16p(c + 1);
  return 0;
}

// Fire a combo: simple bindings press now and release when the first key comes up;
// tap-hold bindings on combos behave as taps.
static void combo_fire(uint8_t mask, uint16_t off) {
  uint8_t k;
  combo_mask = mask;
  combo_bind = off;
  for(k = 0; k < NKEYS; k++)
    if(mask & (1 << k)) {
      K[k].state = KS_COMBO;
      press_fx_start(k);
    }
  combo_task = spawn(&cfg[off], 1, cfg[off] == BIND_SIMPLE ? 0 : 3, COMBO_OWNER);
}

static void keys_update(uint8_t keys) {
  uint8_t k, bit, down = keys & ~prev_keys, up = ~keys & prev_keys;
  uint16_t off;

  // ---- combo window: hold back combo keys until it's clear whether they form one ----
  if(pend_mask) {
    off = combo_find(pend_mask | (down & combo_keys));
    if(off) {
      combo_fire(pend_mask | (down & combo_keys), off);
      down &= ~combo_mask;
      pend_mask = 0;
    } else if((up & pend_mask) || (down & ~combo_keys) || !--pend_timer) {
      for(k = 0, bit = 1; k < NKEYS; k++, bit <<= 1) {  // replay them as normal keys
        if(!(pend_mask & bit)) continue;
        key_press(k);
        if(!(keys & bit)) key_release(k);
      }
      up &= ~pend_mask;
      pend_mask = 0;
    } else {
      pend_mask |= down & combo_keys;
      down &= ~combo_keys;
    }
  }

  for(k = 0, bit = 1; k < NKEYS; k++, bit <<= 1) {
    if(down & bit) {
      if((combo_keys & bit) && !combo_mask) {
        // hold it back; keys landing in the same tick join the same window
        if(!pend_mask) pend_timer = cfg[HDR_COMBO_TERM] ? cfg[HDR_COMBO_TERM] : 1;
        pend_mask |= bit;
      } else
        key_press(k);
    } else if(up & bit) {
      if(K[k].state == KS_COMBO) {
        if(combo_mask && cfg[combo_bind] == BIND_SIMPLE)
          spawn_release(combo_task, &cfg[combo_bind], COMBO_OWNER);
        combo_mask = 0;
        K[k].state = KS_IDLE;
      } else if(!(pend_mask & bit))
        key_release(k);
    } else if((keys & bit) && !(pend_mask & bit))
      key_held(k);
  }
  prev_keys = keys;
}

// ---- public -----------------------------------------------------------------------------
void engine_start(void) {
  uint8_t i;
  XDATA uint8_t *c;
  blob_len = RD16(HDR_LENGTH);
  n_layers = cfg[HDR_N_LAYERS];
  base_layer = toggle_prev = msp = 0;
  prev_keys = pend_mask = combo_mask = 0;
  for(i = 0; i < NKEYS; i++) {
    K[i].state = KS_IDLE;
    K[i].fx_level = K[i].fx_delay = 0;
  }
  for(i = 0; i < NTASKS; i++) T[i].pc = 0;
  combo_table = (uint16_t)(layer_ptr(n_layers) - cfg);
  combo_keys = 0;
  c = &cfg[combo_table];
  for(i = cfg[HDR_N_COMBOS]; i; i--, c += BLOB_COMBO_SIZE) combo_keys |= c[0];
  for(i = 0; i < NKEYS * 3; i++) last_frame[i] = 0xFF;  // force the first LED update
  layer_changed();
  hid_release_all();
}

void engine_pause(uint8_t on) {
  if(on && !paused) hid_release_all();
  paused = on;
}

void engine_identify(void) {
  identify = 200;  // 1 s
}

void engine_tick(uint8_t keys) {
  uint8_t i;
  if(!paused) {
    keys_update(keys);
    for(i = 0; i < NTASKS; i++) {
      if(!T[i].pc) continue;
      task_copy(i, 0);
      task_run();
      task_copy(i, 1);
    }
    hid_flush();
  } else
    keys = 0;
  leds_render(keys);
}
