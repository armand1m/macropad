// Persistent config slots in code flash (see crates/p4-blob `store`).
#pragma once
#include <stdint.h>

uint8_t store_load(void);  // newest valid slot -> cfg; 1 on success
uint8_t store_save(void);  // cfg -> next slot; ST_OK / ST_FLASH
uint16_t store_seq(void);  // sequence number of the newest saved slot (= saves)

// store_diag[0] after a save
#define SAVE_OK       0
#define SAVE_REFUSED  1                // the chip rejected a write (ROM_STATUS in [1])
#define SAVE_MISMATCH 2                // written, but read back differently
extern __xdata uint8_t store_diag[6];  // stage, ROM_STATUS, addr lo, addr hi, expected, actual

// n bytes from src, in any memory (a generic pointer), to dst in xRAM
void xcopy(__xdata uint8_t *dst, const uint8_t *src, uint16_t n);
