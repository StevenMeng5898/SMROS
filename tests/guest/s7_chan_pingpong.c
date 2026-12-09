#define _GNU_SOURCE
#include "s7_svc.h"
#include <pthread.h>
#include <stdio.h>

enum { ROUNDS = 200 };
static uint32_t left;
static uint32_t right;

static void *pong(void *arg) {
  (void)arg;
  char out[8];
  for (int i = 0; i < ROUNDS; i++) {
    if (s7_err(s7_sc(S7_CHANNEL_READ, right, 0, (uint64_t)out, 1, 0, 0))) {
      return (void *)1;
    }
    if (s7_err(s7_sc(S7_CHANNEL_WRITE, right, 0, (uint64_t) "p", 1, 0, 0))) {
      return (void *)2;
    }
  }
  return 0;
}

int main(void) {
  uint32_t ends[2] = {0, 0};
  uint64_t pair = s7_sc(S7_CHANNEL_CREATE, 0, (uint64_t)ends, 0, 0, 0, 0);
  if (s7_err(pair) || ends[0] == 0 || ends[1] == 0) {
    printf("SMP7 channel FAIL create\n");
    return 1;
  }
  left = ends[0];
  right = ends[1];
  pthread_t thread;
  if (pthread_create(&thread, 0, pong, 0) != 0) {
    printf("SMP7 channel FAIL thread\n");
    return 1;
  }
  char out[8];
  int ok = 1;
  for (int i = 0; i < ROUNDS; i++) {
    if (s7_err(s7_sc(S7_CHANNEL_WRITE, left, 0, (uint64_t) "p", 1, 0, 0)) ||
        s7_err(s7_sc(S7_CHANNEL_READ, left, 0, (uint64_t)out, 1, 0, 0))) {
      ok = 0;
      break;
    }
  }
  pthread_join(thread, 0);
  printf("SMP7 channel %s rounds=%d\n", ok ? "PASS" : "FAIL", ROUNDS);
  return ok ? 0 : 1;
}
