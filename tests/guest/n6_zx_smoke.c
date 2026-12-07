// N-6 skt gate: freestanding EL0 Zircon object-syscall smoke (no libc).
// Every call below goes through a kobj-locked table and resolves the EL0
// handle (task_rt / process_rt) under it. 07e414b panics here with
// "lock-order violation held=0x10 next=0x1".
// Prints "ZXSMOKE ok rounds=<n>" on success, "ZXSMOKE FAIL step=<k>" otherwise.
#include <stddef.h>
#include <stdint.h>

#define ZX(n) (1000u + (n))
enum {
  SYS_HANDLE_CLOSE = ZX(6),
  SYS_HANDLE_DUP = ZX(8),
  SYS_CHANNEL_CREATE = ZX(20),
  SYS_CHANNEL_READ = ZX(21),
  SYS_CHANNEL_WRITE = ZX(23),
  SYS_EVENT_CREATE = ZX(53),
  SYS_FUTEX_WAIT = ZX(55),
  SYS_FUTEX_WAKE = ZX(56),
  SYS_VMO_CREATE = ZX(68),
  SYS_VMO_WRITE = ZX(70),
  SYS_VMO_GET_SIZE = ZX(71),
  SYS_VMO_SET_SIZE = ZX(72),
  SYS_DEBUG_WRITE = ZX(96),
  LNX_EXIT = 93,
};
#define RIGHT_SAME 0x80000000u
#define ROUNDS 64

static inline uint64_t sc(uint64_t n, uint64_t a0, uint64_t a1, uint64_t a2,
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
static inline int is_err(uint64_t v) { return (int64_t)v < 0 && (int64_t)v > -4096; }

void *memset(void *d, int c, size_t n) {
  unsigned char *p = d;
  while (n--) *p++ = (unsigned char)c;
  return d;
}
void *memcpy(void *d, const void *s, size_t n) {
  unsigned char *o = d;
  const unsigned char *i = s;
  while (n--) *o++ = *i++;
  return d;
}

static size_t slen(const char *s) { size_t n = 0; while (s[n]) n++; return n; }
static void puts_(const char *s) { sc(SYS_DEBUG_WRITE, (uint64_t)s, slen(s), 0, 0, 0, 0); }
static void putu(uint64_t v) {
  char o[24];
  int n = 23;
  o[n] = 0;
  do { o[--n] = (char)('0' + v % 10); v /= 10; } while (v && n > 0);
  puts_(&o[n]);
}
static void fail(unsigned step) {
  puts_("ZXSMOKE FAIL step=");
  putu(step);
  puts_("\n");
  sc(LNX_EXIT, 1, 0, 0, 0, 0, 0);
  for (;;) {}
}
#define CHECK(step, expr) do { if (is_err(expr)) fail(step); } while (0)

static volatile int32_t g_futex = 7;
static char g_msg[64] = "n6-zx-smoke", g_out[64];

static void run_round(void) {
  uint64_t vmo = sc(SYS_VMO_CREATE, 4096, 1, 0, 0, 0, 0);
  CHECK(1, vmo);
  CHECK(2, sc(SYS_VMO_WRITE, (uint32_t)vmo, (uint64_t)g_msg, 8, 0, 0, 0));
  CHECK(3, sc(SYS_VMO_SET_SIZE, (uint32_t)vmo, 8192, 0, 0, 0, 0));
  CHECK(4, sc(SYS_VMO_GET_SIZE, (uint32_t)vmo, 0, 0, 0, 0, 0));
  uint64_t dup = sc(SYS_HANDLE_DUP, (uint32_t)vmo, RIGHT_SAME, 0, 0, 0, 0);
  CHECK(5, dup);
  CHECK(6, sc(SYS_HANDLE_CLOSE, (uint32_t)dup, 0, 0, 0, 0, 0));

  uint64_t pair = sc(SYS_CHANNEL_CREATE, 0, 0, 0, 0, 0, 0);
  CHECK(7, pair);
  uint32_t ch0 = (uint32_t)(pair >> 32), ch1 = (uint32_t)pair;
  CHECK(8, sc(SYS_CHANNEL_WRITE, ch0, 0, (uint64_t)g_msg, 16, 0, 0));
  // Unmapped dest: copy happens after the kobj guard drops. Must return an
  // error (ZX_ERR_INVALID_ARGS from EFAULT), not panic, and leave the message.
  uint64_t bad = sc(SYS_CHANNEL_READ, ch1, 0, 1, 16, 0, 0);
  if (!is_err(bad)) fail(21);
  CHECK(9, sc(SYS_CHANNEL_READ, ch1, 0, (uint64_t)g_out, 16, 0, 0));
  for (int i = 0; i < 11; i++) if (g_out[i] != g_msg[i]) fail(10);

  uint64_t ev = sc(SYS_EVENT_CREATE, 0, 0, 0, 0, 0, 0);
  CHECK(11, ev);
  uint32_t hin = (uint32_t)ev, hout = 0;
  CHECK(12, sc(SYS_CHANNEL_WRITE, ch0, 0, (uint64_t)g_msg, 8, (uint64_t)&hin, 1));
  CHECK(13, sc(SYS_CHANNEL_READ, ch1, 0, (uint64_t)g_out, 8, (uint64_t)&hout, 1));
  if (hout == 0) fail(14);
  CHECK(15, sc(SYS_HANDLE_CLOSE, hout, 0, 0, 0, 0, 0));

  CHECK(16, sc(SYS_FUTEX_WAKE, (uint64_t)&g_futex, 1, 0, 0, 0, 0));
  // Value mismatch: must return an error without blocking.
  uint64_t r = sc(SYS_FUTEX_WAIT, (uint64_t)&g_futex, (uint64_t)(g_futex + 1), 0, 0, 0, 0);
  if (!is_err(r)) fail(17);

  CHECK(18, sc(SYS_HANDLE_CLOSE, ch0, 0, 0, 0, 0, 0));
  CHECK(19, sc(SYS_HANDLE_CLOSE, ch1, 0, 0, 0, 0, 0));
  CHECK(20, sc(SYS_HANDLE_CLOSE, (uint32_t)vmo, 0, 0, 0, 0, 0));
}

int n6_zx_smoke_main(void) {
  puts_("ZXSMOKE begin\n");
  for (int i = 0; i < ROUNDS; i++) run_round();
  puts_("ZXSMOKE ok rounds=");
  putu(ROUNDS);
  puts_("\n");
  sc(LNX_EXIT, 0, 0, 0, 0, 0, 0);
  for (;;) {}
}

__asm__(".section .text.start,\"ax\",%progbits\n"
        ".global _start\n"
        ".type _start,%function\n"
        "_start:\n"
        "  mov x29, #0\n"
        "  mov x30, #0\n"
        "  bl n6_zx_smoke_main\n"
        "1: wfe\n"
        "  b 1b\n"
        ".text\n");
