/* mcs51: a store through `*(T *)(&p[i])`, with p a generic pointer, is emitted as an
 * internal-RAM store (`mov @r1`) of the address's low byte, so it misses the object and
 * corrupts iRAM instead.
 *
 *   sdcc -mmcs51 --model-small repro.c
 *   printf 'step 3000\ndump xram 0x100 0x107\nquit\n' | s51 -t 8052 repro.ihx
 *
 * Expected: 00 11 00 22 00 00 00 00
 * Actual:   00 00 00 00 00 00 00 00
 *
 * Seen with 4.6.0 #16555 (macOS), 4.6.4 #16999 (macOS snapshot) and
 * 4.6.7 #17462 (Linux snapshot, 2026-12-14).
 *
 * Reported upstream: https://sourceforge.net/p/sdcc/bugs/4365/
 */
#include <stdint.h>

__xdata __at(0x0100) uint8_t buf[8];

void f(uint8_t *p) {
  *(uint8_t *)(&p[1]) = 0x11;
  *(uint8_t *)(&p[3]) = 0x22;
}

void main(void) {
  uint8_t i;
  for(i = 0; i < 8; i++) buf[i] = 0;
  f((uint8_t *)buf);
  while(1);
}
