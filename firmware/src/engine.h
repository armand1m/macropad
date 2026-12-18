// Push-4 engine: interprets a config blob (see crates/p4-blob) on a 5 ms tick.
#pragma once
#include "port.h"
#include "blob_format.h"

extern XDATA uint8_t cfg[BLOB_MAX];         // the live config

uint8_t  engine_verify(void);               // 1 if cfg holds a valid blob
void     engine_start(void);                // (re)start with the blob in cfg
void     engine_tick(uint8_t keys);         // debounced key mask, bit i = key i+1
void     engine_pause(uint8_t on);          // stop running while cfg is rewritten
void     engine_identify(void);             // blink white for a second
uint8_t  engine_layer(void);                // active layer
uint16_t engine_blob_len(void);
