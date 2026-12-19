// ===================================================================================
// USB HID Functions for CH551, CH552 and CH554
// ===================================================================================

#pragma once
#include <stdint.h>
#include "usb_handler.h"

void HID_init(void);                                      // setup USB-HID
uint8_t HID_ready(void);                                  // EP1 free for a report?
void HID_send(uint8_t len);                               // send EP1_buffer

extern volatile __bit MIDI_busy;                          // EP2 (USB-MIDI) armed, not read yet
