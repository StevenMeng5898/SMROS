#define _GNU_SOURCE
#include "s7_svc.h"
#include <pthread.h>
#include <stdio.h>

enum { THREADS = 8 };
static uint32_t handle;
static int wins;

static void *closer(void *arg) {
  (void)arg;
  uint64_t result = s7_sc(S7_HANDLE_CLOSE, handle, 0, 0, 0, 0, 0);
  if (!s7_err(result)) {
    __atomic_fetch_add(&wins, 1, __ATOMIC_RELAXED);
  }
  return 0;
}

int main(void) {
  uint32_t event = 0;
  uint64_t created = s7_sc(S7_EVENT_CREATE, 0, (uint64_t)&event, 0, 0, 0, 0);
  if (s7_err(created) || event == 0) {
    printf("SMP7 handle FAIL create\n");
    return 1;
  }
  handle = event;
  pthread_t threads[THREADS];
  for (int i = 0; i < THREADS; i++) {
    if (pthread_create(&threads[i], 0, closer, 0) != 0) {
      printf("SMP7 handle FAIL thread\n");
      return 1;
    }
  }
  for (int i = 0; i < THREADS; i++) {
    pthread_join(threads[i], 0);
  }
  int ok = wins == 1;
  printf("SMP7 handle %s wins=%d\n", ok ? "PASS" : "FAIL", wins);
  return ok ? 0 : 1;
}
