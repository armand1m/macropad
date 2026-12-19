// ===================================================================================
// Config protocol: commands from the host arrive as 64-byte feature reports.
//   command  [cmd, seq, args..., data...]
//   response [status, cmd, seq, data...]
// The ISR copies a command into the mailbox; proto_poll() runs it and writes the
// response in place. Until then GET_REPORT answers ST_BUSY.
// ===================================================================================

#include "ch554.h"
#include "engine.h"
#include "store.h"
#include "proto.h"

#define MB_IDLE    0  // response (or nothing) ready
#define MB_PENDING 1  // command waiting for proto_poll()

#define FW_VERSION_MAJOR 0
#define FW_VERSION_MINOR 2

extern __code const uint8_t default_blob[];
extern __code const uint16_t default_blob_len;
void main_request_bootloader(void);

static __xdata uint8_t mbox[PROTO_REPORT_SIZE];
static volatile uint8_t mb_state = MB_IDLE;
static __xdata uint8_t source = SRC_BUILTIN;
static __xdata uint16_t upload_len;
static __xdata uint8_t uploading;

// ---- ISR side ----------------------------------------------------------------------
// Reached from the USB interrupt: their locals must not share the overlay segment with
// the main loop (see firmware/Makefile ISR_OBJS). proto_poll and the rest may.
#pragma save
#pragma nooverlay
void proto_set_report(__xdata uint8_t *buf, uint8_t len) {
  uint8_t i;
  if(mb_state != MB_IDLE) return;  // busy: drop, host will retry
  for(i = 0; i < PROTO_REPORT_SIZE; i++) mbox[i] = i < len ? buf[i] : 0;
  mb_state = MB_PENDING;
}

uint8_t proto_get_report(__xdata uint8_t *buf) {
  uint8_t i;
  if(mb_state != MB_IDLE) {
    buf[0] = ST_BUSY;
    for(i = 1; i < PROTO_REPORT_SIZE; i++) buf[i] = 0;
  } else
    for(i = 0; i < PROTO_REPORT_SIZE; i++) buf[i] = mbox[i];
  return PROTO_REPORT_SIZE;
}
#pragma restore

// ---- main loop side ------------------------------------------------------------------
static void load_default(void) {
  xcopy(cfg, default_blob, default_blob_len);
  source = SRC_BUILTIN;
}

// Called when an upload fails: go back to the saved config, else the built-in one.
static void restore(void) {
  if(store_load())
    source = SRC_FLASH;
  else
    load_default();
  engine_start();
}

void proto_poll(void) {
  uint8_t cmd, seq, n, st = ST_OK, i;
  uint16_t off;
  __xdata uint8_t *d = &mbox[3];  // response data

  if(mb_state != MB_PENDING) return;
  cmd = mbox[0];
  seq = mbox[1];
  off = (uint16_t)mbox[2] | ((uint16_t)mbox[3] << 8);
  n = mbox[4];

  // clang-format off
  switch(cmd) {
    case CMD_HELLO:
      d[0] = PROTO_VERSION;
      d[1] = BLOB_VERSION;
      d[2] = FW_VERSION_MAJOR;
      d[3] = FW_VERSION_MINOR;
      d[4] = (uint8_t)BLOB_MAX;            d[5] = (uint8_t)(BLOB_MAX >> 8);
      off = engine_blob_len();
      d[6] = (uint8_t)off;                 d[7] = (uint8_t)(off >> 8);
      d[8] = source;
      off = store_seq();
      d[9] = (uint8_t)off;                 d[10] = (uint8_t)(off >> 8);
      d[11] = STORE_SLOT_COUNT;
      d[12] = cfg[HDR_N_LAYERS];
      d[13] = engine_layer();
      d[14] = uploading;
      break;

    case CMD_BEGIN:                               // off = total length
      if(off < BLOB_HEADER_SIZE || off > BLOB_MAX) { st = ST_RANGE; break; }
      upload_len = off;
      uploading = 1;
      engine_pause(1);
      break;

    case CMD_WRITE:
      if(!uploading) { st = ST_BAD_CMD; break; }
      if(n > PROTO_CHUNK || off + n > upload_len) { st = ST_RANGE; break; }
      xcopy(&cfg[off], &mbox[5], n);
      break;

    case CMD_COMMIT:
      if(!uploading) { st = ST_BAD_CMD; break; }
      uploading = 0;
      if(engine_verify() && ((uint16_t)cfg[HDR_LENGTH] | ((uint16_t)cfg[HDR_LENGTH + 1] << 8)) == upload_len) {
        source = SRC_RAM;
        engine_start();
      }
      else { st = ST_CRC; restore(); }
      engine_pause(0);
      break;

    case CMD_SAVE:
      if(uploading) { st = ST_BAD_CMD; break; }
      st = store_save();
      if(st == ST_OK) source = SRC_FLASH;
      off = store_seq();
      d[0] = (uint8_t)off; d[1] = (uint8_t)(off >> 8);
      for(i = 0; i < 6; i++) d[2 + i] = store_diag[i];
      break;

    case CMD_READ_FLASH:                          // off = code address
    case CMD_READ:                                // off = blob offset
      if(n > PROTO_REPORT_SIZE - 3 || off + n > (cmd == CMD_READ ? BLOB_MAX : 0x4000)) { st = ST_RANGE; break; }
      xcopy(d, cmd == CMD_READ ? (const uint8_t *)&cfg[off] : (const uint8_t *)(__code const uint8_t *)off, n);
      break;

    case CMD_BOOTLOADER:
      main_request_bootloader();
      break;

    case CMD_IDENTIFY:
      engine_identify();
      break;

    case CMD_LOAD_DEFAULT:
      if(uploading) { uploading = 0; engine_pause(0); }
      load_default();
      engine_start();
      break;

    default:
      st = ST_BAD_CMD;
  }
  // clang-format on

  if(st != ST_OK && cmd != CMD_SAVE)
    for(i = 0; i < PROTO_REPORT_SIZE - 3; i++) d[i] = 0;
  mbox[0] = st;
  mbox[1] = cmd;
  mbox[2] = seq;
  mb_state = MB_IDLE;
}

// exported for main.c at boot
void proto_load_boot_config(void) {
  if(store_load())
    source = SRC_FLASH;
  else
    load_default();
}
