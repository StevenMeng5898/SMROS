#define _GNU_SOURCE
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <sys/mman.h>
#include <errno.h>
#include <unistd.h>

static sigjmp_buf jump;
static volatile int saw_fault;

static void on_segv(int sig) {
  (void)sig;
  saw_fault = 1;
  siglongjmp(jump, 1);
}

int main(void) {
  long page = sysconf(_SC_PAGESIZE);
  char *mem = mmap(0, (size_t)page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (mem == MAP_FAILED) {
    printf("SMP7 vmo FAIL map\n");
    return 1;
  }
  mem[0] = 1;
  if (munmap(mem, (size_t)page) != 0) {
    printf("SMP7 vmo FAIL unmap\n");
    return 1;
  }
  (void)mprotect(mem, (size_t)page, PROT_NONE);
  struct sigaction action = {.sa_handler = on_segv};
  sigaction(SIGSEGV, &action, 0);
  if (sigsetjmp(jump, 1) == 0) {
    mem[0] = 2;
    printf("SMP7 vmo FAIL still-mapped\n");
    return 1;
  }
  printf("SMP7 vmo %s fault=%d\n", saw_fault ? "PASS" : "FAIL", saw_fault);
  return saw_fault ? 0 : 1;
}
