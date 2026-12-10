#define _GNU_SOURCE
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <unistd.h>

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
  long online_cpus = sysconf(_SC_NPROCESSORS_ONLN);
  int online = online_cpus > 0 ? (int)online_cpus : 1;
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
  int ok = seen == 1 || seen == online;
  printf("SMP7 place %s cpus_mask=0x%x online=%d\n", ok ? "PASS" : "FAIL", mask, online);
  return ok ? 0 : 1;
}
