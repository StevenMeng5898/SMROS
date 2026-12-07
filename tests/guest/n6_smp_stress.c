// SMP stress for hermes guest + SKT: glibc pthreads on several CPUs.
//  S1 sched_yield + atomic bump (migration / IPI)
//  S2 blocking pipe read woken by a writer on another thread
//  S3 4 pipe pairs x 100 ping-pong rounds
// Prints "SMPSTRESS ok ..." only if every stage passed.
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

enum { YIELD_THREADS = 8, YIELD_ROUNDS = 64, PAIRS = 4, PONG_ROUNDS = 100 };

static atomic_int g_bumps;
static atomic_int g_cpus_seen;
static int g_pipe[2];
static atomic_int g_woke;

static void msg(const char *s) {
  size_t n = strlen(s);
  if (write(1, s, n) != (ssize_t)n) {
    _exit(1);
  }
}

static void *yielder(void *arg) {
  int id = (int)(uintptr_t)arg;
  unsigned mask = 0;
  for (int i = 0; i < YIELD_ROUNDS; i++) {
    int cpu = sched_getcpu();
    if (cpu >= 0 && cpu < 32) {
      mask |= 1u << cpu;
    }
    atomic_fetch_add_explicit(&g_bumps, 1, memory_order_relaxed);
    if (sched_yield() != 0 && errno != ENOSYS) {
      return (void *)(intptr_t)2;
    }
    (void)id;
  }
  atomic_fetch_or_explicit(&g_cpus_seen, (int)mask, memory_order_relaxed);
  return 0;
}

static void *blocker(void *arg) {
  char c = 0;
  ssize_t n = read(g_pipe[0], &c, 1);
  atomic_store_explicit(&g_woke, (n == 1 && c == 's') ? 1 : -1, memory_order_release);
  (void)arg;
  return 0;
}

struct pair {
  int in;
  int out;
  int ok;
};

static void *pinger(void *a) {
  struct pair *x = a;
  char c = 'p';
  for (int i = 0; i < PONG_ROUNDS; i++) {
    if (write(x->out, &c, 1) != 1) {
      return 0;
    }
    if (read(x->in, &c, 1) != 1) {
      return 0;
    }
    x->ok++;
  }
  return 0;
}

static void *ponger(void *a) {
  struct pair *x = a;
  char c;
  for (int i = 0; i < PONG_ROUNDS; i++) {
    if (read(x->in, &c, 1) != 1) {
      return 0;
    }
    if (write(x->out, &c, 1) != 1) {
      return 0;
    }
    x->ok++;
  }
  return 0;
}

int main(void) {
  msg("SMPSTRESS begin\n");

  pthread_t yt[YIELD_THREADS];
  atomic_store(&g_bumps, 0);
  atomic_store(&g_cpus_seen, 0);
  for (int i = 0; i < YIELD_THREADS; i++) {
    if (pthread_create(&yt[i], 0, yielder, (void *)(uintptr_t)i) != 0) {
      msg("SMPSTRESS FAIL S1 create\n");
      return 2;
    }
  }
  for (int i = 0; i < YIELD_THREADS; i++) {
    void *rc = (void *)(intptr_t)1;
    pthread_join(yt[i], &rc);
    if (rc != 0) {
      msg("SMPSTRESS FAIL S1 join\n");
      return 3;
    }
  }
  if (atomic_load(&g_bumps) != YIELD_THREADS * YIELD_ROUNDS) {
    msg("SMPSTRESS FAIL S1 count\n");
    return 4;
  }
  msg("SMPSTRESS S1 ok\n");

  if (pipe(g_pipe) != 0) {
    msg("SMPSTRESS FAIL S2 pipe\n");
    return 5;
  }
  atomic_store(&g_woke, 0);
  pthread_t br;
  if (pthread_create(&br, 0, blocker, 0) != 0) {
    msg("SMPSTRESS FAIL S2 create\n");
    return 6;
  }
  for (int i = 0; i < 64; i++) {
    (void)sched_yield();
  }
  char w = 's';
  if (write(g_pipe[1], &w, 1) != 1) {
    msg("SMPSTRESS FAIL S2 write\n");
    return 7;
  }
  pthread_join(br, 0);
  if (atomic_load(&g_woke) != 1) {
    msg("SMPSTRESS FAIL S2 wake\n");
    return 8;
  }
  msg("SMPSTRESS S2 ok\n");

  int a2b[PAIRS][2], b2a[PAIRS][2];
  struct pair ping[PAIRS], pong[PAIRS];
  pthread_t th[PAIRS * 2];
  for (int i = 0; i < PAIRS; i++) {
    if (pipe(a2b[i]) != 0 || pipe(b2a[i]) != 0) {
      msg("SMPSTRESS FAIL S3 pipe\n");
      return 9;
    }
    ping[i] = (struct pair){b2a[i][0], a2b[i][1], 0};
    pong[i] = (struct pair){a2b[i][0], b2a[i][1], 0};
    if (pthread_create(&th[2 * i], 0, pinger, &ping[i]) != 0 ||
        pthread_create(&th[2 * i + 1], 0, ponger, &pong[i]) != 0) {
      msg("SMPSTRESS FAIL S3 create\n");
      return 10;
    }
  }
  int total = 0;
  for (int i = 0; i < PAIRS * 2; i++) {
    pthread_join(th[i], 0);
  }
  for (int i = 0; i < PAIRS; i++) {
    total += ping[i].ok + pong[i].ok;
  }
  if (total != PAIRS * PONG_ROUNDS * 2) {
    printf("SMPSTRESS FAIL S3 rounds_ok=%d expect=%d\n", total,
           PAIRS * PONG_ROUNDS * 2);
    fflush(stdout);
    return 11;
  }
  printf("SMPSTRESS ok threads=%d yield=%d pipe_rounds=%d cpus_mask=%d\n",
         YIELD_THREADS, YIELD_THREADS * YIELD_ROUNDS, total,
         atomic_load(&g_cpus_seen));
  fflush(stdout);
  return 0;
}
