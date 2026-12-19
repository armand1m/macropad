// ===================================================================================
// Config storage: a ring of STORE_SLOT_COUNT slots in code flash at STORE_FLASH_BASE.
//
// CH552 code flash is only good for ~200 program cycles (datasheet 6.2) and has no erase
// command: 16-bit words are written directly (5 V only). So saves only happen on
// request, rotate through the slots, and are skipped when nothing changed.
//
// Slot: [seq u16][~seq u16][blob...]. The newest slot whose header and blob CRC check
// out wins. A torn write fails the CRC, so the previous slot stays in use.
// ===================================================================================

#include "ch554.h"
#include "engine.h"
#include "store.h"

// What the last save did, for `push4 save` to explain a failure:
// [stage, ROM_STATUS of the last write, address lo, address hi, expected, actual]
__xdata uint8_t store_diag[6];

static __xdata uint16_t cur_seq;
static __xdata uint8_t cur_slot = 0xFF;  // 0xFF = nothing saved

static __code const uint8_t *slot_ptr(uint8_t slot) {
  return (__code const uint8_t *)(STORE_FLASH_BASE + (uint16_t)slot * STORE_SLOT_SIZE);
}

static uint16_t rd16c(__code const uint8_t *p) {
  return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

static uint8_t slot_header_ok(uint8_t slot) {
  __code const uint8_t *p = slot_ptr(slot);
  return (rd16c(p) ^ rd16c(p + 2)) == 0xFFFF;
}

static uint8_t slot_to_cfg(uint8_t slot) {
  __code const uint8_t *p = slot_ptr(slot) + STORE_SLOT_HEADER;
  uint16_t i;
  for(i = 0; i < BLOB_MAX; i++) cfg[i] = p[i];
  return engine_verify();
}

uint8_t store_load(void) {
  uint8_t s, best, tried = 0;
  uint16_t seq, best_seq, limit = 0xFFFF;
  // try slots newest-first until one verifies
  while(tried++ < STORE_SLOT_COUNT) {
    best = 0xFF;
    best_seq = 0;
    for(s = 0; s < STORE_SLOT_COUNT; s++) {
      if(!slot_header_ok(s)) continue;
      seq = rd16c(slot_ptr(s));
      if(seq < limit && (best == 0xFF || seq > best_seq)) {
        best = s;
        best_seq = seq;
      }
    }
    if(best == 0xFF) break;
    if(slot_to_cfg(best)) {
      cur_slot = best;
      cur_seq = best_seq;
      return 1;
    }
    limit = best_seq;
  }
  return 0;
}

uint16_t store_seq(void) {
  return cur_slot == 0xFF ? 0 : cur_seq;
}

// ---- flash programming --------------------------------------------------------------

static void flash_unlock(uint8_t on) {
  SAFE_MOD = 0x55;
  SAFE_MOD = 0xAA;
  if(on)
    GLOBAL_CFG |= bCODE_WE;
  else
    GLOBAL_CFG &= ~(bCODE_WE | bDATA_WE);
  SAFE_MOD = 0x00;
}

// Write bytes a (at even addr) and b (at addr+1). ROM_DATA_L lands at the even address:
// the chip stores the word little-endian. (WCH's Keil examples suggest the opposite;
// following them left every byte pair swapped on a real CH552.)
static void diag_mismatch(uint16_t addr, uint8_t expected, uint8_t actual) {
  store_diag[0] = SAVE_MISMATCH;
  store_diag[2] = (uint8_t)addr;
  store_diag[3] = (uint8_t)(addr >> 8);
  store_diag[4] = expected;
  store_diag[5] = actual;
}

static uint8_t flash_word(uint16_t addr, uint8_t a, uint8_t b) {
  ROM_ADDR_L = (uint8_t)addr;
  ROM_ADDR_H = (uint8_t)(addr >> 8);
  ROM_DATA_L = a;
  ROM_DATA_H = b;
  ROM_CTRL = ROM_CMD_WRITE;                       // CPU stalls until done
  store_diag[1] = ROM_STATUS;
  if((ROM_STATUS ^ bROM_ADDR_OK) == 0) return 1;  // address valid, no command error
  store_diag[0] = SAVE_REFUSED;
  store_diag[2] = (uint8_t)addr;
  store_diag[3] = (uint8_t)(addr >> 8);
  store_diag[4] = a;
  store_diag[5] = b;
  return 0;
}

// How many leading bytes of the slot body at p match cfg (len when all do).
static uint16_t matching(__code const uint8_t *p, uint16_t len) {
  uint16_t i;
  for(i = 0; i < len && p[i] == cfg[i]; i++);
  return i;
}

uint8_t store_save(void) {
  uint16_t len = engine_blob_len(), i, base, seq = store_seq() + 1;
  uint8_t slot = (uint8_t)(cur_slot + 1) & (STORE_SLOT_COUNT - 1), ok = 1;  // 0xFF + 1 = slot 0
  __code const uint8_t *p;

  // unchanged since the last save? don't spend a flash cycle
  store_diag[0] = SAVE_OK;
  if(cur_slot != 0xFF && matching(slot_ptr(cur_slot) + STORE_SLOT_HEADER, len) == len) return ST_OK;

  base = STORE_FLASH_BASE + (uint16_t)slot * STORE_SLOT_SIZE;
  flash_unlock(1);
  // blob first, header last: a torn write leaves a slot that fails its CRC. An odd
  // length writes one byte past the blob, which the CRC doesn't cover.
  for(i = 0; ok && i < len; i += 2)
    ok = flash_word(base + STORE_SLOT_HEADER + i, cfg[i], cfg[i + 1]);
  if(ok) ok = flash_word(base, (uint8_t)seq, (uint8_t)(seq >> 8));
  if(ok) ok = flash_word(base + 2, (uint8_t)~seq, (uint8_t)(~seq >> 8));
  flash_unlock(0);

  // verify by reading back through the code address space
  p = slot_ptr(slot);
  if(ok && (rd16c(p) != seq || !slot_header_ok(slot))) {
    diag_mismatch(base, (uint8_t)seq, p[0]);
    ok = 0;
  }
  if(ok && (i = matching(p + STORE_SLOT_HEADER, len)) != len) {
    diag_mismatch(base + STORE_SLOT_HEADER + i, cfg[i], p[STORE_SLOT_HEADER + i]);
    ok = 0;
  }
  if(!ok) return ST_FLASH;

  cur_slot = slot;
  cur_seq = seq;
  return ST_OK;
}
