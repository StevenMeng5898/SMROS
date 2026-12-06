// SMROS perf-gate EL0 microbenchmark.
//
// Every case runs SAMPLES (1001 by default) timed batches of BATCH operations after WARMUP
// untimed batches. A batch is timed with two zx_clock_get_monotonic syscalls
// (ns, CNTVCT-backed in the kernel); EL0 cannot read CNTVCT_EL0 directly
// because the kernel leaves CNTKCTL_EL1.EL0VCTEN clear, and this benchmark
// must not change kernel timer policy. The clock-pair overhead is measured
// by the "clock_pair" case and reported so the host can subtract it.
//
// Output, one line per case (parsed by scripts/perf-gate/parse_guest.py):
//   PERFGATE case=<name> batch=<B> samples=<S> min=<ns> median=<ns> p99=<ns> max=<ns> errors=<n> outliers_gt2x=<n>
// All ns values are per *batch*; the host divides by B.

#include <stddef.h>
#include <stdint.h>

#define ZX(n) (1000u + (n))
enum {
  SYS_CLOCK_MONO = ZX(2),
  SYS_HANDLE_CLOSE = ZX(6),
  SYS_HANDLE_DUP = ZX(8),
  SYS_CHANNEL_CREATE = ZX(20),
  SYS_CHANNEL_READ = ZX(21),
  SYS_CHANNEL_WRITE = ZX(23),
  SYS_EVENT_CREATE = ZX(53),
  SYS_FUTEX_WAIT = ZX(55),
  SYS_FUTEX_WAKE = ZX(56),
  SYS_FUTEX_REQUEUE = ZX(57),
  SYS_VMO_CREATE = ZX(68),
  SYS_VMO_WRITE = ZX(70),
  SYS_VMO_GET_SIZE = ZX(71),
  SYS_VMO_SET_SIZE = ZX(72),
  SYS_DEBUG_WRITE = ZX(96),
  LNX_SCHED_YIELD = 124,
  LNX_GETPID = 172,
  LNX_EXIT = 93,
};
#define RIGHT_SAME 0x80000000u

#ifndef PERFGATE_SAMPLES
#define PERFGATE_SAMPLES 1001
#endif
#ifndef PERFGATE_WARMUP
#define PERFGATE_WARMUP 5
#endif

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
#define SC0(n) sc((n), 0, 0, 0, 0, 0, 0)
#define SC1(n, a) sc((n), (uint64_t)(a), 0, 0, 0, 0, 0)
#define SC2(n, a, b) sc((n), (uint64_t)(a), (uint64_t)(b), 0, 0, 0, 0)
// zx/Linux errors are small negative values; a channel pair packs two
// handles (h0 << 32 | h1) and may have the top bit set.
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
static void puts_(const char *s) { SC2(SYS_DEBUG_WRITE, s, slen(s)); }
static void putu(uint64_t v) {
  char b[24];
  int n = 0;
  if (v == 0) { puts_("0"); return; }
  while (v && n < 23) { b[n++] = (char)('0' + v % 10); v /= 10; }
  char o[24];
  for (int i = 0; i < n; i++) o[i] = b[n - 1 - i];
  o[n] = 0;
  puts_(o);
}

static uint64_t now(void) { return SC0(SYS_CLOCK_MONO); }

// ---- shared fixture state -------------------------------------------------
static uint32_t g_vmo, g_vmo_rs, g_ch0, g_ch1, g_xfer, g_vmo_toggle;
static volatile int32_t g_futex_a = 7, g_futex_b = 9;
static char g_msg[1024], g_out[1024];
static uint32_t g_errors;

static void chk(uint64_t r) { if (is_err(r)) g_errors++; }

