#define _GNU_SOURCE
#include <pthread.h>
#include <stdio.h>

enum { ROUNDS = 100 };

static void *worker(void *arg) { return arg; }

int main(void) {
  int ok = 1;
  for (int i = 0; i < ROUNDS; i++) {
    pthread_t thread;
    if (pthread_create(&thread, 0, worker, (void *)1) != 0) {
      ok = 0;
      break;
    }
    void *result = 0;
    if (pthread_join(thread, &result) != 0 || result != (void *)1) {
      ok = 0;
      break;
    }
  }
  printf("SMP7 churn %s rounds=%d\n", ok ? "PASS" : "FAIL", ROUNDS);
  return ok ? 0 : 1;
}
