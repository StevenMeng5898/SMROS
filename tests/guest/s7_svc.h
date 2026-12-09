#pragma once
#include <stdint.h>

#define ZX(n) (1000u + (n))
enum {
  S7_HANDLE_CLOSE = ZX(6),
  S7_HANDLE_DUP = ZX(8),
  S7_OBJECT_SIGNAL = ZX(13),
  S7_CHANNEL_CREATE = ZX(20),
  S7_CHANNEL_READ = ZX(21),
  S7_CHANNEL_WRITE = ZX(23),
  S7_EVENT_CREATE = ZX(53),
  S7_FUTEX_WAIT = ZX(55),
  S7_FUTEX_WAKE = ZX(56),
  S7_VMO_CREATE = ZX(68)
};

static inline uint64_t s7_sc(uint64_t n, uint64_t a0, uint64_t a1, uint64_t a2,
                             uint64_t a3, uint64_t a4, uint64_t a5) {
  register uint64_t x0 __asm__("x0") = a0;
  register uint64_t x1 __asm__("x1") = a1;
  register uint64_t x2 __asm__("x2") = a2;
  register uint64_t x3 __asm__("x3") = a3;
  register uint64_t x4 __asm__("x4") = a4;
  register uint64_t x5 __asm__("x5") = a5;
  register uint64_t x8 __asm__("x8") = n;
  __asm__ volatile("svc #0"
                   : "+r"(x0)
                   : "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5), "r"(x8)
                   : "memory");
  return x0;
}

static inline int s7_err(uint64_t value) {
  return (int64_t)value < 0 && (int64_t)value > -4096;
}
