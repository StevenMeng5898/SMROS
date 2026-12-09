#define _GNU_SOURCE
#include <pthread.h>
#include <sched.h>
#include <stdio.h>

enum { THREADS = 16 };
static int mask;

static void *worker(void *arg) {
  (void)arg;
  int cpu = sched_getcpu();
  if (cpu >= 0 && cpu < 32) {
    __atomic_fetch_or(&mask, 1 << cpu, __ATOMIC_RELAXED);
  }
  return 0;
}

int main(void) {
  cpu_set_t allowed;
  CPU_ZERO(&allowed);
  int online = 1;
  if (sched_getaffinity(0, sizeof(allowed), &allowed) == 0) {
    online = CPU_COUNT(&allowed);
  }
  pthread_t threads[THREADS];
  for (int i = 0; i < THREADS; i++) {
    if (pthread_create(&threads[i], 0, worker, 0) != 0) {
      printf("SMP7 place FAIL create\n");
      return 1;
    }
  }
  for (int i = 0; i < THREADS; i++) {
    pthread_join(threads[i], 0);
  }
  int seen = __builtin_popcount((unsigned)mask);
  int ok = seen > 0 && (online <= 1 || seen > 1);
  printf("SMP7 place %s cpus_mask=0x%x online=%d\n", ok ? "PASS" : "FAIL", mask, online);
  return ok ? 0 : 1;
}
