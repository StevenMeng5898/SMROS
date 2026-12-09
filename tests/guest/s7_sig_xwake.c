#define _GNU_SOURCE
#include <pthread.h>
#include <signal.h>
#include <stdio.h>

enum { ROUNDS = 100 };
static int got;

static void *waiter(void *arg) {
  (void)arg;
  sigset_t set;
  sigemptyset(&set);
  sigaddset(&set, SIGUSR1);
  for (int i = 0; i < ROUNDS; i++) {
    int sig = 0;
    if (sigwait(&set, &sig) != 0 || sig != SIGUSR1) {
      return (void *)1;
    }
    got++;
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
  for (int i = 0; i < ROUNDS; i++) {
    pthread_kill(thread, SIGUSR1);
  }
  void *result = 0;
  pthread_join(thread, &result);
  int ok = result == 0 && got == ROUNDS;
  printf("SMP7 signal %s got=%d\n", ok ? "PASS" : "FAIL", got);
  return ok ? 0 : 1;
}
