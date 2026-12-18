// Persistent config slots in code flash (see crates/p4-blob `store`).
#pragma once
#include <stdint.h>

uint8_t  store_load(void);        // newest valid slot -> cfg; 1 on success
uint8_t  store_save(void);        // cfg -> next slot; ST_OK / ST_FLASH
uint16_t store_seq(void);         // sequence number of the newest saved slot (= saves)
