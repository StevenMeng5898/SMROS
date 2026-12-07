// N-6 skt gate: glibc dynamic pthread pipe smoke. Stage markers show how far
// the kernel got before any panic; "PIPESMOKE ok" only if every stage passed.
//  P1 nonblocking pipe write+read (compat table + el0 handle resolve)
//  P2 blocking read on an empty pipe in thread B, writer thread A wakes it
//     (park_read_waiter -> block_thread -> schedule; take_queued_waiter -> wake)
//  P3 close with a parked reader (close_and_take_waiters -> wake)
//  P4 4 threads x 200 pipe ping-pong rounds (SMP contention on the kobj lock)
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int p[2], q[2], ready[2];
static void msg(const char *s) {
  size_t n = strlen(s);
  if (write(1, s, n) != (ssize_t)n) {
    _exit(1);
  }
}

static int wait_ready(void) {
  char mark = 0;
  return read(ready[0], &mark, 1) == 1 && mark == 'r';
}

static int signal_ready(void) {
  char mark = 'r';
  return write(ready[1], &mark, 1) == 1;
}

static void yield_for_block(void) {
  for (int i = 0; i < 64; i++) {
    sched_yield();
  }
}

static void *reader(void *arg) {
  if (!signal_ready()) {
    *(ssize_t *)arg = -2;
    return 0;
  }
  char c = 0;
  ssize_t n = read(p[0], &c, 1);  // blocks: pipe empty
  *(ssize_t *)arg = (n == 1 && c == 'w') ? 1 : -1;
  return 0;
}
static void *eof_reader(void *arg) {
  if (!signal_ready()) {
    *(ssize_t *)arg = -2;
    return 0;
  }
  char c;
  *(ssize_t *)arg = read(q[0], &c, 1);  // blocks until writer closes -> 0
  return 0;
}
struct pp { int in, out, rounds, ok; };
static void *pinger(void *a) {
  struct pp *x = a; char c = 'x';
  for (int i = 0; i < x->rounds; i++) {
    if (write(x->out, &c, 1) != 1) return 0;
    if (read(x->in, &c, 1) != 1) return 0;
    x->ok++;
  }
  return 0;
}
static void *ponger(void *a) {
  struct pp *x = a; char c;
  for (int i = 0; i < x->rounds; i++) {
    if (read(x->in, &c, 1) != 1) return 0;
    if (write(x->out, &c, 1) != 1) return 0;
    x->ok++;
  }
  return 0;
}

int main(void) {
  msg("PIPESMOKE start\n");
  if (pipe(p) != 0 || pipe(ready) != 0) { msg("PIPESMOKE pipe failed\n"); return 2; }
  char c = 'a';
  msg("PIPESMOKE P1 begin\n");
  if (write(p[1], &c, 1) != 1) { msg("PIPESMOKE P1 write failed\n"); return 3; }
  c = 0;
  if (read(p[0], &c, 1) != 1 || c != 'a') { msg("PIPESMOKE P1 read failed\n"); return 4; }
  msg("PIPESMOKE P1 ok\n");

  msg("PIPESMOKE P2 begin\n");
  pthread_t tr; ssize_t res = 0;
  if (pthread_create(&tr, 0, reader, &res) != 0) {
    msg("PIPESMOKE P2 create failed\n");
    return 6;
  }
  if (!wait_ready()) { msg("PIPESMOKE P2 ready failed\n"); return 6; }
  yield_for_block();
  c = 'w';
  if (write(p[1], &c, 1) != 1) { msg("PIPESMOKE P2 write failed\n"); return 6; }
  pthread_join(tr, 0);
  if (res != 1) { msg("PIPESMOKE FAIL P2\n"); return 6; }
  msg("PIPESMOKE P2 ok\n");

  msg("PIPESMOKE P3 begin\n");
  if (pipe(q) != 0) { msg("PIPESMOKE P3 pipe failed\n"); return 5; }
  ssize_t eres = 99;
  if (pthread_create(&tr, 0, eof_reader, &eres) != 0) {
    msg("PIPESMOKE P3 create failed\n");
    return 7;
  }
  if (!wait_ready()) { msg("PIPESMOKE P3 ready failed\n"); return 7; }
  yield_for_block();
  close(q[1]);
  pthread_join(tr, 0);
  if (eres != 0) { msg("PIPESMOKE FAIL P3\n"); return 7; }
  msg("PIPESMOKE P3 ok\n");

  msg("PIPESMOKE P4 begin\n");
  enum { PAIRS = 2, ROUNDS = 200 };
  int a2b[PAIRS][2], b2a[PAIRS][2];
  struct pp ping[PAIRS], pong[PAIRS];
  pthread_t th[PAIRS * 2];
  for (int i = 0; i < PAIRS; i++) {
    if (pipe(a2b[i]) != 0 || pipe(b2a[i]) != 0) { msg("PIPESMOKE P4 pipe failed\n"); return 8; }
    ping[i] = (struct pp){b2a[i][0], a2b[i][1], ROUNDS, 0};
    pong[i] = (struct pp){a2b[i][0], b2a[i][1], ROUNDS, 0};
    if (pthread_create(&th[2 * i], 0, pinger, &ping[i]) != 0
        || pthread_create(&th[2 * i + 1], 0, ponger, &pong[i]) != 0) {
      msg("PIPESMOKE P4 create failed\n");
      return 8;
    }
  }
  int total = 0;
  for (int i = 0; i < PAIRS * 2; i++) pthread_join(th[i], 0);
  for (int i = 0; i < PAIRS; i++) total += ping[i].ok + pong[i].ok;
  printf("PIPESMOKE P4 rounds_ok=%d expect=%d\n", total, PAIRS * ROUNDS * 2);
  fflush(stdout);
  if (total != PAIRS * ROUNDS * 2) { msg("PIPESMOKE FAIL P4\n"); return 8; }
  msg("PIPESMOKE ok\n");
  return 0;
}