// ---- cases: each runs ONE operation (the harness loops BATCH times) ------
static void op_clock_pair(void) {}
static void op_null_zx(void) { chk(SC0(SYS_CLOCK_MONO)); }
static void op_getpid(void) { chk(SC0(LNX_GETPID)); }
static void op_handle_dup_close(void) {
  uint64_t h = SC2(SYS_HANDLE_DUP, g_vmo, RIGHT_SAME);
  if (is_err(h)) { g_errors++; return; }
  chk(SC1(SYS_HANDLE_CLOSE, (uint32_t)h));
}
static void op_handle_lookup(void) { chk(SC1(SYS_VMO_GET_SIZE, g_vmo)); }
static void chan_wr(size_t n) {
  chk(sc(SYS_CHANNEL_WRITE, g_ch0, 0, (uint64_t)g_msg, n, 0, 0));
  chk(sc(SYS_CHANNEL_READ, g_ch1, 0, (uint64_t)g_out, n, 0, 0));
}
static void op_chan_wr_64(void) { chan_wr(64); }
static void op_chan_wr_1k(void) { chan_wr(1024); }
static void op_chan_wr_handle(void) {
  uint32_t hin = g_xfer, hout = 0;
  chk(sc(SYS_CHANNEL_WRITE, g_ch0, 0, (uint64_t)g_msg, 8, (uint64_t)&hin, 1));
  chk(sc(SYS_CHANNEL_READ, g_ch1, 0, (uint64_t)g_out, 8, (uint64_t)&hout, 1));
  if (hout != 0) g_xfer = hout; else g_errors++;
}
static void op_chan_create_close(void) {
  uint64_t pair = SC0(SYS_CHANNEL_CREATE);
  if (is_err(pair)) { g_errors++; return; }
  chk(SC1(SYS_HANDLE_CLOSE, (uint32_t)(pair >> 32)));
  (void)SC1(SYS_HANDLE_CLOSE, (uint32_t)pair);  // peer may already be gone
}
static void op_futex_wake_none(void) { chk(SC2(SYS_FUTEX_WAKE, &g_futex_a, 1)); }
static void op_futex_wait_mismatch(void) {
  // Value mismatch: must return ZX_ERR_BAD_STATE without blocking.
  uint64_t r = sc(SYS_FUTEX_WAIT, (uint64_t)&g_futex_a, (uint64_t)(g_futex_a + 1), 0, 0, 0, 0);
  if (!is_err(r)) g_errors++;
}
static void op_futex_requeue_none(void) {
  chk(sc(SYS_FUTEX_REQUEUE, (uint64_t)&g_futex_a, 1, (uint64_t)g_futex_a,
         (uint64_t)&g_futex_b, 1, 0));
}
static void op_sched_yield(void) { chk(SC0(LNX_SCHED_YIELD)); }
static void op_vmo_set_size(void) {
  g_vmo_toggle ^= 1;
  chk(SC2(SYS_VMO_SET_SIZE, g_vmo_rs, g_vmo_toggle ? 8192 : 4096));
}
static void op_page_alloc_free(void) {
  // create a 1-page VMO, commit its page by writing, then free it.
  uint64_t h = SC2(SYS_VMO_CREATE, 4096, 0);
  if (is_err(h)) { g_errors++; return; }
  chk(sc(SYS_VMO_WRITE, (uint32_t)h, (uint64_t)g_msg, 1, 0, 0, 0));
  chk(SC1(SYS_HANDLE_CLOSE, (uint32_t)h));
}

struct bcase { const char *name; void (*op)(void); uint32_t batch; uint32_t samples; };
// Batches are sized so one timed batch stays around 15-40 us of guest time.
// With the 10 ms scheduler tick that keeps the share of samples hit by a
// timer IRQ well under 1 %, so p99 measures the path and max shows the IRQ.
static const struct bcase CASES[] = {
  {"clock_pair", op_clock_pair, 1, PERFGATE_SAMPLES},
  {"null_syscall_zx", op_null_zx, 8, PERFGATE_SAMPLES},
  {"null_syscall_linux_getpid", op_getpid, 8, PERFGATE_SAMPLES},
  {"handle_dup_close", op_handle_dup_close, 4, PERFGATE_SAMPLES},
  {"handle_lookup_vmo_get_size", op_handle_lookup, 8, PERFGATE_SAMPLES},
  {"channel_write_read_64B", op_chan_wr_64, 4, PERFGATE_SAMPLES},
  {"channel_write_read_1KiB", op_chan_wr_1k, 4, PERFGATE_SAMPLES},
  {"channel_write_read_1handle", op_chan_wr_handle, 2, PERFGATE_SAMPLES},
  {"channel_create_close", op_chan_create_close, 2, PERFGATE_SAMPLES},
  {"futex_wake_no_waiter", op_futex_wake_none, 8, PERFGATE_SAMPLES},
  {"futex_wait_value_mismatch", op_futex_wait_mismatch, 8, PERFGATE_SAMPLES},
  {"futex_requeue_no_waiter", op_futex_requeue_none, 8, PERFGATE_SAMPLES},
  {"sched_yield_tick_bound", op_sched_yield, 4, 51},
  {"vmo_set_size_4k_8k", op_vmo_set_size, 4, PERFGATE_SAMPLES},
  {"page_alloc_free_vmo_commit", op_page_alloc_free, 2, PERFGATE_SAMPLES},
};

