/* Lock-granular SignalWait wakeup model (A3-fix C7).
 *
 * Correspondence (see README.md):
 *   W0  linux_task.rs prepare_signal_wait / with_task_and_process_signals
 *   W1  scheduler.rs block_thread (smros_sched_block_step)
 *   W1F linux_task.rs abort_current_signal_wait
 *   W1R linux_task.rs reblock_current_signal_wait
 *   S0  linux_task.rs route_process_signal  (FIXED: one CS; MUT_SPLIT_SENDER: split)
 *   S2  linux_task.rs wake_blocked_outcome / wake_signal_waiter / commit_wake
 *   S3  scheduler.rs wake_or_post_token
 *   T1  linux_task.rs on_timer_tick
 *
 * Variants:
 *   CURRENT                   split W0 from W1 (window B on the waiter)
 *   TIMER / MUT_TIMER_DISCARD T1 discards if W1 has not run
 *   MUTANT_A / MUT_NO_TOKEN   S3 does not post wake_pending
 *   MUTANT_C / MUT_ROLLBACK   S2 rolls back if sched is not blocked
 *   MUT_PRECHECK              unlocked Blocked pre-check (window A)
 *   MUT_FAILED_NO_WAKE        W1F cancels wait without restoring runnable
 *   MUT_SPLIT_SENDER          S0 find / queue / complete are separate CSs
 *   MUT_REQUIRE_BLOCKED       S0/T1 ignore a waiter whose Linux task is Runnable
 *   FIXED                     nested prepare; nested route; token; wake without Linux Blocked
 *
 * Properties: P1 no lost wakeup, P2 runtime/TCB agree, P3 no EAGAIN with
 * wait still installed, P4 no leftover token after the wait ends, P5
 * signal conservation.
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

#if defined(MUTANT_A) && !defined(MUT_NO_TOKEN)
#define MUT_NO_TOKEN
#endif
#if defined(MUTANT_C) && !defined(MUT_ROLLBACK)
#define MUT_ROLLBACK
#endif
#if defined(TIMER) && !defined(MUT_TIMER_DISCARD)
#define MUT_TIMER_DISCARD
#endif

static int pending;
static int checked;
static int wait_on;
static int linux_blocked;
static int sched_blocked;
static int wake_pending;
static int complete;
static int discarded;
static int returned_eagain;
static int sender_found;
static int sender_saw_wait;
static int sender_queued;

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
    returned_eagain = 0;
    sender_found = 0;
    sender_saw_wait = 0;
    sender_queued = 0;
}

static int p1_lost_wakeup(void)
{
    if (discarded) {
        return 1;
    }
    if (sched_blocked && pending && !complete && !wake_pending) {
        return 1;
    }
    if (sched_blocked && complete && !wake_pending) {
        return 1;
    }
    return 0;
}

static int p2_runtime_tcb(void)
{
    if (sched_blocked && !linux_blocked && !wake_pending && !complete && !wait_on) {
        return 1;
    }
    if (linux_blocked && !wait_on && !complete) {
        return 1;
    }
    return 0;
}

static int p3_eagain_with_wait(void)
{
    return returned_eagain && wait_on && !complete;
}

static int p4_leftover_token(void)
{
    return complete && !sched_blocked && !wait_on && wake_pending;
}

static int p5_signal_conservation(void)
{
    return discarded && pending;
}

/* W0 */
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

/* W1 */
static void waiter_block(void)
{
    if (!wait_on || sched_blocked) {
        return;
    }
    if (wake_pending) {
        wake_pending = 0;
        wait_on = 0;
        linux_blocked = 0;
        return;
    }
    sched_blocked = 1;
}

#if defined(MUT_FAILED_NO_WAKE) || defined(MUT_SPLIT_SENDER)
/* W1F */
static void waiter_failed(void)
{
    if (!wait_on || sched_blocked || complete) {
        return;
    }
#ifdef MUT_FAILED_NO_WAKE
    wait_on = 0;
    returned_eagain = 1;
#else
    wait_on = 0;
    linux_blocked = 0;
    wake_pending = 0;
    returned_eagain = 1;
#endif
}
#endif

