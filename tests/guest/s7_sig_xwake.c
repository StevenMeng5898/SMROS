#define _GNU_SOURCE
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>

enum { ROUNDS = 100 };
static volatile int ready;
static volatile int got;

static void *waiter(void *arg) {
  (void)arg;
  sigset_t set;
  sigemptyset(&set);
  sigaddset(&set, SIGUSR1);
  for (int i = 0; i < ROUNDS; i++) {
    __atomic_store_n(&ready, 1, __ATOMIC_RELEASE);
    int sig = 0;
    if (sigwait(&set, &sig) != 0 || sig != SIGUSR1) {
      return (void *)1;
    }
    __atomic_fetch_add(&got, 1, __ATOMIC_RELEASE);
  }
  return 0;
}

int main(void) {
  sigset_t set;
  sigemptyset(&set);
  sigaddset(&set, SIGUSR1);
  pthread_sigmask(SIG_BLOCK, &set, 0);
  pthread_t thread;
  if (pthread_create(&thread, 0, waiter, 0) != 0) {
    printf("SMP7 signal FAIL create\n");
    return 1;
  }
  int ok = 1;
  for (int i = 0; i < ROUNDS; i++) {
    for (int spin = 0; spin < 100000 && !__atomic_load_n(&ready, __ATOMIC_ACQUIRE); spin++) {
      sched_yield();
    }
    if (!__atomic_load_n(&ready, __ATOMIC_ACQUIRE)) {
      ok = 0;
      break;
    }
    __atomic_store_n(&ready, 0, __ATOMIC_RELEASE);
    pthread_kill(thread, SIGUSR1);
    for (int spin = 0; spin < 100000 && __atomic_load_n(&got, __ATOMIC_ACQUIRE) == i; spin++) {
      sched_yield();
    }
    if (__atomic_load_n(&got, __ATOMIC_ACQUIRE) != i + 1) {
      ok = 0;
      pthread_cancel(thread);
      break;
    }
  }
  if (ok) {
    pthread_join(thread, 0);
  }
  printf("SMP7 signal %s got=%d\n", ok ? "PASS" : "FAIL", got);
  return ok ? 0 : 1;
}
