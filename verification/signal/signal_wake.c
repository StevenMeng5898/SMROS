/* Explicit-state model of SignalWait / SignalSuspend wakeup.
 *
 * This file does not compile the kernel. Correspondence is the step labels:
 *   W1  linux_task.rs prepare_signal_wait                    peek pending
 *   W2  linux_task_logic_shared.rs install_signal_wait       install wait
 *   W3  linux_task_logic_shared.rs block                     Linux-task block
 *   W4  scheduler.rs block_thread                            sched block / Raced
 *   S1  syscall.rs queue / complete_process_signal_wait      post signal
 *   S2  linux_task.rs wake_blocked                           wake Linux task
 *   S3  scheduler.rs wake_thread                             Ready or wake_pending
 *   T1  linux_task.rs on_timer_tick expire_one_signal_wait   timeout
 *
 * Variants:
 *   CURRENT  split W1 from W2/W3 (window B)
 *   TIMER    T1 discards the outcome if W4 has not run (window C on timer)
 *   MUTANT_A S3 does not post wake_pending (window A)
 *   MUTANT_C S2 rolls back the Linux wake if the scheduler is not blocked
 *   FIXED    W1+W2+W3 atomic; W4 honors the token; T1 keeps the outcome
 */

#ifdef CBMC
void __CPROVER_assert(_Bool, const char *);
unsigned __VERIFIER_nondet_uint(void);
#else
#include <assert.h>
#include <stdio.h>
static unsigned __VERIFIER_nondet_uint(void) { return 0; }
#define __CPROVER_assert(cond, msg) assert(cond)
#endif

static int pending;
static int checked;
static int wait_on;
static int linux_blocked;
static int sched_blocked;
static int wake_pending;
static int complete;
static int discarded;

static void reset(void)
{
    pending = 0;
    checked = 0;
    wait_on = 0;
    linux_blocked = 0;
    sched_blocked = 0;
    wake_pending = 0;
    complete = 0;
    discarded = 0;
}

static int lost_wakeup(void)
{
    if (discarded) {
        return 1;
    }
    if (sched_blocked && complete) {
        return 1;
    }
    return sched_blocked && pending && !complete && !wake_pending;
}

/* W1+W2+W3 FIXED: one with_runtime. CURRENT splits W1 from W2/W3. */
static void waiter_prepare(void)
{
    if (wait_on || linux_blocked || complete || checked) {
        return;
    }
    if (pending) {
        complete = 1;
        return;
    }
#ifdef CURRENT
    checked = 1;
#else
    wait_on = 1;
    linux_blocked = 1;
#endif
}

#ifdef CURRENT
static void waiter_install_block(void)
{
    if (!checked || wait_on || complete) {
        return;
    }
    wait_on = 1;
    linux_blocked = 1;
}
#endif

/* W4 scheduler.rs:965 block_thread */
static void waiter_block(void)
{
    if (!wait_on || sched_blocked) {
        return;
    }
    if (wake_pending) {
        wake_pending = 0;
        wait_on = 0;
        return;
    }
    sched_blocked = 1;
}

/* S1+S2+S3 */
static void sender_wake(void)
{
    pending = 1;
    if (!wait_on) {
        return;
    }
#ifdef MUTANT_C
    /* Window C: roll back if the scheduler thread is not blocked yet. */
    if (!sched_blocked) {
        return;
    }
    complete = 1;
    linux_blocked = 0;
    sched_blocked = 0;
    return;
#endif
#ifdef MUTANT_A
    /* Window A: complete the wait, but only wake if already blocked. No token. */
    complete = 1;
    if (linux_blocked) {
        linux_blocked = 0;
    }
    if (sched_blocked) {
        sched_blocked = 0;
        wait_on = 0;
    }
    return;
#endif
    if (linux_blocked) {
        linux_blocked = 0;
        complete = 1;
    }
    if (sched_blocked) {
        sched_blocked = 0;
        wait_on = 0;
    } else {
        wake_pending = 1;
    }
}

/* T1 linux_task.rs on_timer_tick */
static void timer_expire(void)
{
    if (!wait_on || complete) {
        return;
    }
    complete = 1;
#ifdef TIMER
    if (!sched_blocked) {
        discarded = 1;
        complete = 0;
    }
#endif
    if (linux_blocked) {
        linux_blocked = 0;
    }
#ifndef MUTANT_A
    if (sched_blocked) {
        sched_blocked = 0;
        wait_on = 0;
    } else {
        wake_pending = 1;
    }
#else
    if (sched_blocked) {
        sched_blocked = 0;
        wait_on = 0;
    }
#endif
}

void cbmc_signal_wake(void)
{
    unsigned steps;
    unsigned i;
    reset();
    steps = 5;
    for (i = 0; i < steps; i++) {
        unsigned who = __VERIFIER_nondet_uint() % 5u;
        if (who == 0) {
            waiter_prepare();
        } else if (who == 1) {
#ifdef CURRENT
            waiter_install_block();
#else
            waiter_block();
#endif
        } else if (who == 2) {
            waiter_block();
        } else if (who == 3) {
            sender_wake();
        } else {
            timer_expire();
        }
        __CPROVER_assert(!lost_wakeup(), "no lost signal wakeup");
    }
}

#ifndef CBMC
int main(void)
{
    cbmc_signal_wake();
    return 0;
}
#endif
