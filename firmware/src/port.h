// Portability shims: the engine builds with SDCC for the CH552 and with clang/gcc for
// the host simulator (crates/p4-sim).
#pragma once
#include <stdint.h>

#ifdef __SDCC
#define XDATA __xdata
#define DATA  __data
#define CODE  __code
#else
#define XDATA
#define DATA
#define CODE
#endif
