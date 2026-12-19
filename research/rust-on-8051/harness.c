#include <stdint.h>
uint8_t p4_scale8(uint8_t c, uint8_t s);
void p4_hue_rgb(uint8_t hue, uint8_t v, void *out);
uint16_t p4_crc16(void *p, uint16_t len);
void ref_hue_rgb(uint8_t hue, uint8_t v, __xdata uint8_t *out);
uint16_t ref_crc16(__xdata uint8_t *p, uint16_t n);

__xdata uint8_t buf[275];
__xdata uint8_t a[3], b[3];
__xdata __at(0x0300) uint16_t res[6];   // hue mismatches, crc rust, crc c, check value, timer rust, timer c
__sfr __at(0x8C) TH0;
__sfr __at(0x8A) TL0;
__sfr __at(0x89) TMOD;
__sbit __at(0x8C) TR0;
static uint16_t timer(void) { return (uint16_t)TH0 << 8 | TL0; }
static const uint8_t vs[5] = {0, 1, 77, 160, 255};

void t_rust(void) { res[1] = p4_crc16(buf, sizeof buf); }
void t_c(void)    { res[2] = ref_crc16(buf, sizeof buf); }
void done(void)   { }

void main(void) {
  uint16_t i, bad = 0;
  uint8_t h, j;
  for(i = 0; i < sizeof buf; i++) buf[i] = (uint8_t)(i * 37 + 11);
  for(j = 0; j < 5; j++) {
    h = 0;
    do {
      p4_hue_rgb(h, vs[j], a);
      ref_hue_rgb(h, vs[j], b);
      if(a[0] != b[0] || a[1] != b[1] || a[2] != b[2]) bad++;
    } while(++h);
  }
  res[0] = bad;
  for(i = 0; i < 9; i++) buf[i] = '1' + i;
  res[3] = p4_crc16(buf, 9);                     // CRC-16/CCITT-FALSE check value: 0x29b1
  for(i = 0; i < sizeof buf; i++) buf[i] = (uint8_t)(i * 37 + 11);
  TMOD = 0x01; TH0 = 0; TL0 = 0; TR0 = 1;      // timer 0: 16-bit, counts machine cycles
  i = timer(); t_rust(); res[4] = timer() - i;
  i = timer(); t_c();    res[5] = timer() - i;
  TR0 = 0;
  done();
  while(1);
}
