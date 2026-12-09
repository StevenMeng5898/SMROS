#define _GNU_SOURCE
#include "s7_svc.h"
#include <pthread.h>
#include <stdio.h>

enum { THREADS = 4, ROUNDS = 32 };

static void *worker(void *arg) {
  (void)arg;
  for (int i = 0; i < ROUNDS; i++) {
    uint64_t created = s7_sc(S7_EVENT_CREATE, 0, 0, 0, 0, 0, 0);
    if (s7_err(created) || created == 0) {
      return (void *)1;
    }
    uint32_t event = (uint32_t)created;
    if (s7_err(s7_sc(S7_OBJECT_SIGNAL, event, 0, 1u << 24, 0, 0, 0))) {
      return (void *)2;
    }
    if (s7_err(s7_sc(S7_HANDLE_CLOSE, event, 0, 0, 0, 0, 0))) {
      return (void *)3;
    }
  }
  return 0;
}

int main(void) {
  pthread_t threads[THREADS];
  for (int i = 0; i < THREADS; i++) {
    if (pthread_create(&threads[i], 0, worker, 0) != 0) {
      printf("SMP7 kobj FAIL create\n");
      return 1;
    }
  }
  int bad = 0;
  for (int i = 0; i < THREADS; i++) {
    void *result = 0;
    pthread_join(threads[i], &result);
    if (result != 0) {
      bad = 1;
    }
  }
  printf("SMP7 kobj %s threads=%d rounds=%d\n", bad ? "FAIL" : "PASS", THREADS, ROUNDS);
  return bad;
}
