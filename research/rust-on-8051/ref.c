// engine.c's versions, verbatim apart from names and an explicit buffer argument
#include <stdint.h>
static uint8_t scale8(uint8_t c, uint8_t s) { return (uint8_t)(((uint16_t)c * s) >> 8); }
void ref_hue_rgb(uint8_t hue, uint8_t v, __xdata uint8_t *out) {
  uint8_t x;
  if(hue < 85)       { x = hue * 3;         out[0] = 255 - x; out[1] = x;       out[2] = 0; }
  else if(hue < 170) { x = (hue - 85) * 3;  out[0] = 0;       out[1] = 255 - x; out[2] = x; }
  else               { x = (hue - 170) * 3; out[0] = x;       out[1] = 0;       out[2] = 255 - x; }
  out[0] = scale8(out[0], v); out[1] = scale8(out[1], v); out[2] = scale8(out[2], v);
}
uint16_t ref_crc16(__xdata uint8_t *p, uint16_t n) {
  uint16_t crc = 0xFFFF;
  uint8_t i;
  while(n--) {
    crc ^= (uint16_t)(*p++) << 8;
    for(i = 0; i < 8; i++) crc = (crc & 0x8000) ? (crc << 1) ^ 0x1021 : crc << 1;
  }
  return crc;
}
