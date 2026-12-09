#define _GNU_SOURCE
#include "s7_svc.h"
#include <pthread.h>
#include <sched.h>
#include <stdio.h>

enum { ROUNDS = 200 };
static uint32_t left;
static uint32_t right;

static uint64_t retry(uint64_t n, uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3,
                      uint64_t a4, uint64_t a5) {
  uint64_t result = 0;
  for (int i = 0; i < 100000; i++) {
    result = s7_sc(n, a0, a1, a2, a3, a4, a5);
    if (!s7_err(result)) {
      return result;
    }
    sched_yield();
  }
  return result;
}

static void *pong(void *arg) {
  (void)arg;
  char out[8];
  char mark = 'p';
  for (int i = 0; i < ROUNDS; i++) {
    if (s7_err(retry(S7_CHANNEL_READ, right, 0, (uint64_t)out, 1, 0, 0))) {
      return (void *)1;
    }
    if (s7_err(retry(S7_CHANNEL_WRITE, right, 0, (uint64_t)&mark, 1, 0, 0))) {
      return (void *)2;
    }
  }
  return 0;
}

int main(void) {
  uint64_t pair = s7_sc(S7_CHANNEL_CREATE, 0, 0, 0, 0, 0, 0);
  if (s7_err(pair)) {
    printf("SMP7 channel FAIL create\n");
    return 1;
  }
  left = (uint32_t)(pair >> 32);
  right = (uint32_t)pair;
  if (left == 0 || right == 0) {
    printf("SMP7 channel FAIL create\n");
    return 1;
  }
  pthread_t thread;
  if (pthread_create(&thread, 0, pong, 0) != 0) {
    printf("SMP7 channel FAIL thread\n");
    return 1;
  }
  char out[8];
  char mark = 'p';
  int ok = 1;
  for (int i = 0; i < ROUNDS; i++) {
    if (s7_err(retry(S7_CHANNEL_WRITE, left, 0, (uint64_t)&mark, 1, 0, 0)) ||
        s7_err(retry(S7_CHANNEL_READ, left, 0, (uint64_t)out, 1, 0, 0))) {
      ok = 0;
      break;
    }
  }
  pthread_join(thread, 0);
  printf("SMP7 channel %s rounds=%d\n", ok ? "PASS" : "FAIL", ROUNDS);
  return ok ? 0 : 1;
}
