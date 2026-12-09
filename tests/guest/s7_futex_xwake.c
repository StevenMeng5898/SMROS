#define _GNU_SOURCE
#include "s7_svc.h"
#include <pthread.h>
#include <sched.h>
#include <stdio.h>

enum { ROUNDS = 200 };
static volatile int32_t word = 1;
static int waiter_cpu = -1;
static int waker_cpu = -1;
static int woke;

static void *waiter(void *arg) {
  (void)arg;
  waiter_cpu = sched_getcpu();
  for (int i = 0; i < ROUNDS; i++) {
    while (__atomic_load_n(&word, __ATOMIC_ACQUIRE) != 0) {
      s7_sc(S7_FUTEX_WAIT, (uint64_t)&word, 1, 0, 0, 0, 0);
    }
    __atomic_store_n(&word, 1, __ATOMIC_RELEASE);
    woke++;
  }
  return 0;
}

static void *waker(void *arg) {
  (void)arg;
  waker_cpu = sched_getcpu();
  for (int i = 0; i < ROUNDS; i++) {
    __atomic_store_n(&word, 0, __ATOMIC_RELEASE);
    s7_sc(S7_FUTEX_WAKE, (uint64_t)&word, 1, 0, 0, 0, 0);
    while (__atomic_load_n(&word, __ATOMIC_ACQUIRE) == 0) {
      sched_yield();
    }
  }
  return 0;
}

int main(void) {
  pthread_t a, b;
  if (pthread_create(&a, 0, waiter, 0) != 0 || pthread_create(&b, 0, waker, 0) != 0) {
    printf("SMP7 futex FAIL create\n");
    return 1;
  }
  pthread_join(a, 0);
  pthread_join(b, 0);
  int ok = woke == ROUNDS;
  printf("SMP7 futex %s woke=%d waiter_cpu=%d waker_cpu=%d\n", ok ? "PASS" : "FAIL", woke,
         waiter_cpu, waker_cpu);
  return ok ? 0 : 1;
}
