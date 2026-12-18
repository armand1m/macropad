// Config protocol over HID feature reports (see crates/p4-blob `proto`).
// The USB interrupt only copies reports in and out of a mailbox; commands run in
// proto_poll() from the main loop.
#pragma once
#include <stdint.h>

void    proto_set_report(__xdata uint8_t *buf, uint8_t len);   // ISR: command arrived
uint8_t proto_get_report(__xdata uint8_t *buf);                // ISR: fill response, ret len
void    proto_poll(void);                                      // main loop
uint8_t proto_source(void);                                    // SRC_* of the live config
void    proto_set_source(uint8_t src);