static void sender_complete_locked(void)
{
    if (!wait_on) {
        pending = 1;
        sender_queued = 1;
        return;
    }
#ifdef MUT_PRECHECK
    if (!sched_blocked) {
        pending = 1;
        sender_queued = 1;
        return;
    }
#endif
#ifdef MUT_REQUIRE_BLOCKED
    if (!linux_blocked) {
        pending = 1;
        sender_queued = 1;
        return;
    }
#endif
#ifdef MUT_ROLLBACK
    pending = 1;
    sender_queued = 1;
    if (!sched_blocked) {
        return;
    }
    complete = 1;
    linux_blocked = 0;
    sched_blocked = 0;
    wait_on = 0;
    return;
#endif
    complete = 1;
    linux_blocked = 0;
    if (sched_blocked) {
        sched_blocked = 0;
        wait_on = 0;
    } else {
#ifndef MUT_NO_TOKEN
        wake_pending = 1;
#endif
    }
}

#ifdef MUT_SPLIT_SENDER
static void sender_find(void)
{
    if (sender_found) {
        return;
    }
    sender_found = 1;
    sender_saw_wait = wait_on;
}

static void sender_queue(void)
{
    if (!sender_found || sender_queued) {
        return;
    }
    pending = 1;
    sender_queued = 1;
}

static void sender_complete(void)
{
    if (!sender_queued || complete) {
        return;
    }
    if (!sender_saw_wait) {
        return;
    }
    sender_complete_locked();
}
#else
static void sender_wake(void)
{
    sender_complete_locked();
}
#endif

/* Spurious Linux commit_wake that does not complete the wait. */
static void spurious_linux_wake(void)
{
    if (linux_blocked && wait_on && !complete) {
        linux_blocked = 0;
    }
}

/* W1R */
static void waiter_reblock(void)
{
    if (!wait_on || complete || linux_blocked) {
        return;
    }
#ifndef MUT_REQUIRE_BLOCKED
    linux_blocked = 1;
#endif
}

/* T1 */
static void timer_expire(void)
{
    if (!wait_on || complete) {
        return;
    }
#ifdef MUT_REQUIRE_BLOCKED
    if (!linux_blocked) {
        discarded = 1;
        return;
    }
#endif
    complete = 1;
#ifdef MUT_TIMER_DISCARD
    if (!sched_blocked) {
        discarded = 1;
        complete = 0;
        return;
    }
#endif
    linux_blocked = 0;
#ifndef MUT_NO_TOKEN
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

static void check_properties(void)
{
    __CPROVER_assert(!p1_lost_wakeup(), "P1 no lost wakeup");
    __CPROVER_assert(!p2_runtime_tcb(), "P2 runtime and TCB agree");
    __CPROVER_assert(!p3_eagain_with_wait(), "P3 no EAGAIN with wait installed");
    __CPROVER_assert(!p4_leftover_token(), "P4 no leftover token");
    __CPROVER_assert(!p5_signal_conservation(), "P5 signal conservation");
}

void cbmc_signal_wake(void)
{
    unsigned i;
    reset();
    for (i = 0; i < 6; i++) {
#ifdef MUT_SPLIT_SENDER
        unsigned who = __VERIFIER_nondet_uint() % 6u;
        if (who == 0) {
            waiter_prepare();
        } else if (who == 1) {
            waiter_block();
        } else if (who == 2) {
            waiter_failed();
        } else if (who == 3) {
            sender_find();
        } else if (who == 4) {
            sender_queue();
        } else {
            sender_complete();
        }
#elif defined(MUT_FAILED_NO_WAKE)
        unsigned who = __VERIFIER_nondet_uint() % 4u;
        if (who == 0) {
            waiter_prepare();
        } else if (who == 1) {
            waiter_block();
        } else if (who == 2) {
            waiter_failed();
        } else {
            sender_wake();
        }
#else
        unsigned who = __VERIFIER_nondet_uint() % 7u;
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
        } else if (who == 4) {
            timer_expire();
        } else if (who == 5) {
            spurious_linux_wake();
        } else {
            waiter_reblock();
        }
#endif
        check_properties();
    }
}

#ifndef CBMC
int main(void)
{
    cbmc_signal_wake();
    return 0;
}
#endif