static uint64_t samples[PERFGATE_SAMPLES];

static void sort_u64(uint64_t *a, size_t n) {
  for (size_t i = 1; i < n; i++) {
    uint64_t v = a[i];
    size_t j = i;
    while (j > 0 && a[j - 1] > v) { a[j] = a[j - 1]; j--; }
    a[j] = v;
  }
}

static int setup(void) {
  for (size_t i = 0; i < sizeof g_msg; i++) g_msg[i] = (char)('A' + i % 26);
  uint64_t v = SC2(SYS_VMO_CREATE, 4096, 0);
  uint64_t vr = SC2(SYS_VMO_CREATE, 4096, 1);  // bit0 = resizable
  uint64_t p = SC0(SYS_CHANNEL_CREATE);
  uint64_t e = SC1(SYS_EVENT_CREATE, 0);
  if (is_err(v) || is_err(vr) || is_err(p) || is_err(e)) {
    puts_("PERFGATE setup vmo="); putu(is_err(v) ? (uint64_t)(-(int64_t)v) : 0);
    puts_(" channel="); putu(is_err(p) ? (uint64_t)(-(int64_t)p) : 0);
    puts_(" event="); putu(is_err(e) ? (uint64_t)(-(int64_t)e) : 0);
    puts_(" (negated zx status, 0 = ok)\n");
    return -1;
  }
  g_vmo = (uint32_t)v;
  g_vmo_rs = (uint32_t)vr;
  g_ch0 = (uint32_t)(p >> 32);
  g_ch1 = (uint32_t)p;
  g_xfer = (uint32_t)e;
  return 0;
}

int perfgate_main(uint64_t sp) {
  (void)sp;
  puts_("PERFGATE begin version=2 samples=");
  putu(PERFGATE_SAMPLES);
  puts_(" warmup=");
  putu(PERFGATE_WARMUP);
  puts_(" timer=zx_clock_get_monotonic\n");
  if (setup() != 0) {
    puts_("PERFGATE setup FAIL\n");
    SC1(LNX_EXIT, 2);
  }
  for (size_t c = 0; c < sizeof CASES / sizeof CASES[0]; c++) {
    const struct bcase *k = &CASES[c];
    g_errors = 0;
    for (int w = 0; w < PERFGATE_WARMUP; w++)
      for (uint32_t i = 0; i < k->batch; i++) k->op();
    uint32_t warm_err = g_errors;
    g_errors = 0;
    const uint32_t n = k->samples;
    for (uint32_t s = 0; s < n; s++) {
      uint64_t t0 = now();
      for (uint32_t i = 0; i < k->batch; i++) k->op();
      uint64_t t1 = now();
      samples[s] = t1 >= t0 ? t1 - t0 : 0;
    }
    sort_u64(samples, n);
    size_t p99 = (n * 99 + 99) / 100 - 1;
    uint64_t med = samples[n / 2];
    uint32_t outliers = 0;
    for (uint32_t s = 0; s < n; s++)
      if (samples[s] > 2 * med) outliers++;
    puts_("PERFGATE case="); puts_(k->name);
    puts_(" batch="); putu(k->batch);
    puts_(" samples="); putu(n);
    puts_(" min="); putu(samples[0]);
    puts_(" median="); putu(med);
    puts_(" p99="); putu(samples[p99]);
    puts_(" max="); putu(samples[n - 1]);
    puts_(" errors="); putu(g_errors + warm_err);
    puts_(" outliers_gt2x="); putu(outliers);
    puts_("\n");
  }
  puts_("PERFGATE end\n");
  SC1(LNX_EXIT, 0);
  for (;;) __asm__ volatile("wfe");
  return 0;
}
