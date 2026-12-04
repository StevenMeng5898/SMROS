/* 2-CPU on_cpu handoff model for PR-A8 4c.
 *
 * SMP2_FIXED: pick skips on_cpu, save clears it. P1 and P6 hold.
 * SMP2_NO_ONCPU: pick ignores on_cpu. P6 fails.
 * SMP2_PRECHECK: wake dropped if not blocked. P1 fails.
 */
#ifdef CBMC
void __CPROVER_assert(_Bool, const char *);
unsigned __VERIFIER_nondet_uint(void);
#else
#include <assert.h>
static unsigned __VERIFIER_nondet_uint(void) { return 0; }
#define __CPROVER_assert(cond, msg) assert(cond)
#endif

static int current0;
static int current1;
static int on_cpu;
static int ready;
static int blocked;
static int token;
static int woke;
static int did_block;

static void reset(void)
{
    current0 = 1;
    current1 = 0;
    on_cpu = 1;
    ready = 0;
    blocked = 0;
    token = 0;
    woke = 0;
    did_block = 0;
}

static int p6_double_run(void)
{
    return current0 && current1;
}

static int p1_lost_wakeup(void)
{
    return woke && blocked && !token;
}

static int pick_ok(void)
{
#ifdef SMP2_NO_ONCPU
    return ready && !current1;
#else
    return ready && !on_cpu && !current1;
#endif
}

static void pick_cpu1(void)
{
    if (!pick_ok()) {
        return;
    }
    current1 = 1;
    on_cpu = 1;
    ready = 0;
}

static void requeue_cpu0(void)
{
    if (!current0) {
        return;
    }
    ready = 1;
}

static void save_cpu0(void)
{
    if (!current0) {
        return;
    }
    current0 = 0;
    on_cpu = 0;
    if (!blocked) {
        ready = 1;
    }
}

static void block_cpu0(void)
{
    if (!current0 || did_block) {
        return;
    }
    did_block = 1;
    if (token) {
        token = 0;
        return;
    }
    blocked = 1;
    current0 = 0;
    ready = 0;
}

static void wake(void)
{
    woke = 1;
#ifdef SMP2_PRECHECK
    if (!blocked) {
        return;
    }
#endif
    if (blocked) {
        blocked = 0;
        ready = 1;
    } else {
        token = 1;
    }
}

void cbmc_signal_wake_smp2(void)
{
    unsigned i;
    reset();
    for (i = 0; i < 5; i++) {
        unsigned who = __VERIFIER_nondet_uint() % 5u;
        if (who == 0) {
            pick_cpu1();
        } else if (who == 1) {
            save_cpu0();
        } else if (who == 2) {
            requeue_cpu0();
        } else if (who == 3) {
            block_cpu0();
        } else {
            wake();
        }
        __CPROVER_assert(!p6_double_run(), "P6 same thread not on two CPUs");
        __CPROVER_assert(!p1_lost_wakeup(), "P1 no lost wakeup");
    }
}

#ifndef CBMC
int main(void)
{
    cbmc_signal_wake_smp2();
    return 0;
}
#endif
