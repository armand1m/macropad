/* SDCC 4.6.0 #16555, mcs51: a store through `*(T *)(&p[i])` on a generic pointer misses.
 *
 *   sdcc -mmcs51 --model-small repro.c
 *   printf 'step 3000\ndump xram 0x100 0x107\nquit\n' | s51 -t 8052 repro.ihx
 *
 * Expected: 00 11 00 22 00 00 00 00
 * Actual:   00 00 00 00 00 00 00 00   (neither store lands in buf; in a larger
 *           program the first one landed at p[2] instead of p[1])
 *
 * Writing `p[1]`, `*(p + 1)`, `*(T *)(p + 1)`, or using an __xdata-qualified pointer
 * instead of a generic one, all work. llvm-cbe emits the failing form for every
 * store at a constant offset, which is how this was found.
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
  f(buf);
  while(1);
}
