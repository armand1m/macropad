// What the engine needs from the outside world. Implemented by firmware/src/main.c on the
// device and by the simulator on the host.
#pragma once
#include "port.h"

void hal_send_keyboard(uint8_t mods, XDATA uint8_t *keys6);
void hal_send_consumer(uint16_t usage);
void hal_send_mouse(uint8_t buttons, int8_t dx, int8_t dy, int8_t wheel);
void hal_midi(uint8_t status, uint8_t data1, uint8_t data2);  // one channel message
void hal_leds(XDATA uint8_t *rgb12);  // 4 x {r, g, b}, already brightness-scaled
void hal_bootloader(void);
