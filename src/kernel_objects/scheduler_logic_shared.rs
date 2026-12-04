#[allow(unused_macros)]
macro_rules! smros_sched_policy_from_match_flags_body {
    (
        $rr_match:expr,
        $round_robin_match:expr,
        $edf_match:expr,
        $credit_match:expr,
        $fair_match:expr,
        $rr_policy:expr,
        $edf_policy:expr,
        $credit_policy:expr,
        $fair_policy:expr
    ) => {{
        if $rr_match || $round_robin_match {
            Some($rr_policy)
        } else if $edf_match {
            Some($edf_policy)
        } else if $credit_match {
            Some($credit_policy)
        } else if $fair_match {
            Some($fair_policy)
        } else {
            None
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_pick_allowed_body {
    ($ready:expr, $on_cpu:expr, $affinity_ok:expr, $is_local_current:expr) => {{
        $ready && !$on_cpu && $affinity_ok && !$is_local_current
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_task_allowed_on_cpu_body {
    ($has_affinity:expr, $affinity:expr, $has_cpu_filter:expr, $cpu_id:expr) => {{
        !$has_cpu_filter || !$has_affinity || $affinity == $cpu_id
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_priority_better_body {
    ($candidate_priority:expr, $best_present:expr, $best_priority:expr) => {{
        !$best_present || $candidate_priority > $best_priority
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_priority_should_preempt_body {
    ($current_priority:expr, $best_ready_present:expr, $best_ready_priority:expr) => {{
        $best_ready_present && $best_ready_priority > $current_priority
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_edf_better_body {
    ($candidate_deadline:expr, $best_present:expr, $best_deadline:expr) => {{
        !$best_present || $candidate_deadline < $best_deadline
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_credit_better_body {
    ($candidate_credit:expr, $best_present:expr, $best_credit:expr) => {{
        !$best_present || $candidate_credit > $best_credit
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_fair_better_body {
    (
        $candidate_ticks:expr,
        $candidate_weight:expr,
        $best_present:expr,
        $best_ticks:expr,
        $best_weight:expr
    ) => {{
        let candidate_weight = if $candidate_weight == 0 {
            1u128
        } else {
            $candidate_weight as u128
        };
        let best_weight = if $best_weight == 0 {
            1u128
        } else {
            $best_weight as u128
        };
        let candidate_score = match ($candidate_ticks as u128).checked_mul(best_weight) {
            Some(score) => score,
            None => u128::MAX,
        };
        let best_score = match ($best_ticks as u128).checked_mul(candidate_weight) {
            Some(score) => score,
            None => u128::MAX,
        };
        !$best_present || candidate_score < best_score
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_time_slice_after_tick_body {
    ($time_slice:expr) => {{
        if $time_slice > 0 {
            $time_slice - 1
        } else {
            0
        }
    }};
}

/// Apply every hardware tick that passed since the previous scheduler IRQ.
/// A late interrupt must not charge only one slice while `sched status`
/// keeps a tick count that stopped advancing.
macro_rules! smros_sched_time_slice_after_elapsed_body {
    ($time_slice:expr, $elapsed:expr) => {{
        let elapsed = $elapsed;
        if elapsed == 0 || $time_slice == 0 {
            $time_slice
        } else if elapsed >= u64::from($time_slice) {
            0
        } else {
            $time_slice - elapsed as u32
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_credit_after_tick_body {
    ($credit:expr) => {{
        if $credit > 0 {
            $credit - 1
        } else {
            $credit
        }
    }};
}

macro_rules! smros_sched_credit_after_elapsed_body {
    ($credit:expr, $elapsed:expr) => {{
        let elapsed = $elapsed;
        if $credit <= 0 || elapsed == 0 {
            $credit
        } else if elapsed >= $credit as u64 {
            0
        } else {
            $credit - elapsed as i32
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_deadline_due_body {
    ($time_slice:expr, $tick_count:expr, $deadline_tick:expr) => {{
        $time_slice == 0 || $tick_count >= $deadline_tick
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_advance_deadline_body {
    ($deadline_tick:expr, $tick_count:expr, $period_ticks:expr) => {{
        let period = if $period_ticks == 0 { 1 } else { $period_ticks };
        let base = if $deadline_tick > $tick_count {
            $deadline_tick
        } else {
            $tick_count
        };
        base.saturating_add(period as u64)
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_refill_credit_body {
    ($credit_cap:expr, $weight:expr, $default_credit:expr, $max_credit_weight:expr) => {{
        let refill = if $weight > $max_credit_weight {
            i32::MAX
        } else {
            let default_credit = if $default_credit > 0 {
                $default_credit as u128
            } else {
                1u128
            };
            let refill = ($weight as u128) * default_credit;
            if refill > i32::MAX as u128 {
                i32::MAX
            } else {
                refill as i32
            }
        };
        if $credit_cap >= refill && $credit_cap >= 1 {
            $credit_cap
        } else if refill >= 1 {
            refill
        } else {
            1
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_should_preempt_body {
    (
        $policy:expr,
        $rr_policy:expr,
        $edf_policy:expr,
        $credit_policy:expr,
        $fair_policy:expr,
        $time_slice:expr,
        $active_threads:expr,
        $deadline_tick:expr,
        $tick_count:expr,
        $credit:expr
    ) => {{
        if $active_threads <= 1 {
            false
        } else if $policy == $rr_policy {
            $time_slice == 0
        } else if $policy == $edf_policy {
            $time_slice == 0 || $deadline_tick <= $tick_count
        } else if $policy == $credit_policy {
            $time_slice == 0 || $credit <= 0
        } else if $policy == $fair_policy {
            $time_slice == 0
        } else {
            false
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_wake_transition_body {
    ($state:expr, $blocked:expr, $ready:expr) => {{
        if $state == $blocked {
            Some($ready)
        } else {
            None
        }
    }};
}

/// PR-A3/A3-fix model W4 (`verification/signal/signal_wake.c` waiter_block).
/// Returns `(next_state, next_token, code)`: 0 Failed, 1 Blocked, 2 Raced.
/// Token consumption is part of the step so host tests fail if the token is
/// deleted from the macro.
#[allow(unused_macros)]
macro_rules! smros_sched_block_step {
    ($state:expr, $token:expr, $blocked:expr, $runnable:expr) => {{
        if $token {
            ($state, false, 2u8)
        } else if $runnable {
            ($blocked, false, 1u8)
        } else {
            ($state, $token, 0u8)
        }
    }};
}

/// PR-A3/A3-fix model S3 (`verification/signal/signal_wake.c` sender_wake).
/// Returns `(next_state, next_token, code)`: 0 Failed/Refused, 1 Woke, 2 Posted.
/// `$post_token` is false for self-cancel so a Running waiter never leaves a
/// token for a later unrelated wait.
#[allow(unused_macros)]
macro_rules! smros_sched_wake_step {
    ($state:expr, $token:expr, $ready:expr, $is_blocked:expr, $runnable:expr, $post_token:expr) => {{
        if $is_blocked {
            ($ready, false, 1u8)
        } else if $runnable && $post_token {
            ($state, true, 2u8)
        } else {
            ($state, $token, 0u8)
        }
    }};
}

pub fn sched_block_core<S: Copy>(
    state: S,
    token: bool,
    blocked: S,
    runnable: bool,
) -> (S, bool, u8) {
    smros_sched_block_step!(state, token, blocked, runnable)
}

pub fn sched_wake_core<S: Copy>(
    state: S,
    token: bool,
    ready: S,
    is_blocked: bool,
    runnable: bool,
    post_token: bool,
) -> (S, bool, u8) {
    smros_sched_wake_step!(state, token, ready, is_blocked, runnable, post_token)
}

/// I1: a completed wait is never left TCB-blocked without a token.
#[allow(unused_macros)]
macro_rules! smros_signal_i1_holds_body {
    ($sched_blocked:expr, $token:expr, $complete:expr) => {{
        !($sched_blocked && $complete && !$token)
    }};
}

/// I2: TCB Blocked implies Linux Blocked, a token, a live wait, or a decided
/// wait; Linux Blocked implies a wait is still installed unless complete.
#[allow(unused_macros)]
macro_rules! smros_signal_i2_holds_body {
    ($sched_blocked:expr, $linux_blocked:expr, $token:expr, $wait_on:expr, $complete:expr) => {{
        !($sched_blocked && !$linux_blocked && !$token && !$complete && !$wait_on)
            && !($linux_blocked && !$wait_on && !$complete)
    }};
}

#[allow(dead_code)]
pub fn signal_i1_holds(sched_blocked: bool, token: bool, complete: bool) -> bool {
    smros_signal_i1_holds_body!(sched_blocked, token, complete)
}

#[allow(dead_code)]
pub fn signal_i2_holds(
    sched_blocked: bool,
    linux_blocked: bool,
    token: bool,
    wait_on: bool,
    complete: bool,
) -> bool {
    smros_signal_i2_holds_body!(sched_blocked, linux_blocked, token, wait_on, complete)
}

#[allow(unused_macros)]
macro_rules! smros_sched_publish_transition_body {
    ($state:expr, $suspended:expr, $blocked:expr, $ready:expr) => {{
        if $suspended && $state == $blocked {
            Some($ready)
        } else {
            None
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_sched_terminate_transition_body {
    ($id:expr, $current:expr, $state:expr, $active:expr, $empty:expr, $terminated:expr) => {{
        if $id == 0usize || $state == $empty || $state == $terminated || $active <= 1usize {
            None
        } else {
            Some(($id == $current, $active - 1usize))
        }
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchedulerSlotReuse {
    Unavailable,
    ResetOnly,
    DeallocateAndReuse,
}

pub(crate) fn scheduler_retired_slot_reuse_action(
    is_terminated: bool,
    slot: usize,
    current_thread: usize,
    retired_thread: Option<usize>,
    has_stack_pointer: bool,
    has_stack_size: bool,
) -> SchedulerSlotReuse {
    if !is_terminated
        || slot == 0
        || slot == current_thread
        || retired_thread != Some(slot)
        || has_stack_pointer != has_stack_size
    {
        SchedulerSlotReuse::Unavailable
    } else if has_stack_pointer {
        SchedulerSlotReuse::DeallocateAndReuse
    } else {
        SchedulerSlotReuse::ResetOnly
    }
}

const DEFERRED_RETIREMENT_CAPACITY: usize = 1024;

pub(crate) struct DeferredThreadRetirements<const CPU_COUNT: usize> {
    retired_by_cpu:
        [[core::sync::atomic::AtomicUsize; DEFERRED_RETIREMENT_CAPACITY]; CPU_COUNT],
}

impl<const CPU_COUNT: usize> DeferredThreadRetirements<CPU_COUNT> {
    const EMPTY: usize = usize::MAX;
    const RECLAIMABLE_BIT: usize = 1usize << (usize::BITS - 1);

    pub(crate) const fn new() -> Self {
        Self {
            retired_by_cpu: [const {
                [const { core::sync::atomic::AtomicUsize::new(Self::EMPTY) };
                    DEFERRED_RETIREMENT_CAPACITY]
            }; CPU_COUNT],
        }
    }

    pub(crate) fn record_before_switch(&self, cpu_id: usize, thread: usize) -> bool {
        if cpu_id >= CPU_COUNT || thread == 0 || thread & Self::RECLAIMABLE_BIT != 0 {
            return false;
        }
        self.retired_by_cpu[cpu_id].iter().any(|slot| {
            slot.compare_exchange(
                Self::EMPTY,
                thread,
                core::sync::atomic::Ordering::Release,
                core::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
        })
    }

    pub(crate) fn confirm_after_switch(&self, cpu_id: usize, current_thread: usize) -> bool {
        let Some(retirements) = self.retired_by_cpu.get(cpu_id) else {
            return false;
        };
        retirements.iter().any(|slot| {
            let pending = slot.load(core::sync::atomic::Ordering::Acquire);
            if pending == Self::EMPTY
                || pending & Self::RECLAIMABLE_BIT != 0
                || pending == current_thread
            {
                return false;
            }
            slot.compare_exchange(
                pending,
                pending | Self::RECLAIMABLE_BIT,
                core::sync::atomic::Ordering::AcqRel,
                core::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
        })
    }

    pub(crate) fn take_reclaimable(&self, cpu_id: usize) -> Option<usize> {
        let retirements = self.retired_by_cpu.get(cpu_id)?;
        retirements.iter().find_map(|slot| {
            let reclaimable = slot.load(core::sync::atomic::Ordering::Acquire);
            if reclaimable == Self::EMPTY || reclaimable & Self::RECLAIMABLE_BIT == 0 {
                return None;
            }
            slot.compare_exchange(
                reclaimable,
                Self::EMPTY,
                core::sync::atomic::Ordering::AcqRel,
                core::sync::atomic::Ordering::Acquire,
            )
            .ok()
            .map(|encoded| encoded & !Self::RECLAIMABLE_BIT)
        })
    }

}
