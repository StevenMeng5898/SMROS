use vstd::prelude::*;

#[allow(dead_code)]
mod vmo_runtime_shared {
    extern crate alloc;
    use alloc::vec::Vec;
    include!("../../../src/kernel_objects/vmo_logic_shared.rs");
}

verus! {

include!("../../../src/kernel_objects/object_logic_shared.rs");
include!("../../../src/kernel_objects/cap_logic_shared.rs");
include!("../../../src/kernel_objects/cap_arena_logic_shared.rs");
include!("../../../src/kernel_objects/fifo_logic_shared.rs");
include!("../../../src/kernel_objects/futex_logic_shared.rs");
include!("../../../src/kernel_objects/port_logic_shared.rs");
include!("../../../src/kernel_objects/socket_logic_shared.rs");
include!("../../../src/kernel_objects/log_logic_shared.rs");
include!("../../../src/kernel_objects/scheduler_logic_shared.rs");
include!("../../../src/kernel_objects/hypervisor_logic_shared.rs");
include!("../../../src/kernel_objects/campaign_watch_logic_shared.rs");
include!("../../../src/kernel_objects/kobj_lock_logic_shared.rs");

pub const PAGE_SIZE: usize = 4096;
pub const MAX_HANDLES_PER_PROCESS: usize = 1024;
pub const INVALID_HANDLE: u32 = 0xffff_ffff;
pub const MAX_CHANNEL_MSG_SIZE: usize = 65536;
pub const MAX_CHANNEL_MSG_HANDLES: usize = 64;
pub const CHANNEL_SIGNAL_READABLE: u32 = 1;
pub const CHANNEL_SIGNAL_WRITABLE: u32 = 2;
pub const CHANNEL_SIGNAL_PEER_CLOSED: u32 = 4;
pub const FIFO_MAX_ELEMS: usize = 64;
pub const FIFO_MAX_ELEM_SIZE: usize = 64;
pub const FIFO_BUFFER_SIZE: usize = FIFO_MAX_ELEMS * FIFO_MAX_ELEM_SIZE;
pub const FIFO_CREATE_OPTIONS_MASK: u32 = 0;
pub const FUTEX_ALIGN: usize = 4;
pub const SOCKET_SIZE: usize = 128 * 2048;
pub const SOCKET_DATAGRAM: u32 = 1;
pub const SOCKET_CREATE_MASK: u32 = SOCKET_DATAGRAM;
pub const SOCKET_PEEK: u32 = 1 << 3;
pub const SOCKET_READ_OPTIONS_MASK: u32 = SOCKET_PEEK;
pub const SOCKET_SHUTDOWN_WRITE: u32 = 1;
pub const SOCKET_SHUTDOWN_READ: u32 = 1 << 1;
pub const SOCKET_SHUTDOWN_MASK: u32 = SOCKET_SHUTDOWN_WRITE | SOCKET_SHUTDOWN_READ;
pub const SOCKET_SIGNAL_READ_THRESHOLD: u32 = 1 << 10;
pub const SOCKET_SIGNAL_WRITE_THRESHOLD: u32 = 1 << 11;
pub const PORT_PACKET_SIZE: usize = 48;
pub const PORT_CREATE_OPTIONS_MASK: u32 = 0;
pub const PORT_QUEUE_CAPACITY: usize = 32;
pub const WAIT_ASYNC_TIMESTAMP: u32 = 1 << 0;
pub const WAIT_ASYNC_BOOT_TIMESTAMP: u32 = 1 << 1;
pub const WAIT_ASYNC_EDGE: u32 = 1 << 2;
pub const WAIT_ASYNC_OPTIONS_MASK: u32 =
    WAIT_ASYNC_TIMESTAMP | WAIT_ASYNC_BOOT_TIMESTAMP | WAIT_ASYNC_EDGE;
pub const MAX_THREADS: usize = 16;
pub const THREAD_EMPTY: u8 = 0;
pub const THREAD_READY: u8 = 1;
pub const THREAD_RUNNING: u8 = 2;
pub const THREAD_BLOCKED: u8 = 3;
pub const THREAD_TERMINATED: u8 = 4;
pub const THREAD_ID_IDLE: usize = 0;
pub const RIGHT_DUPLICATE: u32 = 1 << 0;
pub const RIGHT_TRANSFER: u32 = 1 << 1;
pub const RIGHT_READ: u32 = 1 << 2;
pub const RIGHT_WRITE: u32 = 1 << 3;
pub const RIGHT_EXECUTE: u32 = 1 << 4;
pub const RIGHT_MAP: u32 = 1 << 5;
pub const RIGHT_GET_PROPERTY: u32 = 1 << 6;
pub const RIGHT_SET_PROPERTY: u32 = 1 << 7;
pub const RIGHT_ENUMERATE: u32 = 1 << 8;
pub const RIGHT_DESTROY: u32 = 1 << 9;
pub const RIGHT_SET_POLICY: u32 = 1 << 10;
pub const RIGHT_GET_POLICY: u32 = 1 << 11;
pub const RIGHT_SIGNAL: u32 = 1 << 12;
pub const RIGHT_SIGNAL_PEER: u32 = 1 << 13;
pub const RIGHT_WAIT: u32 = 1 << 14;
pub const RIGHT_INSPECT: u32 = 1 << 15;
pub const RIGHT_MANAGE_JOB: u32 = 1 << 16;
pub const RIGHT_MANAGE_PROCESS: u32 = 1 << 17;
pub const RIGHT_MANAGE_THREAD: u32 = 1 << 18;
pub const RIGHT_APPLY_PROFILE: u32 = 1 << 19;
pub const RIGHT_MANAGE_SOCKET: u32 = 1 << 20;
pub const RIGHT_OP_CHILDREN: u32 = 1 << 21;
pub const RIGHT_RESIZE: u32 = 1 << 22;
pub const RIGHT_ATTACH_VMO: u32 = 1 << 23;
pub const RIGHT_MANAGE_VMO: u32 = 1 << 24;
pub const RIGHT_SAME_RIGHTS: u32 = 0x8000_0000;
pub const RIGHTS_ALL: u32 = RIGHT_DUPLICATE
    | RIGHT_TRANSFER
    | RIGHT_READ
    | RIGHT_WRITE
    | RIGHT_EXECUTE
    | RIGHT_MAP
    | RIGHT_GET_PROPERTY
    | RIGHT_SET_PROPERTY
    | RIGHT_ENUMERATE
    | RIGHT_DESTROY
    | RIGHT_SET_POLICY
    | RIGHT_GET_POLICY
    | RIGHT_SIGNAL
    | RIGHT_SIGNAL_PEER
    | RIGHT_WAIT
    | RIGHT_INSPECT
    | RIGHT_MANAGE_JOB
    | RIGHT_MANAGE_PROCESS
    | RIGHT_MANAGE_THREAD
    | RIGHT_APPLY_PROFILE
    | RIGHT_MANAGE_SOCKET
    | RIGHT_OP_CHILDREN
    | RIGHT_RESIZE
    | RIGHT_ATTACH_VMO
    | RIGHT_MANAGE_VMO;
pub const DEFAULT_JOB_RIGHTS: u32 = RIGHT_DUPLICATE
    | RIGHT_TRANSFER
    | RIGHT_READ
    | RIGHT_WRITE
    | RIGHT_GET_PROPERTY
    | RIGHT_SET_PROPERTY
    | RIGHT_ENUMERATE
    | RIGHT_DESTROY
    | RIGHT_SET_POLICY
    | RIGHT_GET_POLICY
    | RIGHT_SIGNAL
    | RIGHT_WAIT
    | RIGHT_INSPECT
    | RIGHT_MANAGE_JOB
    | RIGHT_MANAGE_PROCESS
    | RIGHT_MANAGE_THREAD;
pub const DEFAULT_PROCESS_RIGHTS: u32 = RIGHT_DUPLICATE
    | RIGHT_TRANSFER
    | RIGHT_READ
    | RIGHT_WRITE
    | RIGHT_GET_PROPERTY
    | RIGHT_SET_PROPERTY
    | RIGHT_ENUMERATE
    | RIGHT_DESTROY
    | RIGHT_SIGNAL
    | RIGHT_WAIT
    | RIGHT_INSPECT
    | RIGHT_MANAGE_PROCESS
    | RIGHT_MANAGE_THREAD;
pub const DEFAULT_THREAD_RIGHTS: u32 = RIGHT_DUPLICATE
    | RIGHT_TRANSFER
    | RIGHT_READ
    | RIGHT_WRITE
    | RIGHT_GET_PROPERTY
    | RIGHT_SET_PROPERTY
    | RIGHT_DESTROY
    | RIGHT_SIGNAL
    | RIGHT_WAIT
    | RIGHT_INSPECT
    | RIGHT_MANAGE_THREAD;
pub const DEFAULT_VMAR_RIGHTS: u32 = RIGHT_DUPLICATE
    | RIGHT_TRANSFER
    | RIGHT_READ
    | RIGHT_WRITE
    | RIGHT_EXECUTE
    | RIGHT_MAP
    | RIGHT_GET_PROPERTY
    | RIGHT_SET_PROPERTY
    | RIGHT_DESTROY
    | RIGHT_INSPECT
    | RIGHT_OP_CHILDREN;
pub const SANDBOX_PROCESS_DENIED_RIGHTS: u32 = RIGHT_MANAGE_PROCESS | RIGHT_SET_PROPERTY;
pub const SANDBOX_ROOT_VMAR_DENIED_RIGHTS: u32 = RIGHT_SET_PROPERTY;
pub const SANDBOX_JOB_DENIED_RIGHTS: u32 = RIGHT_MANAGE_JOB
    | RIGHT_MANAGE_PROCESS
    | RIGHT_MANAGE_THREAD
    | RIGHT_SET_POLICY
    | RIGHT_SET_PROPERTY;
pub const SANDBOX_THREAD_DENIED_RIGHTS: u32 = RIGHT_MANAGE_THREAD | RIGHT_SET_PROPERTY;
pub const SANDBOX_PROCESS_RIGHTS: u32 =
    DEFAULT_PROCESS_RIGHTS & !SANDBOX_PROCESS_DENIED_RIGHTS;
pub const SANDBOX_ROOT_VMAR_RIGHTS: u32 =
    DEFAULT_VMAR_RIGHTS & !SANDBOX_ROOT_VMAR_DENIED_RIGHTS;
pub const SANDBOX_JOB_RIGHTS: u32 = DEFAULT_JOB_RIGHTS & !SANDBOX_JOB_DENIED_RIGHTS;
pub const SANDBOX_THREAD_RIGHTS: u32 = DEFAULT_THREAD_RIGHTS & !SANDBOX_THREAD_DENIED_RIGHTS;
pub const MAX_PROCESS_RIGHT_CONFIG_ENTRIES: usize = 24;
pub const PROCESS_RIGHT_CONFIG_JSON_ENTRY_COUNT: usize = 19;
pub const LOG_LEVEL_DEBUG: usize = 0;
pub const LOG_LEVEL_INFO: usize = 1;
pub const LOG_LEVEL_WARNING: usize = 2;
pub const LOG_LEVEL_ERR: usize = 3;
pub const LOG_LEVEL_FATAL: usize = 4;
pub const SCHED_POLICY_RR: usize = 0;
pub const SCHED_POLICY_EDF: usize = 1;
pub const SCHED_POLICY_CREDIT: usize = 2;
pub const SCHED_POLICY_FAIR: usize = 3;
pub const SCHED_DEFAULT_CREDIT: i32 = 100;
pub const SCHED_MAX_CREDIT_WEIGHT: u32 = (i32::MAX as u32) / (SCHED_DEFAULT_CREDIT as u32);
pub const HYPERVISOR_STATE_RUNNING: u8 = 1;
pub const HYPERVISOR_STATE_STOPPED: u8 = 2;
pub const HYPERVISOR_STATE_CRASHED: u8 = 3;
pub const HYPERVISOR_VM_NAME_MAX: usize = 32;

#[derive(Copy, Clone)]
struct HandleEntryModel {
    handle: u32,
    obj_type: u8,
    rights: u32,
    valid: bool,
}

#[derive(Copy, Clone)]
struct VmarMappingModel {
    vaddr: usize,
    size: usize,
    valid: bool,
}

#[derive(Copy, Clone)]
struct ThreadModel {
    state: u8,
    has_affinity: bool,
    affinity: usize,
}

spec fn checked_end_spec(addr: int, len: int) -> Option<int> {
    if 0 <= addr && 0 <= len && addr <= usize::MAX as int - len {
        Some(addr + len)
    } else {
        Option::<int>::None
    }
}

spec fn pages_spec(size: int, page_size: int) -> int {
    if page_size <= 0 {
        0
    } else {
        let whole_pages = size / page_size;
        if size % page_size == 0 {
            whole_pages
        } else if whole_pages < usize::MAX as int {
            whole_pages + 1
        } else {
            usize::MAX as int
        }
    }
}

spec fn roundup_pages_spec(size: int, page_size: int) -> int {
    if page_size <= 0 {
        0
    } else {
        let pages = pages_spec(size, page_size);
        if pages <= usize::MAX as int / page_size {
            pages * page_size
        } else {
            usize::MAX as int
        }
    }
}

spec fn page_aligned_spec(addr: int, page_size: int) -> bool {
    page_size > 0 && addr % page_size == 0
}

spec fn range_within_spec(addr: int, len: int, base: int, size: int) -> bool {
    match (checked_end_spec(addr, len), checked_end_spec(base, size)) {
        (Some(end), Some(limit)) => addr >= base && end <= limit,
        _ => false,
    }
}

spec fn ranges_overlap_spec(start_a: int, len_a: int, start_b: int, len_b: int) -> bool {
    match (checked_end_spec(start_a, len_a), checked_end_spec(start_b, len_b)) {
        (Some(end_a), Some(end_b)) => start_a < end_b && start_b < end_a,
        _ => false,
    }
}

spec fn no_overlap_with_vmar_mappings_spec(
    vaddr: int,
    len: int,
    mappings: Seq<VmarMappingModel>,
) -> bool {
    forall|i: int|
        0 <= i < mappings.len() ==> !mappings[i].valid
            || !ranges_overlap_spec(
                vaddr,
                len,
                mappings[i].vaddr as int,
                mappings[i].size as int,
            )
}

spec fn vmar_range_available_spec(
    base: int,
    size: int,
    vaddr: int,
    len: int,
    mappings: Seq<VmarMappingModel>,
) -> bool {
    range_within_spec(vaddr, len, base, size)
        && no_overlap_with_vmar_mappings_spec(vaddr, len, mappings)
}

spec fn channel_message_fits_spec(
    data_len: int,
    handles_len: int,
    max_data_len: int,
    max_handles_len: int,
) -> bool {
    data_len <= max_data_len && handles_len <= max_handles_len
}

spec fn channel_signal_state_spec(queue_not_empty: bool, peer_closed: bool) -> int {
    if queue_not_empty && peer_closed {
        (CHANNEL_SIGNAL_READABLE | CHANNEL_SIGNAL_PEER_CLOSED) as int
    } else if queue_not_empty {
        CHANNEL_SIGNAL_READABLE as int
    } else if peer_closed {
        CHANNEL_SIGNAL_PEER_CLOSED as int
    } else {
        0
    }
}

spec fn thread_is_runnable_spec(state: int) -> bool {
    state == THREAD_READY as int || state == THREAD_RUNNING as int
}

spec fn scheduler_should_preempt_spec(time_slice: int, active_threads: int) -> bool {
    time_slice == 0 && active_threads > 1
}

spec fn scheduler_can_run_spec(idx: int, current: int, ready: bool) -> bool {
    idx != current && idx != 0 && ready
}

spec fn scheduler_cpu_allowed_spec(has_affinity: bool, affinity: int, cpu_id: int) -> bool {
    !has_affinity || affinity == cpu_id
}

spec fn scheduler_wake_transition_spec(state: int) -> Option<int> {
    if state == THREAD_BLOCKED as int {
        Some(THREAD_READY as int)
    } else {
        Option::<int>::None
    }
}

spec fn scheduler_publish_transition_spec(state: int, suspended: bool) -> Option<int> {
    if suspended && state == THREAD_BLOCKED as int {
        Some(THREAD_READY as int)
    } else {
        Option::<int>::None
    }
}

spec fn scheduler_terminate_transition_spec(
    id: int,
    current: int,
    state: int,
    active_threads: int,
) -> Option<(bool, int)> {
    if id == THREAD_ID_IDLE as int
        || state == THREAD_EMPTY as int
        || state == THREAD_TERMINATED as int
        || active_threads <= 1
    {
        Option::<(bool, int)>::None
    } else {
        Some((id == current, active_threads - 1))
    }
}

spec fn sched_policy_from_match_flags_spec(
    rr_match: bool,
    round_robin_match: bool,
    edf_match: bool,
    credit_match: bool,
    fair_match: bool,
) -> Option<int> {
    if rr_match || round_robin_match {
        Some(SCHED_POLICY_RR as int)
    } else if edf_match {
        Some(SCHED_POLICY_EDF as int)
    } else if credit_match {
        Some(SCHED_POLICY_CREDIT as int)
    } else if fair_match {
        Some(SCHED_POLICY_FAIR as int)
    } else {
        Option::<int>::None
    }
}

spec fn sched_task_allowed_on_cpu_spec(
    has_affinity: bool,
    affinity: int,
    has_cpu_filter: bool,
    cpu_id: int,
) -> bool {
    !has_cpu_filter || !has_affinity || affinity == cpu_id
}

spec fn sched_priority_better_spec(
    candidate_priority: int,
    best_present: bool,
    best_priority: int,
) -> bool {
    !best_present || candidate_priority > best_priority
}

spec fn sched_priority_should_preempt_spec(
    current_priority: int,
    best_ready_present: bool,
    best_ready_priority: int,
) -> bool {
    best_ready_present && best_ready_priority > current_priority
}

spec fn sched_edf_better_spec(
    candidate_deadline: int,
    best_present: bool,
    best_deadline: int,
) -> bool {
    !best_present || candidate_deadline < best_deadline
}

spec fn sched_credit_better_spec(
    candidate_credit: int,
    best_present: bool,
    best_credit: int,
) -> bool {
    !best_present || candidate_credit > best_credit
}

spec fn sched_fair_better_spec(
    candidate_ticks: int,
    candidate_weight: int,
    best_present: bool,
    best_ticks: int,
    best_weight: int,
) -> bool {
    let candidate_weight_norm = if candidate_weight == 0 { 1 } else { candidate_weight };
    let best_weight_norm = if best_weight == 0 { 1 } else { best_weight };
    let candidate_raw = candidate_ticks * best_weight_norm;
    let best_raw = best_ticks * candidate_weight_norm;
    let candidate_score = if candidate_raw > u128::MAX as int {
        u128::MAX as int
    } else {
        candidate_raw
    };
    let best_score = if best_raw > u128::MAX as int {
        u128::MAX as int
    } else {
        best_raw
    };
    !best_present || candidate_score < best_score
}

spec fn sched_time_slice_after_tick_spec(time_slice: int) -> int {
    if time_slice > 0 {
        time_slice - 1
    } else {
        0
    }
}

spec fn sched_credit_after_tick_spec(credit: int) -> int {
    if credit > 0 {
        credit - 1
    } else {
        credit
    }
}

spec fn sched_deadline_due_spec(time_slice: int, tick_count: int, deadline_tick: int) -> bool {
    time_slice == 0 || tick_count >= deadline_tick
}

spec fn sched_advance_deadline_spec(deadline_tick: int, tick_count: int, period_ticks: int) -> int {
    let period = if period_ticks == 0 { 1 } else { period_ticks };
    let base = if deadline_tick > tick_count {
        deadline_tick
    } else {
        tick_count
    };
    if base + period > u64::MAX as int {
        u64::MAX as int
    } else {
        base + period
    }
}

spec fn sched_refill_credit_spec(credit_cap: int, weight: int, default_credit: int) -> int {
    let default_credit_norm = if default_credit > 0 { default_credit } else { 1 };
    let raw_refill = weight * default_credit_norm;
    let refill = if weight > SCHED_MAX_CREDIT_WEIGHT as int
        || raw_refill > i32::MAX as int
    {
        i32::MAX as int
    } else {
        raw_refill
    };
    if credit_cap >= refill && credit_cap >= 1 {
        credit_cap
    } else if refill >= 1 {
        refill
    } else {
        1
    }
}

spec fn sched_should_preempt_policy_spec(
    policy: int,
    time_slice: int,
    active_threads: int,
    deadline_tick: int,
    tick_count: int,
    credit: int,
) -> bool {
    if active_threads <= 1 {
        false
    } else if policy == SCHED_POLICY_RR as int {
        time_slice == 0
    } else if policy == SCHED_POLICY_EDF as int {
        time_slice == 0 || deadline_tick <= tick_count
    } else if policy == SCHED_POLICY_CREDIT as int {
        time_slice == 0 || credit <= 0
    } else if policy == SCHED_POLICY_FAIR as int {
        time_slice == 0
    } else {
        false
    }
}

spec fn hypervisor_name_len_valid_spec(len: int, max_len: int) -> bool {
    len != 0 && len <= max_len
}

spec fn hypervisor_name_byte_valid_spec(byte: int) -> bool {
    (97 <= byte && byte <= 122)
        || (65 <= byte && byte <= 90)
        || (48 <= byte && byte <= 57)
        || byte == 95
        || byte == 45
        || byte == 46
}

spec fn hypervisor_uptime_ticks_spec(
    state: int,
    running_state: int,
    start_tick: int,
    last_event_tick: int,
    now_tick: int,
) -> int {
    let end_tick = if state == running_state { now_tick } else { last_event_tick };
    if end_tick >= start_tick {
        end_tick - start_tick
    } else {
        0
    }
}

spec fn hypervisor_cpu_usage_percent_spec(
    uptime: int,
    cpu_time_slice_us: int,
    realtime_priority: int,
) -> int {
    if uptime == 0 {
        0
    } else {
        let quota = if cpu_time_slice_us < 10000 { cpu_time_slice_us } else { 10000 };
        let priority_boost = if realtime_priority < 99 { realtime_priority } else { 99 };
        let factor = if 100 + priority_boost > u64::MAX as int {
            u64::MAX as int
        } else {
            100 + priority_boost
        };
        let scaled = if quota * factor > u64::MAX as int {
            u64::MAX as int
        } else {
            quota * factor / 10000
        };
        if scaled < 100 { scaled } else { 100 }
    }
}

spec fn hypervisor_state_count_delta_spec(
    state: int,
    running_state: int,
    stopped_state: int,
    crashed_state: int,
) -> (int, int, int) {
    if state == running_state {
        (1, 0, 0)
    } else if state == stopped_state {
        (0, 1, 0)
    } else if state == crashed_state {
        (0, 0, 1)
    } else {
        (0, 0, 0)
    }
}

spec fn hypervisor_crash_transition_spec(
    restart_on_crash: bool,
    restart_count: int,
    restart_limit: int,
    start_tick: int,
    tick: int,
    running_state: int,
    crashed_state: int,
) -> (int, int, int, bool) {
    if restart_on_crash && restart_count < restart_limit {
        (
            running_state,
            if restart_count < u32::MAX as int {
                restart_count + 1
            } else {
                u32::MAX as int
            },
            tick,
            true,
        )
    } else {
        (crashed_state, restart_count, start_tick, false)
    }
}

spec fn hypervisor_kill_transition_spec(tick: int, stopped_state: int) -> (int, int, bool) {
    (stopped_state, tick, true)
}

spec fn hypervisor_saturating_inc_u32_spec(value: int) -> int {
    if value < u32::MAX as int {
        value + 1
    } else {
        u32::MAX as int
    }
}

spec fn ready_state(state: u8) -> bool {
    state as int == THREAD_READY as int
}

spec fn handle_is_valid_spec(handle: int, invalid: int) -> bool {
    handle != 0 && handle != invalid
}

spec fn rights_valid_spec(rights: u32, known_mask: u32) -> bool {
    (rights & !known_mask) == 0
}

spec fn rights_subset_spec(requested: u32, existing: u32) -> bool {
    (requested & !existing) == 0
}

spec fn rights_has_spec(rights: u32, required: u32) -> bool {
    (rights & required) == required
}

spec fn duplicate_rights_allowed_spec(
    existing: u32,
    requested: u32,
    duplicate_right: u32,
    same_rights: u32,
    known_mask: u32,
) -> bool {
    rights_has_spec(existing, duplicate_right)
        && (requested == same_rights
            || (rights_valid_spec(requested, known_mask) && rights_subset_spec(requested, existing)))
}

spec fn replace_rights_allowed_spec(
    existing: u32,
    requested: u32,
    same_rights: u32,
    known_mask: u32,
) -> bool {
    requested == same_rights
        || (rights_valid_spec(requested, known_mask) && rights_subset_spec(requested, existing))
}

spec fn process_right_profile_valid_spec(
    process_rights: u32,
    root_vmar_rights: u32,
    job_rights: u32,
    thread_rights: u32,
    known_mask: u32,
) -> bool {
    rights_valid_spec(process_rights, known_mask)
        && rights_valid_spec(root_vmar_rights, known_mask)
        && rights_valid_spec(job_rights, known_mask)
        && rights_valid_spec(thread_rights, known_mask)
}

spec fn process_right_profile_is_restricted_spec(
    process_rights: u32,
    root_vmar_rights: u32,
    job_rights: u32,
    thread_rights: u32,
) -> bool {
    !rights_has_spec(process_rights, RIGHT_MANAGE_PROCESS)
        && !rights_has_spec(process_rights, RIGHT_SET_PROPERTY)
        && !rights_has_spec(root_vmar_rights, RIGHT_SET_PROPERTY)
        && !rights_has_spec(job_rights, RIGHT_MANAGE_JOB)
        && !rights_has_spec(job_rights, RIGHT_MANAGE_PROCESS)
        && !rights_has_spec(job_rights, RIGHT_MANAGE_THREAD)
        && !rights_has_spec(job_rights, RIGHT_SET_POLICY)
        && !rights_has_spec(job_rights, RIGHT_SET_PROPERTY)
        && !rights_has_spec(thread_rights, RIGHT_MANAGE_THREAD)
        && !rights_has_spec(thread_rights, RIGHT_SET_PROPERTY)
}

spec fn boot_process_right_config_shape_spec(config_len: int, capacity: int) -> bool {
    config_len > 0 && config_len <= capacity
}

spec fn json_process_right_config_install_allowed_spec(
    parsed_entries: int,
    capacity: int,
    trusted_profile_valid: bool,
    sandbox_profile_valid: bool,
    sandbox_profile_restricted: bool,
) -> bool {
    boot_process_right_config_shape_spec(parsed_entries, capacity)
        && trusted_profile_valid
        && sandbox_profile_valid
        && sandbox_profile_restricted
}

spec fn object_signal_update_spec(current: u32, clear_mask: u32, set_mask: u32) -> u32 {
    (current & !clear_mask) | set_mask
}

spec fn futex_ptr_valid_spec(ptr: int, align: int) -> bool {
    ptr != 0 && align != 0 && ptr % align == 0
}

spec fn futex_value_matches_spec(observed: int, expected: int) -> bool {
    observed == expected
}

spec fn futex_min_count_spec(left: int, right: int) -> int {
    if left <= right {
        left
    } else {
        right
    }
}

spec fn futex_saturating_add_spec(left: int, right: int) -> int {
    if left + right > u32::MAX as int {
        u32::MAX as int
    } else {
        left + right
    }
}

spec fn socket_options_valid_spec(options: u32, mask: u32) -> bool {
    (options & !mask) == 0
}

spec fn port_options_valid_spec(options: u32, mask: u32) -> bool {
    (options & !mask) == 0
}

spec fn port_packet_ptr_valid_spec(ptr: int, size: int) -> bool {
    ptr != 0 && size != 0
}

spec fn port_queue_has_space_spec(len: int, capacity: int) -> bool {
    len < capacity
}

spec fn port_signal_packet_allowed_spec(observed: u32, signals: u32) -> bool {
    signals == 0 || (observed & signals) != 0
}

spec fn port_wait_async_options_valid_spec(
    options: u32,
    mask: u32,
    timestamp: u32,
    boot_timestamp: u32,
) -> bool {
    (options & !mask) == 0
        && !((options & timestamp) != 0 && (options & boot_timestamp) != 0)
}

spec fn port_observer_should_queue_spec(
    previous: u32,
    observed: u32,
    signals: u32,
    edge: bool,
) -> bool {
    let previously_allowed = port_signal_packet_allowed_spec(previous, signals);
    let currently_allowed = port_signal_packet_allowed_spec(observed, signals);
    if edge {
        !previously_allowed && currently_allowed
    } else {
        currently_allowed
    }
}

spec fn fifo_options_valid_spec(options: u32, mask: u32) -> bool {
    (options & !mask) == 0
}

spec fn fifo_transfer_bytes_spec(elem_size: int, count: int) -> Option<int> {
    if elem_size < 0 || count < 0 {
        Option::<int>::None
    } else if count == 0 {
        Some(0)
    } else if 0 <= elem_size && 0 <= count && elem_size <= usize::MAX as int / count {
        Some(elem_size * count)
    } else {
        Option::<int>::None
    }
}

spec fn fifo_ring_index_spec(read_pos: int, offset: int, capacity: int) -> int {
    if capacity <= 0 {
        0
    } else {
        (read_pos % capacity + offset % capacity) % capacity
    }
}

spec fn fifo_remaining_capacity_spec(len: int, capacity: int) -> int {
    if len >= capacity {
        0
    } else {
        capacity - len
    }
}

spec fn fifo_min_count_spec(left: int, right: int) -> int {
    if left <= right {
        left
    } else {
        right
    }
}

spec fn fifo_capacity_valid_spec(
    elem_count: int,
    elem_size: int,
    max_count: int,
    max_size: int,
    max_bytes: int,
) -> bool {
    elem_count != 0
        && elem_size != 0
        && elem_count <= max_count
        && elem_size <= max_size
        && match fifo_transfer_bytes_spec(elem_count, elem_size) {
            Some(bytes) => bytes <= max_bytes,
            None => false,
        }
}

spec fn fifo_refresh_read_signals_spec(signals: u32, len: int, readable_signal: u32) -> u32 {
    if len == 0 {
        signals & !readable_signal
    } else {
        signals | readable_signal
    }
}

spec fn fifo_refresh_write_signals_spec(signals: u32, remaining: int, writable_signal: u32) -> u32 {
    if remaining == 0 {
        signals & !writable_signal
    } else {
        signals | writable_signal
    }
}

spec fn socket_mask_options_spec(options: u32, mask: u32) -> u32 {
    options & mask
}

spec fn socket_ring_index_spec(read_pos: int, offset: int, capacity: int) -> int {
    if capacity <= 0 {
        0
    } else {
        (read_pos % capacity + offset % capacity) % capacity
    }
}

spec fn socket_remaining_capacity_spec(len: int, capacity: int) -> int {
    if len >= capacity {
        0
    } else {
        capacity - len
    }
}

spec fn socket_min_count_spec(left: int, right: int) -> int {
    if left <= right {
        left
    } else {
        right
    }
}

spec fn socket_threshold_met_spec(threshold: int, observed: int) -> bool {
    threshold != 0 && observed >= threshold
}

spec fn socket_refresh_read_signals_spec(
    signals: u32,
    len: int,
    threshold: int,
    readable_signal: u32,
    threshold_signal: u32,
) -> u32 {
    let readable_updated = if len == 0 {
        signals & !readable_signal
    } else {
        signals | readable_signal
    };
    if socket_threshold_met_spec(threshold, len) {
        readable_updated | threshold_signal
    } else {
        readable_updated & !threshold_signal
    }
}

spec fn socket_refresh_write_signals_spec(
    signals: u32,
    write_disabled: bool,
    remaining: int,
    threshold: int,
    writable_signal: u32,
    threshold_signal: u32,
) -> u32 {
    let writable_updated = if write_disabled || remaining == 0 {
        signals & !writable_signal
    } else {
        signals | writable_signal
    };
    if socket_threshold_met_spec(threshold, remaining) {
        writable_updated | threshold_signal
    } else {
        writable_updated & !threshold_signal
    }
}

spec fn log_level_valid_spec(level: int) -> bool {
    level == LOG_LEVEL_DEBUG as int
        || level == LOG_LEVEL_INFO as int
        || level == LOG_LEVEL_WARNING as int
        || level == LOG_LEVEL_ERR as int
        || level == LOG_LEVEL_FATAL as int
}

spec fn log_level_from_raw_spec(raw: int) -> int {
    if raw == LOG_LEVEL_DEBUG as int {
        LOG_LEVEL_DEBUG as int
    } else if raw == LOG_LEVEL_WARNING as int {
        LOG_LEVEL_WARNING as int
    } else if raw == LOG_LEVEL_ERR as int {
        LOG_LEVEL_ERR as int
    } else if raw == LOG_LEVEL_FATAL as int {
        LOG_LEVEL_FATAL as int
    } else {
        LOG_LEVEL_INFO as int
    }
}

spec fn log_should_log_spec(level: int, threshold: int) -> bool {
    level >= threshold
}

spec fn log_level_from_match_flags_spec(
    debug_match: bool,
    info_match: bool,
    warning_match: bool,
    warn_match: bool,
    err_match: bool,
    error_match: bool,
    fatal_match: bool,
) -> Option<int> {
    if debug_match {
        Some(LOG_LEVEL_DEBUG as int)
    } else if info_match {
        Some(LOG_LEVEL_INFO as int)
    } else if warning_match || warn_match {
        Some(LOG_LEVEL_WARNING as int)
    } else if err_match || error_match {
        Some(LOG_LEVEL_ERR as int)
    } else if fatal_match {
        Some(LOG_LEVEL_FATAL as int)
    } else {
        Option::<int>::None
    }
}

fn ko_pages(size: usize, page_size: usize) -> (out: usize)
    ensures
        out as int == pages_spec(size as int, page_size as int),
{
    smros_ko_pages_body!(size, page_size)
}

fn ko_roundup_pages(size: usize, page_size: usize) -> (out: usize)
    ensures
        page_size == 0 ==> out == 0,
{
    smros_ko_roundup_pages_body!(size, page_size)
}

fn ko_roundup_pages_bounded(size: usize) -> (out: usize)
    requires
        size <= usize::MAX - (PAGE_SIZE - 1),
    ensures
        out as int == roundup_pages_spec(size as int, PAGE_SIZE as int),
{
    smros_ko_roundup_pages_body!(size, PAGE_SIZE)
}

fn ko_checked_end(addr: usize, len: usize) -> (out: Option<usize>)
    ensures
        match out {
            Some(end) => checked_end_spec(addr as int, len as int) == Some(end as int),
            None => checked_end_spec(addr as int, len as int) == Option::<int>::None,
        },
{
    smros_ko_checked_end_body!(addr, len)
}

fn ko_page_aligned(addr: usize, page_size: usize) -> (out: bool)
    ensures
        out == page_aligned_spec(addr as int, page_size as int),
{
    smros_ko_page_aligned_body!(addr, page_size)
}

fn ko_range_within(addr: usize, len: usize, base: usize, size: usize) -> (out: bool)
    ensures
        out == range_within_spec(addr as int, len as int, base as int, size as int),
{
    smros_ko_range_within_body!(addr, len, base, size)
}

fn ko_ranges_overlap(start_a: usize, len_a: usize, start_b: usize, len_b: usize) -> (out: bool)
    ensures
        out == ranges_overlap_spec(
            start_a as int,
            len_a as int,
            start_b as int,
            len_b as int,
        ),
{
    smros_ko_ranges_overlap_body!(start_a, len_a, start_b, len_b)
}

fn ko_intersect_rights(requested: u32, existing: u32) -> (out: u32)
    ensures
        out == requested & existing,
{
    smros_ko_intersect_rights_body!(requested, existing)
}

fn ko_rights_subset(requested: u32, existing: u32) -> (out: bool)
    ensures
        out == rights_subset_spec(requested, existing),
{
    smros_ko_rights_subset_body!(requested, existing)
}

fn ko_rights_has(rights: u32, required: u32) -> (out: bool)
    ensures
        out == rights_has_spec(rights, required),
{
    smros_ko_rights_has_body!(rights, required)
}

fn ko_rights_valid(rights: u32, known_mask: u32) -> (out: bool)
    ensures
        out == rights_valid_spec(rights, known_mask),
{
    smros_ko_rights_valid_body!(rights, known_mask)
}

fn ko_process_right_profile_valid(
    process_rights: u32,
    root_vmar_rights: u32,
    job_rights: u32,
    thread_rights: u32,
    known_mask: u32,
) -> (out: bool)
    ensures
        out == process_right_profile_valid_spec(
            process_rights,
            root_vmar_rights,
            job_rights,
            thread_rights,
            known_mask,
        ),
{
    ko_rights_valid(process_rights, known_mask)
        && ko_rights_valid(root_vmar_rights, known_mask)
        && ko_rights_valid(job_rights, known_mask)
        && ko_rights_valid(thread_rights, known_mask)
}

fn ko_process_right_profile_is_restricted(
    process_rights: u32,
    root_vmar_rights: u32,
    job_rights: u32,
    thread_rights: u32,
) -> (out: bool)
    ensures
        out == process_right_profile_is_restricted_spec(
            process_rights,
            root_vmar_rights,
            job_rights,
            thread_rights,
        ),
{
    !ko_rights_has(process_rights, RIGHT_MANAGE_PROCESS)
        && !ko_rights_has(process_rights, RIGHT_SET_PROPERTY)
        && !ko_rights_has(root_vmar_rights, RIGHT_SET_PROPERTY)
        && !ko_rights_has(job_rights, RIGHT_MANAGE_JOB)
        && !ko_rights_has(job_rights, RIGHT_MANAGE_PROCESS)
        && !ko_rights_has(job_rights, RIGHT_MANAGE_THREAD)
        && !ko_rights_has(job_rights, RIGHT_SET_POLICY)
        && !ko_rights_has(job_rights, RIGHT_SET_PROPERTY)
        && !ko_rights_has(thread_rights, RIGHT_MANAGE_THREAD)
        && !ko_rights_has(thread_rights, RIGHT_SET_PROPERTY)
}

fn ko_boot_process_right_config_shape(config_len: usize, capacity: usize) -> (out: bool)
    ensures
        out == boot_process_right_config_shape_spec(config_len as int, capacity as int),
{
    config_len > 0 && config_len <= capacity
}

fn ko_json_process_right_config_install_allowed(
    parsed_entries: usize,
    capacity: usize,
    trusted_profile_valid: bool,
    sandbox_profile_valid: bool,
    sandbox_profile_restricted: bool,
) -> (out: bool)
    ensures
        out == json_process_right_config_install_allowed_spec(
            parsed_entries as int,
            capacity as int,
            trusted_profile_valid,
            sandbox_profile_valid,
            sandbox_profile_restricted,
        ),
{
    ko_boot_process_right_config_shape(parsed_entries, capacity)
        && trusted_profile_valid
        && sandbox_profile_valid
        && sandbox_profile_restricted
}

fn verified_koid_step(next: u64) -> (out: Option<u64>)
    ensures
        match out {
            Some(koid) => koid == next && koid >= 0x8000_0000 && koid < 0xFFFF_FFFF,
            None => next < 0x8000_0000 || next >= 0xFFFF_FFFF,
        },
{
    smros_cap_koid_step_body!(next)
}

fn ko_duplicate_rights_allowed(
    existing: u32,
    requested: u32,
    duplicate_right: u32,
    same_rights: u32,
    known_mask: u32,
) -> (out: bool)
    ensures
        out == duplicate_rights_allowed_spec(
            existing,
            requested,
            duplicate_right,
            same_rights,
            known_mask,
        ),
{
    smros_ko_duplicate_rights_allowed_body!(
        existing,
        requested,
        duplicate_right,
        same_rights,
        known_mask
    )
}

fn ko_replace_rights_allowed(
    existing: u32,
    requested: u32,
    same_rights: u32,
    known_mask: u32,
) -> (out: bool)
    ensures
        out == replace_rights_allowed_spec(existing, requested, same_rights, known_mask),
{
    smros_ko_replace_rights_allowed_body!(existing, requested, same_rights, known_mask)
}

fn ko_handle_is_valid(handle: u32, invalid: u32) -> (out: bool)
    ensures
        out == handle_is_valid_spec(handle as int, invalid as int),
{
    smros_ko_handle_is_valid_body!(handle, invalid)
}

fn ko_signal_update(current: u32, clear_mask: u32, set_mask: u32) -> (out: u32)
    ensures
        out == object_signal_update_spec(current, clear_mask, set_mask),
{
    smros_ko_signal_update_body!(current, clear_mask, set_mask)
}

fn futex_ptr_valid(ptr: usize, align: usize) -> (out: bool)
    ensures
        out == futex_ptr_valid_spec(ptr as int, align as int),
{
    smros_futex_ptr_valid_body!(ptr, align)
}

fn futex_value_matches(observed: i32, expected: i32) -> (out: bool)
    ensures
        out == futex_value_matches_spec(observed as int, expected as int),
{
    smros_futex_value_matches_body!(observed, expected)
}

fn futex_min_count(left: u32, right: u32) -> (out: u32)
    ensures
        out as int == futex_min_count_spec(left as int, right as int),
        out <= left,
        out <= right,
{
    smros_futex_min_count_body!(left, right)
}

fn futex_saturating_add(left: u32, right: u32) -> (out: u32)
    ensures
        out as int == futex_saturating_add_spec(left as int, right as int),
        out >= left,
        out >= right,
{
    smros_futex_saturating_add_body!(left, right)
}

fn fifo_options_valid(options: u32, mask: u32) -> (out: bool)
    ensures
        out == fifo_options_valid_spec(options, mask),
{
    smros_fifo_options_valid_body!(options, mask)
}

fn fifo_transfer_bytes(elem_size: usize, count: usize) -> (out: Option<usize>)
    ensures
        count == 0 ==> out == Option::<usize>::Some(0),
{
    smros_fifo_transfer_bytes_body!(elem_size, count)
}

proof fn lemma_ring_index_sum(b: int, o: int, c: int)
    requires
        0 < c,
        0 <= b < c,
        0 <= o < c,
    ensures
        (b + o) % c == if b + o >= c { b + o - c } else { b + o },
{
    if b + o >= c {
        vstd::arithmetic::div_mod::lemma_mod_sub_multiples_vanish(b + o, c);
        vstd::arithmetic::div_mod::lemma_small_mod((b + o - c) as nat, c as nat);
    } else {
        vstd::arithmetic::div_mod::lemma_small_mod((b + o) as nat, c as nat);
    }
}

fn fifo_ring_index(read_pos: usize, offset: usize, capacity: usize) -> (out: usize)
    ensures
        out as int == fifo_ring_index_spec(read_pos as int, offset as int, capacity as int),
{
    if capacity > 0 {
        proof {
            lemma_ring_index_sum(
                (read_pos % capacity) as int,
                (offset % capacity) as int,
                capacity as int,
            );
        }
    }
    smros_fifo_ring_index_body!(read_pos, offset, capacity)
}

fn fifo_remaining_capacity(len: usize, capacity: usize) -> (out: usize)
    ensures
        out as int == fifo_remaining_capacity_spec(len as int, capacity as int),
        out <= capacity,
{
    smros_fifo_remaining_capacity_body!(len, capacity)
}

fn fifo_min_count(left: usize, right: usize) -> (out: usize)
    ensures
        out as int == fifo_min_count_spec(left as int, right as int),
        out <= left,
        out <= right,
{
    smros_fifo_min_count_body!(left, right)
}

fn fifo_capacity_valid(
    elem_count: usize,
    elem_size: usize,
    max_count: usize,
    max_size: usize,
    max_bytes: usize,
) -> (out: bool)
    ensures
        out == fifo_capacity_valid_spec(
            elem_count as int,
            elem_size as int,
            max_count as int,
            max_size as int,
            max_bytes as int,
        ),
{
    // fifo_transfer_bytes_spec(elem_size, count) is called as
    // (elem_count, elem_size), so its division test is
    // elem_count <= usize::MAX / elem_size. That is the overflow check of
    // elem_count.checked_mul(elem_size). The product form needs this lemma.
    assert(elem_size > 0 ==> (
        (elem_count as int) <= (usize::MAX as int) / (elem_size as int)
            <==> (elem_count as int) * (elem_size as int) <= (usize::MAX as int)
    )) by (nonlinear_arith);
    smros_fifo_capacity_valid_body!(elem_count, elem_size, max_count, max_size, max_bytes)
}

fn fifo_refresh_read_signals(signals: u32, len: usize, readable_signal: u32) -> (out: u32)
    ensures
        out == fifo_refresh_read_signals_spec(signals, len as int, readable_signal),
{
    smros_fifo_refresh_read_signals_body!(signals, len, readable_signal)
}

fn fifo_refresh_write_signals(signals: u32, remaining: usize, writable_signal: u32) -> (out: u32)
    ensures
        out == fifo_refresh_write_signals_spec(signals, remaining as int, writable_signal),
{
    smros_fifo_refresh_write_signals_body!(signals, remaining, writable_signal)
}

fn port_options_valid(options: u32, mask: u32) -> (out: bool)
    ensures
        out == port_options_valid_spec(options, mask),
{
    smros_port_options_valid_body!(options, mask)
}

fn port_packet_ptr_valid(ptr: usize, size: usize) -> (out: bool)
    ensures
        out == port_packet_ptr_valid_spec(ptr as int, size as int),
{
    smros_port_packet_ptr_valid_body!(ptr, size)
}

fn port_queue_has_space(len: usize, capacity: usize) -> (out: bool)
    ensures
        out == port_queue_has_space_spec(len as int, capacity as int),
{
    smros_port_queue_has_space_body!(len, capacity)
}

fn port_signal_packet_allowed(observed: u32, signals: u32) -> (out: bool)
    ensures
        out == port_signal_packet_allowed_spec(observed, signals),
{
    smros_port_signal_packet_allowed_body!(observed, signals)
}

fn port_wait_async_options_valid(
    options: u32,
    mask: u32,
    timestamp: u32,
    boot_timestamp: u32,
) -> (out: bool)
    ensures
        out == port_wait_async_options_valid_spec(options, mask, timestamp, boot_timestamp),
{
    smros_port_wait_async_options_valid_body!(options, mask, timestamp, boot_timestamp)
}

fn port_observer_should_queue(
    previous: u32,
    observed: u32,
    signals: u32,
    edge: bool,
) -> (out: bool)
    ensures
        out == port_observer_should_queue_spec(previous, observed, signals, edge),
{
    smros_port_observer_should_queue_body!(previous, observed, signals, edge)
}

fn socket_options_valid(options: u32, mask: u32) -> (out: bool)
    ensures
        out == socket_options_valid_spec(options, mask),
{
    smros_socket_options_valid_body!(options, mask)
}

fn socket_mask_options(options: u32, mask: u32) -> (out: u32)
    ensures
        out == socket_mask_options_spec(options, mask),
{
    smros_socket_mask_options_body!(options, mask)
}

fn socket_ring_index(read_pos: usize, offset: usize, capacity: usize) -> (out: usize)
    ensures
        out as int == socket_ring_index_spec(read_pos as int, offset as int, capacity as int),
{
    if capacity > 0 {
        proof {
            lemma_ring_index_sum(
                (read_pos % capacity) as int,
                (offset % capacity) as int,
                capacity as int,
            );
        }
    }
    smros_socket_ring_index_body!(read_pos, offset, capacity)
}

fn socket_remaining_capacity(len: usize, capacity: usize) -> (out: usize)
    ensures
        out as int == socket_remaining_capacity_spec(len as int, capacity as int),
        out <= capacity,
{
    smros_socket_remaining_capacity_body!(len, capacity)
}

fn socket_min_count(left: usize, right: usize) -> (out: usize)
    ensures
        out as int == socket_min_count_spec(left as int, right as int),
        out <= left,
        out <= right,
{
    smros_socket_min_count_body!(left, right)
}

fn socket_threshold_met(threshold: usize, observed: usize) -> (out: bool)
    ensures
        out == socket_threshold_met_spec(threshold as int, observed as int),
{
    smros_socket_threshold_met_body!(threshold, observed)
}

fn socket_refresh_read_signals(
    signals: u32,
    len: usize,
    threshold: usize,
    readable_signal: u32,
    threshold_signal: u32,
) -> (out: u32)
    ensures
        out == socket_refresh_read_signals_spec(
            signals,
            len as int,
            threshold as int,
            readable_signal,
            threshold_signal,
        ),
{
    smros_socket_refresh_read_signals_body!(
        signals,
        len,
        threshold,
        readable_signal,
        threshold_signal
    )
}

fn socket_refresh_write_signals(
    signals: u32,
    write_disabled: bool,
    remaining: usize,
    threshold: usize,
    writable_signal: u32,
    threshold_signal: u32,
) -> (out: u32)
    ensures
        out == socket_refresh_write_signals_spec(
            signals,
            write_disabled,
            remaining as int,
            threshold as int,
            writable_signal,
            threshold_signal,
        ),
{
    smros_socket_refresh_write_signals_body!(
        signals,
        write_disabled,
        remaining,
        threshold,
        writable_signal,
        threshold_signal
    )
}

fn log_level_from_raw(raw: usize) -> (out: usize)
    ensures
        out as int == log_level_from_raw_spec(raw as int),
        log_level_valid_spec(out as int),
{
    smros_log_level_from_raw_body!(
        raw,
        LOG_LEVEL_DEBUG,
        LOG_LEVEL_DEBUG,
        LOG_LEVEL_WARNING,
        LOG_LEVEL_WARNING,
        LOG_LEVEL_ERR,
        LOG_LEVEL_ERR,
        LOG_LEVEL_FATAL,
        LOG_LEVEL_FATAL,
        LOG_LEVEL_INFO
    )
}

fn log_should_log(level: usize, threshold: usize) -> (out: bool)
    requires
        log_level_valid_spec(level as int),
        log_level_valid_spec(threshold as int),
    ensures
        out == log_should_log_spec(level as int, threshold as int),
        level < threshold ==> !out,
        level >= threshold ==> out,
{
    smros_log_should_log_body!(level, threshold)
}

fn log_level_from_match_flags(
    debug_match: bool,
    info_match: bool,
    warning_match: bool,
    warn_match: bool,
    err_match: bool,
    error_match: bool,
    fatal_match: bool,
) -> (out: Option<usize>)
    ensures
        match out {
            Some(level) => log_level_valid_spec(level as int),
            None => true,
        },
        match out {
            Some(level) => log_level_from_match_flags_spec(
                debug_match,
                info_match,
                warning_match,
                warn_match,
                err_match,
                error_match,
                fatal_match,
            ) == Some(level as int),
            None => log_level_from_match_flags_spec(
                debug_match,
                info_match,
                warning_match,
                warn_match,
                err_match,
                error_match,
                fatal_match,
            ) == Option::<int>::None,
        },
{
    smros_log_level_from_match_flags_body!(
        debug_match,
        info_match,
        warning_match,
        warn_match,
        err_match,
        error_match,
        fatal_match,
        LOG_LEVEL_DEBUG,
        LOG_LEVEL_INFO,
        LOG_LEVEL_WARNING,
        LOG_LEVEL_ERR,
        LOG_LEVEL_FATAL
    )
}

fn handle_get_rights_model(entries: &Vec<HandleEntryModel>, handle: u32) -> (out: Option<u32>)
    ensures
        match out {
            Some(rights) => exists|i: int|
                0 <= i < entries@.len()
                    && entries@[i].valid
                    && entries@[i].handle == handle
                    && entries@[i].rights == rights,
            None => forall|i: int|
                0 <= i < entries@.len()
                    ==> !(entries@[i].valid && entries@[i].handle == handle),
        },
{
    let mut i = 0usize;
    while i < entries.len()
        invariant
            i <= entries.len(),
            forall|j: int|
                0 <= j < i as int
                    ==> !(entries@[j].valid && entries@[j].handle == handle),
        decreases entries.len() - i,
    {
        let entry = &entries[i];
        if entry.valid && entry.handle == handle {
            return Some(entry.rights);
        }
        i += 1;
    }

    assert forall|j: int|
        0 <= j < entries@.len() implies !(entries@[j].valid && entries@[j].handle == handle) by {
        assert(j < i as int);
    };
    None
}

fn handle_rights_allow_duplicate_found_model(
    entries: &Vec<HandleEntryModel>,
    handle: u32,
    requested: u32,
) -> (out: bool)
    requires
        exists|i: int| 0 <= i < entries@.len() && entries@[i].valid && entries@[i].handle == handle,
    ensures
        out ==> exists|i: int|
            0 <= i < entries@.len()
                && entries@[i].valid
                && entries@[i].handle == handle
                && duplicate_rights_allowed_spec(
                    entries@[i].rights,
                    requested,
                    RIGHT_DUPLICATE,
                    RIGHT_SAME_RIGHTS,
                    RIGHTS_ALL,
                ),
{
    match handle_get_rights_model(entries, handle) {
        Some(existing) => ko_duplicate_rights_allowed(
            existing,
            requested,
            RIGHT_DUPLICATE,
            RIGHT_SAME_RIGHTS,
            RIGHTS_ALL,
        ),
        None => false,
    }
}

fn vmo_checked_end_model(offset: usize, len: usize, size: usize) -> (out: Option<usize>)
    ensures
        match out {
            Some(end) => checked_end_spec(offset as int, len as int) == Some(end as int)
                && end <= size,
            None => checked_end_spec(offset as int, len as int) == Option::<int>::None
                || match checked_end_spec(offset as int, len as int) {
                    Some(end) => end > size as int,
                    None => true,
                },
        },
{
    match ko_checked_end(offset, len) {
        Some(end) => {
            if end <= size {
                Some(end)
            } else {
                None
            }
        }
        None => None,
    }
}

fn vmo_end_page_model(offset: usize, len: usize, size: usize) -> (out: Option<usize>)
    requires
        pages_spec(size as int, PAGE_SIZE as int) <= usize::MAX as int,
    ensures
        match out {
            Some(end_page) => exists|end: int|
                checked_end_spec(offset as int, len as int) == Some(end)
                    && end <= size as int
                    && end_page as int == pages_spec(end, PAGE_SIZE as int),
            None => checked_end_spec(offset as int, len as int) == Option::<int>::None
                || match checked_end_spec(offset as int, len as int) {
                    Some(end) => end > size as int,
                    None => true,
                },
        },
{
    match vmo_checked_end_model(offset, len, size) {
        Some(end) => Some(ko_pages(end, PAGE_SIZE)),
        None => None,
    }
}

fn no_overlap_with_vmar_mappings(
    vaddr: usize,
    len: usize,
    mappings: &Vec<VmarMappingModel>,
) -> (out: bool)
    ensures
        out == no_overlap_with_vmar_mappings_spec(vaddr as int, len as int, mappings@),
{
    let mut i = 0usize;
    while i < mappings.len()
        invariant
            i <= mappings.len(),
            forall|j: int|
                0 <= j < i as int ==> !mappings@[j].valid
                    || !ranges_overlap_spec(
                        vaddr as int,
                        len as int,
                        mappings@[j].vaddr as int,
                        mappings@[j].size as int,
                    ),
        decreases mappings.len() - i,
    {
        let mapping = &mappings[i];
        if mapping.valid && ko_ranges_overlap(vaddr, len, mapping.vaddr, mapping.size) {
            return false;
        }
        i += 1;
    }

    assert forall|j: int|
        0 <= j < mappings@.len() implies !mappings@[j].valid
            || !ranges_overlap_spec(
                vaddr as int,
                len as int,
                mappings@[j].vaddr as int,
                mappings@[j].size as int,
            ) by {
        assert(j < i as int);
    };
    true
}

fn vmar_range_available_model(
    base: usize,
    size: usize,
    vaddr: usize,
    len: usize,
    mappings: &Vec<VmarMappingModel>,
) -> (out: bool)
    ensures
        out == vmar_range_available_spec(
            base as int,
            size as int,
            vaddr as int,
            len as int,
            mappings@,
        ),
{
    ko_range_within(vaddr, len, base, size) && no_overlap_with_vmar_mappings(vaddr, len, mappings)
}

fn ko_channel_message_fits(
    data_len: usize,
    handles_len: usize,
    max_data_len: usize,
    max_handles_len: usize,
) -> (out: bool)
    ensures
        out == channel_message_fits_spec(
            data_len as int,
            handles_len as int,
            max_data_len as int,
            max_handles_len as int,
        ),
{
    smros_ko_channel_message_fits_body!(data_len, handles_len, max_data_len, max_handles_len)
}

fn ko_channel_signal_state(queue_not_empty: bool, peer_closed: bool) -> (out: u32)
    ensures
        out as int == channel_signal_state_spec(queue_not_empty, peer_closed),
{
    let signals = smros_ko_channel_signal_state_body!(
        queue_not_empty,
        peer_closed,
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_PEER_CLOSED
    );

    if queue_not_empty && peer_closed {
        assert(signals == (CHANNEL_SIGNAL_READABLE | CHANNEL_SIGNAL_PEER_CLOSED));
    } else if queue_not_empty {
        assert(signals == CHANNEL_SIGNAL_READABLE);
    } else if peer_closed {
        assert(signals == CHANNEL_SIGNAL_PEER_CLOSED);
    } else {
        assert(signals == 0);
    }

    signals
}

fn ko_thread_is_runnable(state: u8) -> (out: bool)
    ensures
        out == thread_is_runnable_spec(state as int),
{
    smros_ko_thread_is_runnable_body!(state, THREAD_READY, THREAD_RUNNING)
}

fn ko_thread_is_idle(id: usize) -> (out: bool)
    ensures
        out == (id == THREAD_ID_IDLE),
{
    smros_ko_thread_is_idle_body!(id)
}

fn ko_scheduler_should_preempt(time_slice: u32, active_threads: usize) -> (out: bool)
    ensures
        out == scheduler_should_preempt_spec(time_slice as int, active_threads as int),
{
    smros_ko_scheduler_should_preempt_body!(time_slice, active_threads)
}

fn ko_scheduler_candidate_index(start: usize, attempts: usize, max_threads: usize) -> (out: usize)
    requires
        max_threads > 0,
    ensures
        out < max_threads,
{
    assert(start % max_threads < max_threads);
    assert(attempts % max_threads < max_threads);
    smros_ko_scheduler_candidate_index_body!(start, attempts, max_threads)
}

fn ko_scheduler_can_run(idx: usize, current: usize, ready: bool) -> (out: bool)
    ensures
        out == scheduler_can_run_spec(idx as int, current as int, ready),
{
    smros_ko_scheduler_can_run_body!(idx, current, ready)
}

fn ko_scheduler_cpu_allowed(has_affinity: bool, affinity: usize, cpu_id: usize) -> (out: bool)
    ensures
        out == scheduler_cpu_allowed_spec(has_affinity, affinity as int, cpu_id as int),
{
    smros_ko_scheduler_cpu_allowed_body!(has_affinity, affinity, cpu_id)
}

fn scheduler_wake_transition(state: u8) -> (out: Option<u8>)
    ensures
        match out {
            Some(next) => scheduler_wake_transition_spec(state as int) == Some(next as int),
            None => scheduler_wake_transition_spec(state as int) == Option::<int>::None,
        },
{
    smros_sched_wake_transition_body!(state, THREAD_BLOCKED, THREAD_READY)
}

fn scheduler_publish_transition(state: u8, suspended: bool) -> (out: Option<u8>)
    ensures
        match out {
            Some(next) => scheduler_publish_transition_spec(state as int, suspended)
                == Some(next as int),
            None => scheduler_publish_transition_spec(state as int, suspended)
                == Option::<int>::None,
        },
{
    smros_sched_publish_transition_body!(state, suspended, THREAD_BLOCKED, THREAD_READY)
}

fn scheduler_terminate_transition(
    id: usize,
    current: usize,
    state: u8,
    active_threads: usize,
) -> (out: Option<(bool, usize)>)
    ensures
        match out {
            Some((defer_current, next_active_threads)) =>
                scheduler_terminate_transition_spec(
                    id as int,
                    current as int,
                    state as int,
                    active_threads as int,
                ) == Some((defer_current, next_active_threads as int)),
            None => scheduler_terminate_transition_spec(
                id as int,
                current as int,
                state as int,
                active_threads as int,
            ) == Option::<(bool, int)>::None,
        },
{
    smros_sched_terminate_transition_body!(
        id,
        current,
        state,
        active_threads,
        THREAD_EMPTY,
        THREAD_TERMINATED
    )
}

fn sched_policy_from_match_flags(
    rr_match: bool,
    round_robin_match: bool,
    edf_match: bool,
    credit_match: bool,
    fair_match: bool,
) -> (out: Option<usize>)
    ensures
        match out {
            Some(policy) => sched_policy_from_match_flags_spec(
                rr_match,
                round_robin_match,
                edf_match,
                credit_match,
                fair_match,
            ) == Some(policy as int),
            None => sched_policy_from_match_flags_spec(
                rr_match,
                round_robin_match,
                edf_match,
                credit_match,
                fair_match,
            ) == Option::<int>::None,
        },
{
    smros_sched_policy_from_match_flags_body!(
        rr_match,
        round_robin_match,
        edf_match,
        credit_match,
        fair_match,
        SCHED_POLICY_RR,
        SCHED_POLICY_EDF,
        SCHED_POLICY_CREDIT,
        SCHED_POLICY_FAIR
    )
}

fn sched_task_allowed_on_cpu(
    has_affinity: bool,
    affinity: usize,
    has_cpu_filter: bool,
    cpu_id: usize,
) -> (out: bool)
    ensures
        out == sched_task_allowed_on_cpu_spec(
            has_affinity,
            affinity as int,
            has_cpu_filter,
            cpu_id as int,
        ),
{
    smros_sched_task_allowed_on_cpu_body!(has_affinity, affinity, has_cpu_filter, cpu_id)
}

fn sched_priority_better(
    candidate_priority: u8,
    best_present: bool,
    best_priority: u8,
) -> (out: bool)
    ensures
        out == sched_priority_better_spec(
            candidate_priority as int,
            best_present,
            best_priority as int,
        ),
{
    smros_sched_priority_better_body!(candidate_priority, best_present, best_priority)
}

fn sched_priority_should_preempt(
    current_priority: u8,
    best_ready_present: bool,
    best_ready_priority: u8,
) -> (out: bool)
    ensures
        out == sched_priority_should_preempt_spec(
            current_priority as int,
            best_ready_present,
            best_ready_priority as int,
        ),
{
    smros_sched_priority_should_preempt_body!(
        current_priority,
        best_ready_present,
        best_ready_priority
    )
}

fn sched_edf_better(
    candidate_deadline: u64,
    best_present: bool,
    best_deadline: u64,
) -> (out: bool)
    ensures
        out == sched_edf_better_spec(
            candidate_deadline as int,
            best_present,
            best_deadline as int,
        ),
{
    smros_sched_edf_better_body!(candidate_deadline, best_present, best_deadline)
}

fn sched_credit_better(candidate_credit: i32, best_present: bool, best_credit: i32) -> (out: bool)
    ensures
        out == sched_credit_better_spec(
            candidate_credit as int,
            best_present,
            best_credit as int,
        ),
{
    smros_sched_credit_better_body!(candidate_credit, best_present, best_credit)
}

fn sched_fair_better(
    candidate_ticks: u32,
    candidate_weight: u32,
    best_present: bool,
    best_ticks: u32,
    best_weight: u32,
) -> (out: bool)
    ensures
        out == sched_fair_better_spec(
            candidate_ticks as int,
            candidate_weight as int,
            best_present,
            best_ticks as int,
            best_weight as int,
        ),
{
    smros_sched_fair_better_body!(
        candidate_ticks,
        candidate_weight,
        best_present,
        best_ticks,
        best_weight
    )
}

fn sched_time_slice_after_tick(time_slice: u32) -> (out: u32)
    ensures
        out as int == sched_time_slice_after_tick_spec(time_slice as int),
        out <= time_slice,
{
    smros_sched_time_slice_after_tick_body!(time_slice)
}

fn sched_credit_after_tick(credit: i32) -> (out: i32)
    requires
        credit > i32::MIN,
    ensures
        out as int == sched_credit_after_tick_spec(credit as int),
        credit > 0 ==> out == credit - 1,
        credit <= 0 ==> out == credit,
{
    smros_sched_credit_after_tick_body!(credit)
}

fn sched_deadline_due(time_slice: u32, tick_count: u64, deadline_tick: u64) -> (out: bool)
    ensures
        out == sched_deadline_due_spec(
            time_slice as int,
            tick_count as int,
            deadline_tick as int,
        ),
{
    smros_sched_deadline_due_body!(time_slice, tick_count, deadline_tick)
}

fn sched_advance_deadline(deadline_tick: u64, tick_count: u64, period_ticks: u32) -> (out: u64)
    ensures
        out as int == sched_advance_deadline_spec(
            deadline_tick as int,
            tick_count as int,
            period_ticks as int,
        ),
        out >= deadline_tick || out == u64::MAX,
        out >= tick_count || out == u64::MAX,
{
    smros_sched_advance_deadline_body!(deadline_tick, tick_count, period_ticks)
}

fn sched_refill_credit(credit_cap: i32, weight: u32) -> (out: i32)
    requires
        credit_cap >= 0,
    ensures
        out as int == sched_refill_credit_spec(
            credit_cap as int,
            weight as int,
            SCHED_DEFAULT_CREDIT as int,
        ),
        out >= 1,
{
    smros_sched_refill_credit_body!(
        credit_cap,
        weight,
        SCHED_DEFAULT_CREDIT,
        SCHED_MAX_CREDIT_WEIGHT
    )
}

fn sched_should_preempt_policy(
    policy: usize,
    time_slice: u32,
    active_threads: usize,
    deadline_tick: u64,
    tick_count: u64,
    credit: i32,
) -> (out: bool)
    ensures
        out == sched_should_preempt_policy_spec(
            policy as int,
            time_slice as int,
            active_threads as int,
            deadline_tick as int,
            tick_count as int,
            credit as int,
        ),
        active_threads <= 1 ==> !out,
{
    smros_sched_should_preempt_body!(
        policy,
        SCHED_POLICY_RR,
        SCHED_POLICY_EDF,
        SCHED_POLICY_CREDIT,
        SCHED_POLICY_FAIR,
        time_slice,
        active_threads,
        deadline_tick,
        tick_count,
        credit
    )
}

fn hypervisor_name_len_valid(len: usize, max_len: usize) -> (out: bool)
    ensures
        out == hypervisor_name_len_valid_spec(len as int, max_len as int),
        out ==> len > 0,
        out ==> len <= max_len,
{
    smros_hypervisor_name_len_valid_body!(len, max_len)
}

fn hypervisor_name_byte_valid(byte: u8) -> (out: bool)
    ensures
        out == hypervisor_name_byte_valid_spec(byte as int),
{
    smros_hypervisor_name_byte_valid_body!(byte)
}

fn hypervisor_uptime_ticks(
    state: u8,
    start_tick: u64,
    last_event_tick: u64,
    now_tick: u64,
) -> (out: u64)
    ensures
        out as int == hypervisor_uptime_ticks_spec(
            state as int,
            HYPERVISOR_STATE_RUNNING as int,
            start_tick as int,
            last_event_tick as int,
            now_tick as int,
        ),
        state == HYPERVISOR_STATE_RUNNING && now_tick >= start_tick
            ==> out == now_tick - start_tick,
        state != HYPERVISOR_STATE_RUNNING && last_event_tick >= start_tick
            ==> out == last_event_tick - start_tick,
{
    smros_hypervisor_uptime_ticks_body!(
        state,
        HYPERVISOR_STATE_RUNNING,
        start_tick,
        last_event_tick,
        now_tick
    )
}

fn hypervisor_cpu_usage_percent(
    uptime: u64,
    cpu_time_slice_us: u32,
    realtime_priority: u32,
) -> (out: u32)
    requires
        realtime_priority <= 99,
    ensures
        out as int == hypervisor_cpu_usage_percent_spec(
            uptime as int,
            cpu_time_slice_us as int,
            realtime_priority as int,
        ),
        out <= 100,
        uptime == 0 ==> out == 0,
{
    smros_hypervisor_cpu_usage_percent_body!(uptime, cpu_time_slice_us, realtime_priority)
}

fn hypervisor_state_count_delta(state: u8) -> (out: (usize, usize, usize))
    ensures
        out.0 as int + out.1 as int + out.2 as int <= 1,
        out.0 as int == hypervisor_state_count_delta_spec(
            state as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_STOPPED as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).0,
        out.1 as int == hypervisor_state_count_delta_spec(
            state as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_STOPPED as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).1,
        out.2 as int == hypervisor_state_count_delta_spec(
            state as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_STOPPED as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).2,
{
    smros_hypervisor_state_count_delta_body!(
        state,
        HYPERVISOR_STATE_RUNNING,
        HYPERVISOR_STATE_STOPPED,
        HYPERVISOR_STATE_CRASHED
    )
}

fn hypervisor_crash_transition(
    restart_on_crash: bool,
    restart_count: u32,
    restart_limit: u32,
    start_tick: u64,
    tick: u64,
) -> (out: (u8, u32, u64, bool))
    ensures
        out.0 as int == hypervisor_crash_transition_spec(
            restart_on_crash,
            restart_count as int,
            restart_limit as int,
            start_tick as int,
            tick as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).0,
        out.1 as int == hypervisor_crash_transition_spec(
            restart_on_crash,
            restart_count as int,
            restart_limit as int,
            start_tick as int,
            tick as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).1,
        out.2 as int == hypervisor_crash_transition_spec(
            restart_on_crash,
            restart_count as int,
            restart_limit as int,
            start_tick as int,
            tick as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).2,
        out.3 == hypervisor_crash_transition_spec(
            restart_on_crash,
            restart_count as int,
            restart_limit as int,
            start_tick as int,
            tick as int,
            HYPERVISOR_STATE_RUNNING as int,
            HYPERVISOR_STATE_CRASHED as int,
        ).3,
        out.3 ==> out.0 == HYPERVISOR_STATE_RUNNING,
        !out.3 ==> out.0 == HYPERVISOR_STATE_CRASHED,
        out.3 ==> out.2 == tick,
        !out.3 ==> out.2 == start_tick,
{
    smros_hypervisor_crash_transition_body!(
        restart_on_crash,
        restart_count,
        restart_limit,
        start_tick,
        tick,
        HYPERVISOR_STATE_RUNNING,
        HYPERVISOR_STATE_CRASHED
    )
}

fn hypervisor_kill_transition(tick: u64) -> (out: (u8, u64, bool))
    ensures
        out.0 as int == hypervisor_kill_transition_spec(
            tick as int,
            HYPERVISOR_STATE_STOPPED as int,
        ).0,
        out.1 as int == hypervisor_kill_transition_spec(
            tick as int,
            HYPERVISOR_STATE_STOPPED as int,
        ).1,
        out.2 == hypervisor_kill_transition_spec(
            tick as int,
            HYPERVISOR_STATE_STOPPED as int,
        ).2,
        out.0 == HYPERVISOR_STATE_STOPPED,
        out.1 == tick,
        out.2,
{
    smros_hypervisor_kill_transition_body!(tick, HYPERVISOR_STATE_STOPPED)
}

fn hypervisor_saturating_inc_u32(value: u32) -> (out: u32)
    ensures
        out as int == hypervisor_saturating_inc_u32_spec(value as int),
        out >= value,
        value < u32::MAX ==> out == value + 1,
        value == u32::MAX ==> out == u32::MAX,
{
    smros_hypervisor_saturating_inc_u32_body!(value)
}

fn scheduler_pick_next_model(
    threads: &Vec<ThreadModel>,
    current: usize,
    next_thread: usize,
    active_threads: usize,
) -> (out: usize)
    requires
        threads.len() == MAX_THREADS,
        current < MAX_THREADS,
        next_thread < MAX_THREADS,
    ensures
        out < MAX_THREADS,
        active_threads <= 1 ==> out == THREAD_ID_IDLE,
        active_threads > 1 && out != THREAD_ID_IDLE ==> threads@[out as int].state == THREAD_READY,
{
    if active_threads <= 1 {
        return THREAD_ID_IDLE;
    }
    assert(active_threads > 1);
    assert(!(active_threads <= 1));

    let mut attempts = 0usize;
    while attempts < MAX_THREADS
        invariant
            attempts <= MAX_THREADS,
            threads.len() == MAX_THREADS,
            current < MAX_THREADS,
            next_thread < MAX_THREADS,
            active_threads > 1,
        decreases MAX_THREADS - attempts,
    {
        let idx = ko_scheduler_candidate_index(next_thread, attempts, MAX_THREADS);
        if ko_scheduler_can_run(idx, current, threads[idx].state == THREAD_READY) {
            return idx;
        }
        attempts += 1;
    }

    THREAD_ID_IDLE
}

fn scheduler_pick_next_for_cpu_model(
    threads: &Vec<ThreadModel>,
    current: usize,
    next_thread: usize,
    active_threads: usize,
    cpu_id: usize,
) -> (out: usize)
    requires
        threads.len() == MAX_THREADS,
        current < MAX_THREADS,
        next_thread < MAX_THREADS,
    ensures
        out < MAX_THREADS,
        active_threads <= 1 ==> out == THREAD_ID_IDLE,
        active_threads > 1 && out != THREAD_ID_IDLE ==> threads@[out as int].state == THREAD_READY,
        active_threads > 1 && out != THREAD_ID_IDLE ==> scheduler_cpu_allowed_spec(
            threads@[out as int].has_affinity,
            threads@[out as int].affinity as int,
            cpu_id as int,
        ),
{
    if active_threads <= 1 {
        return THREAD_ID_IDLE;
    }
    assert(active_threads > 1);
    assert(!(active_threads <= 1));

    let mut attempts = 0usize;
    while attempts < MAX_THREADS
        invariant
            attempts <= MAX_THREADS,
            threads.len() == MAX_THREADS,
            current < MAX_THREADS,
            next_thread < MAX_THREADS,
            active_threads > 1,
        decreases MAX_THREADS - attempts,
    {
        let idx = ko_scheduler_candidate_index(next_thread, attempts, MAX_THREADS);
        if ko_scheduler_can_run(idx, current, threads[idx].state == THREAD_READY)
            && ko_scheduler_cpu_allowed(
                threads[idx].has_affinity,
                threads[idx].affinity,
                cpu_id,
            )
        {
            return idx;
        }
        attempts += 1;
    }

    THREAD_ID_IDLE
}

proof fn types_constants_smoke()
    ensures
        MAX_HANDLES_PER_PROCESS == 1024,
        INVALID_HANDLE == 0xffff_ffff,
        PAGE_SIZE == 4096,
{
}

fn capability_rights_smoke() {
    assert(rights_valid_spec(DEFAULT_JOB_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_valid_spec(DEFAULT_PROCESS_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_valid_spec(DEFAULT_THREAD_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(!rights_valid_spec(RIGHT_SAME_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_has_spec(DEFAULT_JOB_RIGHTS, RIGHT_MANAGE_PROCESS)) by(bit_vector);
    assert(rights_has_spec(DEFAULT_JOB_RIGHTS, RIGHT_SET_POLICY)) by(bit_vector);
    assert(rights_has_spec(DEFAULT_THREAD_RIGHTS, RIGHT_DESTROY)) by(bit_vector);
    assert(rights_has_spec(DEFAULT_PROCESS_RIGHTS, RIGHT_MANAGE_THREAD)) by(bit_vector);
    assert(!rights_has_spec(DEFAULT_THREAD_RIGHTS, RIGHT_MANAGE_JOB)) by(bit_vector);
    assert(rights_subset_spec(RIGHT_READ | RIGHT_WRITE, DEFAULT_PROCESS_RIGHTS)) by(bit_vector);
    assert(!rights_subset_spec(RIGHT_MANAGE_JOB, DEFAULT_PROCESS_RIGHTS)) by(bit_vector);

    let same = ko_duplicate_rights_allowed(
        DEFAULT_PROCESS_RIGHTS,
        RIGHT_SAME_RIGHTS,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );
    let subset = ko_duplicate_rights_allowed(
        DEFAULT_PROCESS_RIGHTS,
        RIGHT_READ | RIGHT_WRITE,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );
    let escalation = ko_duplicate_rights_allowed(
        DEFAULT_THREAD_RIGHTS,
        RIGHT_MANAGE_JOB,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );
    let no_duplicate_cap = ko_duplicate_rights_allowed(
        DEFAULT_THREAD_RIGHTS & !RIGHT_DUPLICATE,
        RIGHT_READ,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );
    let replace_without_duplicate = ko_replace_rights_allowed(
        DEFAULT_THREAD_RIGHTS & !RIGHT_DUPLICATE,
        RIGHT_READ,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );
    let replace_escalation = ko_replace_rights_allowed(
        DEFAULT_THREAD_RIGHTS,
        RIGHT_MANAGE_JOB,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    );

    assert(duplicate_rights_allowed_spec(
        DEFAULT_PROCESS_RIGHTS,
        RIGHT_SAME_RIGHTS,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(duplicate_rights_allowed_spec(
        DEFAULT_PROCESS_RIGHTS,
        RIGHT_READ | RIGHT_WRITE,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(!duplicate_rights_allowed_spec(
        DEFAULT_THREAD_RIGHTS,
        RIGHT_MANAGE_JOB,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(!duplicate_rights_allowed_spec(
        DEFAULT_THREAD_RIGHTS & !RIGHT_DUPLICATE,
        RIGHT_READ,
        RIGHT_DUPLICATE,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(replace_rights_allowed_spec(
        DEFAULT_THREAD_RIGHTS & !RIGHT_DUPLICATE,
        RIGHT_READ,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(!replace_rights_allowed_spec(
        DEFAULT_THREAD_RIGHTS,
        RIGHT_MANAGE_JOB,
        RIGHT_SAME_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);

    assert(same);
    assert(subset);
    assert(!escalation);
    assert(!no_duplicate_cap);
    assert(replace_without_duplicate);
    assert(!replace_escalation);
}

proof fn vmo_checked_end_rejects_overflow(offset: int, len: int, size: int)
    requires
        0 <= offset,
        0 <= len,
        0 <= size,
        offset > usize::MAX as int - len,
    ensures
        checked_end_spec(offset, len) == Option::<int>::None,
{
}

proof fn vmar_overlap_is_symmetric(start_a: int, len_a: int, start_b: int, len_b: int)
    requires
        0 <= start_a,
        0 <= len_a,
        0 <= start_b,
        0 <= len_b,
    ensures
        ranges_overlap_spec(start_a, len_a, start_b, len_b)
            == ranges_overlap_spec(start_b, len_b, start_a, len_a),
{
}

proof fn channel_limits_smoke() {
    assert(channel_message_fits_spec(
        MAX_CHANNEL_MSG_SIZE as int,
        MAX_CHANNEL_MSG_HANDLES as int,
        MAX_CHANNEL_MSG_SIZE as int,
        MAX_CHANNEL_MSG_HANDLES as int,
    ));
    assert(!channel_message_fits_spec(
        MAX_CHANNEL_MSG_SIZE as int + 1,
        0,
        MAX_CHANNEL_MSG_SIZE as int,
        MAX_CHANNEL_MSG_HANDLES as int,
    ));
}

proof fn thread_state_smoke() {
    assert(thread_is_runnable_spec(THREAD_READY as int));
    assert(thread_is_runnable_spec(THREAD_RUNNING as int));
    assert(!thread_is_runnable_spec(THREAD_EMPTY as int));
    assert(!thread_is_runnable_spec(THREAD_BLOCKED as int));
    assert(!thread_is_runnable_spec(THREAD_TERMINATED as int));
}

fn scheduler_smoke() {
    assert(scheduler_should_preempt_spec(0, 2));
    assert(!scheduler_should_preempt_spec(1, 2));
    assert(!scheduler_should_preempt_spec(0, 1));
    assert(scheduler_can_run_spec(1, 2, true));
    assert(!scheduler_can_run_spec(0, 2, true));

    let wake_blocked = scheduler_wake_transition(THREAD_BLOCKED);
    let wake_empty = scheduler_wake_transition(THREAD_EMPTY);
    let wake_ready = scheduler_wake_transition(THREAD_READY);
    let wake_running = scheduler_wake_transition(THREAD_RUNNING);
    let wake_terminated = scheduler_wake_transition(THREAD_TERMINATED);
    let publish_blocked = scheduler_publish_transition(THREAD_BLOCKED, true);
    let publish_not_suspended = scheduler_publish_transition(THREAD_BLOCKED, false);
    let publish_running = scheduler_publish_transition(THREAD_RUNNING, true);
    let terminate_current = scheduler_terminate_transition(2, 2, THREAD_RUNNING, 2);
    let terminate_other = scheduler_terminate_transition(2, 1, THREAD_BLOCKED, 3);
    let terminate_idle = scheduler_terminate_transition(0, 1, THREAD_READY, 2);
    let terminate_empty = scheduler_terminate_transition(2, 1, THREAD_EMPTY, 2);
    let terminate_terminated = scheduler_terminate_transition(2, 1, THREAD_TERMINATED, 2);
    let terminate_last = scheduler_terminate_transition(2, 2, THREAD_RUNNING, 1);

    assert(wake_blocked == Some(THREAD_READY));
    assert(wake_empty == Option::<u8>::None);
    assert(wake_ready == Option::<u8>::None);
    assert(wake_running == Option::<u8>::None);
    assert(wake_terminated == Option::<u8>::None);
    assert(publish_blocked == Some(THREAD_READY));
    assert(publish_not_suspended == Option::<u8>::None);
    assert(publish_running == Option::<u8>::None);
    assert(terminate_current == Some((true, 1usize)));
    assert(terminate_other == Some((false, 2usize)));
    assert(terminate_idle == Option::<(bool, usize)>::None);
    assert(terminate_empty == Option::<(bool, usize)>::None);
    assert(terminate_terminated == Option::<(bool, usize)>::None);
    assert(terminate_last == Option::<(bool, usize)>::None);
}

fn fifo_option_masks_smoke() {
    assert(fifo_options_valid_spec(0, FIFO_CREATE_OPTIONS_MASK)) by(bit_vector);
    assert(!fifo_options_valid_spec(1, FIFO_CREATE_OPTIONS_MASK)) by(bit_vector);

    let empty = fifo_options_valid(0, FIFO_CREATE_OPTIONS_MASK);
    let non_empty = fifo_options_valid(1, FIFO_CREATE_OPTIONS_MASK);

    assert(empty);
    assert(!non_empty);
}

fn fifo_transfer_smoke() {
    let zero_count = fifo_transfer_bytes(usize::MAX, 0);

    assert(zero_count == Option::<usize>::Some(0));
}

fn fifo_capacity_smoke() {
    let invalid_zero_count = fifo_capacity_valid(
        0,
        FIFO_MAX_ELEM_SIZE,
        FIFO_MAX_ELEMS,
        FIFO_MAX_ELEM_SIZE,
        FIFO_BUFFER_SIZE,
    );
    let invalid_large_count = fifo_capacity_valid(
        FIFO_MAX_ELEMS + 1,
        FIFO_MAX_ELEM_SIZE,
        FIFO_MAX_ELEMS,
        FIFO_MAX_ELEM_SIZE,
        FIFO_BUFFER_SIZE,
    );
    let wrapped_index = fifo_ring_index(FIFO_MAX_ELEMS - 1, 1, FIFO_MAX_ELEMS);
    let empty_remaining = fifo_remaining_capacity(0, FIFO_MAX_ELEMS);
    let full_remaining = fifo_remaining_capacity(FIFO_MAX_ELEMS, FIFO_MAX_ELEMS);
    let partial_min = fifo_min_count(8, FIFO_MAX_ELEMS);

    assert(!invalid_zero_count);
    assert(!invalid_large_count);
    assert(wrapped_index < FIFO_MAX_ELEMS);
    assert(empty_remaining == FIFO_MAX_ELEMS);
    assert(full_remaining == 0);
    assert(partial_min == 8);
}

fn fifo_signal_smoke() {
    let read_empty = fifo_refresh_read_signals(CHANNEL_SIGNAL_READABLE, 0, CHANNEL_SIGNAL_READABLE);
    let read_ready = fifo_refresh_read_signals(0, 1, CHANNEL_SIGNAL_READABLE);
    let write_full = fifo_refresh_write_signals(CHANNEL_SIGNAL_WRITABLE, 0, CHANNEL_SIGNAL_WRITABLE);
    let write_ready = fifo_refresh_write_signals(0, 1, CHANNEL_SIGNAL_WRITABLE);

    assert(read_empty == fifo_refresh_read_signals_spec(
        CHANNEL_SIGNAL_READABLE,
        0,
        CHANNEL_SIGNAL_READABLE,
    ));
    assert(read_ready == fifo_refresh_read_signals_spec(
        0,
        1,
        CHANNEL_SIGNAL_READABLE,
    ));
    assert(write_full == fifo_refresh_write_signals_spec(
        CHANNEL_SIGNAL_WRITABLE,
        0,
        CHANNEL_SIGNAL_WRITABLE,
    ));
    assert(write_ready == fifo_refresh_write_signals_spec(
        0,
        1,
        CHANNEL_SIGNAL_WRITABLE,
    ));
}

fn futex_helper_smoke() {
    let valid_ptr = futex_ptr_valid(0x1000, FUTEX_ALIGN);
    let null_ptr = futex_ptr_valid(0, FUTEX_ALIGN);
    let unaligned_ptr = futex_ptr_valid(0x1001, FUTEX_ALIGN);
    let value_match = futex_value_matches(7, 7);
    let value_mismatch = futex_value_matches(7, 8);
    let small_min = futex_min_count(2, 5);
    let capped_min = futex_min_count(8, 3);
    let add_small = futex_saturating_add(2, 3);
    let add_overflow = futex_saturating_add(u32::MAX, 1);

    assert(valid_ptr);
    assert(!null_ptr);
    assert(!unaligned_ptr);
    assert(value_match);
    assert(!value_mismatch);
    assert(small_min == 2);
    assert(capped_min == 3);
    assert(add_small == 5);
    assert(add_overflow == u32::MAX);
}

fn port_option_masks_smoke() {
    assert(port_options_valid_spec(0, PORT_CREATE_OPTIONS_MASK)) by(bit_vector);
    assert(!port_options_valid_spec(1, PORT_CREATE_OPTIONS_MASK)) by(bit_vector);
    assert(port_wait_async_options_valid_spec(
        0,
        WAIT_ASYNC_OPTIONS_MASK,
        WAIT_ASYNC_TIMESTAMP,
        WAIT_ASYNC_BOOT_TIMESTAMP,
    )) by(bit_vector);
    assert(port_wait_async_options_valid_spec(
        WAIT_ASYNC_EDGE,
        WAIT_ASYNC_OPTIONS_MASK,
        WAIT_ASYNC_TIMESTAMP,
        WAIT_ASYNC_BOOT_TIMESTAMP,
    )) by(bit_vector);
    assert(!port_wait_async_options_valid_spec(
        WAIT_ASYNC_TIMESTAMP | WAIT_ASYNC_BOOT_TIMESTAMP,
        WAIT_ASYNC_OPTIONS_MASK,
        WAIT_ASYNC_TIMESTAMP,
        WAIT_ASYNC_BOOT_TIMESTAMP,
    )) by(bit_vector);

    let create_empty = port_options_valid(0, PORT_CREATE_OPTIONS_MASK);
    let create_bad = port_options_valid(1, PORT_CREATE_OPTIONS_MASK);
    let async_edge = port_wait_async_options_valid(
        WAIT_ASYNC_EDGE,
        WAIT_ASYNC_OPTIONS_MASK,
        WAIT_ASYNC_TIMESTAMP,
        WAIT_ASYNC_BOOT_TIMESTAMP,
    );
    let async_bad_timestamp_pair = port_wait_async_options_valid(
        WAIT_ASYNC_TIMESTAMP | WAIT_ASYNC_BOOT_TIMESTAMP,
        WAIT_ASYNC_OPTIONS_MASK,
        WAIT_ASYNC_TIMESTAMP,
        WAIT_ASYNC_BOOT_TIMESTAMP,
    );

    assert(create_empty);
    assert(!create_bad);
    assert(async_edge);
    assert(!async_bad_timestamp_pair);
}

fn port_packet_and_queue_smoke() {
    let valid_packet = port_packet_ptr_valid(0x1000, PORT_PACKET_SIZE);
    let null_packet = port_packet_ptr_valid(0, PORT_PACKET_SIZE);
    let zero_sized_packet = port_packet_ptr_valid(0x1000, 0);
    let queue_empty = port_queue_has_space(0, PORT_QUEUE_CAPACITY);
    let queue_last_slot = port_queue_has_space(PORT_QUEUE_CAPACITY - 1, PORT_QUEUE_CAPACITY);
    let queue_full = port_queue_has_space(PORT_QUEUE_CAPACITY, PORT_QUEUE_CAPACITY);

    assert(valid_packet);
    assert(!null_packet);
    assert(!zero_sized_packet);
    assert(queue_empty);
    assert(queue_last_slot);
    assert(!queue_full);
}

fn port_signal_smoke() {
    let any_signal = port_signal_packet_allowed(0, 0);
    let matched_signal = port_signal_packet_allowed(CHANNEL_SIGNAL_READABLE, CHANNEL_SIGNAL_READABLE);
    let missed_signal = port_signal_packet_allowed(0, CHANNEL_SIGNAL_READABLE);
    let level_ready = port_observer_should_queue(
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
        false,
    );
    let edge_ready = port_observer_should_queue(
        0,
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
        true,
    );
    let edge_already_ready = port_observer_should_queue(
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
        true,
    );

    assert(any_signal);
    assert(port_signal_packet_allowed_spec(
        CHANNEL_SIGNAL_READABLE,
        CHANNEL_SIGNAL_READABLE,
    )) by(bit_vector);
    assert(!port_signal_packet_allowed_spec(0, CHANNEL_SIGNAL_READABLE)) by(bit_vector);
    assert(matched_signal
        == port_signal_packet_allowed_spec(CHANNEL_SIGNAL_READABLE, CHANNEL_SIGNAL_READABLE));
    assert(missed_signal == port_signal_packet_allowed_spec(0, CHANNEL_SIGNAL_READABLE));
    assert(matched_signal);
    assert(!missed_signal);
    assert(level_ready);
    assert(edge_ready);
    assert(!edge_already_ready);
}

fn socket_option_masks_smoke() {
    assert(socket_options_valid_spec(0, SOCKET_CREATE_MASK)) by(bit_vector);
    assert(socket_options_valid_spec(SOCKET_DATAGRAM, SOCKET_CREATE_MASK)) by(bit_vector);
    assert(!socket_options_valid_spec(SOCKET_PEEK, SOCKET_CREATE_MASK)) by(bit_vector);
    assert(socket_options_valid_spec(0, SOCKET_READ_OPTIONS_MASK)) by(bit_vector);
    assert(socket_options_valid_spec(SOCKET_PEEK, SOCKET_READ_OPTIONS_MASK)) by(bit_vector);
    assert(!socket_options_valid_spec(SOCKET_DATAGRAM, SOCKET_READ_OPTIONS_MASK)) by(bit_vector);
    assert(socket_mask_options_spec(
        SOCKET_SHUTDOWN_READ | SOCKET_SHUTDOWN_WRITE | SOCKET_PEEK,
        SOCKET_SHUTDOWN_MASK,
    ) == SOCKET_SHUTDOWN_MASK) by(bit_vector);

    let create_empty = socket_options_valid(0, SOCKET_CREATE_MASK);
    let create_datagram = socket_options_valid(SOCKET_DATAGRAM, SOCKET_CREATE_MASK);
    let create_peek = socket_options_valid(SOCKET_PEEK, SOCKET_CREATE_MASK);
    let read_empty = socket_options_valid(0, SOCKET_READ_OPTIONS_MASK);
    let read_peek = socket_options_valid(SOCKET_PEEK, SOCKET_READ_OPTIONS_MASK);
    let read_datagram = socket_options_valid(SOCKET_DATAGRAM, SOCKET_READ_OPTIONS_MASK);
    let shutdown_masked = socket_mask_options(
        SOCKET_SHUTDOWN_READ | SOCKET_SHUTDOWN_WRITE | SOCKET_PEEK,
        SOCKET_SHUTDOWN_MASK,
    );

    assert(create_empty);
    assert(create_datagram);
    assert(!create_peek);
    assert(read_empty);
    assert(read_peek);
    assert(!read_datagram);
    assert(shutdown_masked == SOCKET_SHUTDOWN_MASK);
}

fn socket_threshold_smoke() {
    let socket_size = SOCKET_SIZE;
    let before_full = SOCKET_SIZE - 1;
    let zero_threshold = socket_threshold_met(0, SOCKET_SIZE);
    let exact_threshold = socket_threshold_met(1, 1);
    let threshold_with_space = socket_threshold_met(1, SOCKET_SIZE);
    let threshold_before_full = socket_threshold_met(socket_size, before_full);

    assert(!zero_threshold);
    assert(exact_threshold);
    assert(threshold_with_space);
    assert(!threshold_before_full);
}

fn socket_capacity_smoke() {
    let socket_size = SOCKET_SIZE;
    let over_socket_size = SOCKET_SIZE + 1;
    let last_socket_index = SOCKET_SIZE - 1;
    let empty_remaining = socket_remaining_capacity(0, SOCKET_SIZE);
    let full_remaining = socket_remaining_capacity(SOCKET_SIZE, SOCKET_SIZE);
    let overfull_remaining = socket_remaining_capacity(over_socket_size, socket_size);
    let small_min = socket_min_count(9, SOCKET_SIZE);
    let capped_min = socket_min_count(over_socket_size, socket_size);
    let wrapped_index = socket_ring_index(last_socket_index, 1, socket_size);

    assert(empty_remaining == SOCKET_SIZE);
    assert(full_remaining == 0);
    assert(overfull_remaining == 0);
    assert(small_min == 9);
    assert(capped_min == socket_size);
    assert(wrapped_index < socket_size);
}

fn socket_signal_smoke() {
    assert(CHANNEL_SIGNAL_READABLE & SOCKET_SIGNAL_READ_THRESHOLD == 0) by(bit_vector);
    assert(CHANNEL_SIGNAL_WRITABLE & SOCKET_SIGNAL_WRITE_THRESHOLD == 0) by(bit_vector);

    let read_empty = socket_refresh_read_signals(
        CHANNEL_SIGNAL_READABLE | SOCKET_SIGNAL_READ_THRESHOLD,
        0,
        1,
        CHANNEL_SIGNAL_READABLE,
        SOCKET_SIGNAL_READ_THRESHOLD,
    );
    assert(read_empty
        == socket_refresh_read_signals_spec(
            CHANNEL_SIGNAL_READABLE | SOCKET_SIGNAL_READ_THRESHOLD,
            0,
            1,
            CHANNEL_SIGNAL_READABLE,
            SOCKET_SIGNAL_READ_THRESHOLD,
        ));
    assert(read_empty
        == socket_refresh_read_signals_spec(
            CHANNEL_SIGNAL_READABLE | SOCKET_SIGNAL_READ_THRESHOLD,
            0,
            1,
            CHANNEL_SIGNAL_READABLE,
            SOCKET_SIGNAL_READ_THRESHOLD,
        ));

    let read_ready = socket_refresh_read_signals(
        0,
        2,
        1,
        CHANNEL_SIGNAL_READABLE,
        SOCKET_SIGNAL_READ_THRESHOLD,
    );
    assert(read_ready
        == socket_refresh_read_signals_spec(
            0,
            2,
            1,
            CHANNEL_SIGNAL_READABLE,
            SOCKET_SIGNAL_READ_THRESHOLD,
        ));
    assert(read_ready
        == socket_refresh_read_signals_spec(
            0,
            2,
            1,
            CHANNEL_SIGNAL_READABLE,
            SOCKET_SIGNAL_READ_THRESHOLD,
        ));

    let write_blocked = socket_refresh_write_signals(
        CHANNEL_SIGNAL_WRITABLE | SOCKET_SIGNAL_WRITE_THRESHOLD,
        true,
        SOCKET_SIZE,
        1,
        CHANNEL_SIGNAL_WRITABLE,
        SOCKET_SIGNAL_WRITE_THRESHOLD,
    );
    assert(write_blocked
        == socket_refresh_write_signals_spec(
            CHANNEL_SIGNAL_WRITABLE | SOCKET_SIGNAL_WRITE_THRESHOLD,
            true,
            SOCKET_SIZE as int,
            1,
            CHANNEL_SIGNAL_WRITABLE,
            SOCKET_SIGNAL_WRITE_THRESHOLD,
        ));
    assert(write_blocked
        == socket_refresh_write_signals_spec(
            CHANNEL_SIGNAL_WRITABLE | SOCKET_SIGNAL_WRITE_THRESHOLD,
            true,
            SOCKET_SIZE as int,
            1,
            CHANNEL_SIGNAL_WRITABLE,
            SOCKET_SIGNAL_WRITE_THRESHOLD,
        ));

    let write_ready = socket_refresh_write_signals(
        0,
        false,
        SOCKET_SIZE,
        1,
        CHANNEL_SIGNAL_WRITABLE,
        SOCKET_SIGNAL_WRITE_THRESHOLD,
    );
    assert(write_ready
        == socket_refresh_write_signals_spec(
            0,
            false,
            SOCKET_SIZE as int,
            1,
            CHANNEL_SIGNAL_WRITABLE,
            SOCKET_SIGNAL_WRITE_THRESHOLD,
        ));
    assert(write_ready
        == socket_refresh_write_signals_spec(
            0,
            false,
            SOCKET_SIZE as int,
            1,
            CHANNEL_SIGNAL_WRITABLE,
            SOCKET_SIGNAL_WRITE_THRESHOLD,
        ));
}

fn process_right_profile_smoke() {
    let trusted_valid = ko_process_right_profile_valid(
        DEFAULT_PROCESS_RIGHTS,
        DEFAULT_VMAR_RIGHTS,
        DEFAULT_JOB_RIGHTS,
        DEFAULT_THREAD_RIGHTS,
        RIGHTS_ALL,
    );
    let sandbox_valid = ko_process_right_profile_valid(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
        RIGHTS_ALL,
    );
    let sandbox_restricted = ko_process_right_profile_is_restricted(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
    );

    assert(rights_valid_spec(DEFAULT_PROCESS_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_valid_spec(DEFAULT_VMAR_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_valid_spec(DEFAULT_JOB_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(rights_valid_spec(DEFAULT_THREAD_RIGHTS, RIGHTS_ALL)) by(bit_vector);
    assert(process_right_profile_valid_spec(
        DEFAULT_PROCESS_RIGHTS,
        DEFAULT_VMAR_RIGHTS,
        DEFAULT_JOB_RIGHTS,
        DEFAULT_THREAD_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(process_right_profile_valid_spec(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(process_right_profile_is_restricted_spec(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
    )) by(bit_vector);
    assert(trusted_valid);
    assert(sandbox_valid);
    assert(sandbox_restricted);
}

fn boot_process_right_config_smoke() {
    let shape_ok = ko_boot_process_right_config_shape(
        PROCESS_RIGHT_CONFIG_JSON_ENTRY_COUNT,
        MAX_PROCESS_RIGHT_CONFIG_ENTRIES,
    );

    assert(boot_process_right_config_shape_spec(
        PROCESS_RIGHT_CONFIG_JSON_ENTRY_COUNT as int,
        MAX_PROCESS_RIGHT_CONFIG_ENTRIES as int,
    ));
    assert(process_right_profile_valid_spec(
        DEFAULT_PROCESS_RIGHTS,
        DEFAULT_VMAR_RIGHTS,
        DEFAULT_JOB_RIGHTS,
        DEFAULT_THREAD_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(process_right_profile_valid_spec(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
        RIGHTS_ALL,
    )) by(bit_vector);
    assert(process_right_profile_is_restricted_spec(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
    )) by(bit_vector);

    let trusted_valid = ko_process_right_profile_valid(
        DEFAULT_PROCESS_RIGHTS,
        DEFAULT_VMAR_RIGHTS,
        DEFAULT_JOB_RIGHTS,
        DEFAULT_THREAD_RIGHTS,
        RIGHTS_ALL,
    );
    let sandbox_valid = ko_process_right_profile_valid(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
        RIGHTS_ALL,
    );
    let sandbox_restricted = ko_process_right_profile_is_restricted(
        SANDBOX_PROCESS_RIGHTS,
        SANDBOX_ROOT_VMAR_RIGHTS,
        SANDBOX_JOB_RIGHTS,
        SANDBOX_THREAD_RIGHTS,
    );
    let install_allowed = ko_json_process_right_config_install_allowed(
        PROCESS_RIGHT_CONFIG_JSON_ENTRY_COUNT,
        MAX_PROCESS_RIGHT_CONFIG_ENTRIES,
        trusted_valid,
        sandbox_valid,
        sandbox_restricted,
    );

    assert(shape_ok);
    assert(trusted_valid);
    assert(sandbox_valid);
    assert(sandbox_restricted);
    assert(install_allowed);
}

fn log_level_smoke() {
    let raw_debug = log_level_from_raw(LOG_LEVEL_DEBUG);
    let raw_info = log_level_from_raw(LOG_LEVEL_INFO);
    let raw_warning = log_level_from_raw(LOG_LEVEL_WARNING);
    let raw_err = log_level_from_raw(LOG_LEVEL_ERR);
    let raw_fatal = log_level_from_raw(LOG_LEVEL_FATAL);
    let raw_unknown = log_level_from_raw(usize::MAX);

    assert(raw_debug == LOG_LEVEL_DEBUG);
    assert(raw_info == LOG_LEVEL_INFO);
    assert(raw_warning == LOG_LEVEL_WARNING);
    assert(raw_err == LOG_LEVEL_ERR);
    assert(raw_fatal == LOG_LEVEL_FATAL);
    assert(raw_unknown == LOG_LEVEL_INFO);

    let debug_at_info = log_should_log(LOG_LEVEL_DEBUG, LOG_LEVEL_INFO);
    let info_at_info = log_should_log(LOG_LEVEL_INFO, LOG_LEVEL_INFO);
    let fatal_at_info = log_should_log(LOG_LEVEL_FATAL, LOG_LEVEL_INFO);
    let warning_at_err = log_should_log(LOG_LEVEL_WARNING, LOG_LEVEL_ERR);
    let err_at_warning = log_should_log(LOG_LEVEL_ERR, LOG_LEVEL_WARNING);

    assert(!debug_at_info);
    assert(info_at_info);
    assert(fatal_at_info);
    assert(!warning_at_err);
    assert(err_at_warning);

    let parsed_debug = log_level_from_match_flags(true, false, false, false, false, false, false);
    let parsed_info = log_level_from_match_flags(false, true, false, false, false, false, false);
    let parsed_warning =
        log_level_from_match_flags(false, false, true, false, false, false, false);
    let parsed_warn = log_level_from_match_flags(false, false, false, true, false, false, false);
    let parsed_err = log_level_from_match_flags(false, false, false, false, true, false, false);
    let parsed_error = log_level_from_match_flags(false, false, false, false, false, true, false);
    let parsed_fatal = log_level_from_match_flags(false, false, false, false, false, false, true);
    let parsed_none = log_level_from_match_flags(false, false, false, false, false, false, false);

    assert(parsed_debug == Option::<usize>::Some(LOG_LEVEL_DEBUG));
    assert(parsed_info == Option::<usize>::Some(LOG_LEVEL_INFO));
    assert(parsed_warning == Option::<usize>::Some(LOG_LEVEL_WARNING));
    assert(parsed_warn == Option::<usize>::Some(LOG_LEVEL_WARNING));
    assert(parsed_err == Option::<usize>::Some(LOG_LEVEL_ERR));
    assert(parsed_error == Option::<usize>::Some(LOG_LEVEL_ERR));
    assert(parsed_fatal == Option::<usize>::Some(LOG_LEVEL_FATAL));
    assert(parsed_none == Option::<usize>::None);

    let debug_precedes_fatal =
        log_level_from_match_flags(true, false, false, false, false, false, true);
    let info_precedes_warning =
        log_level_from_match_flags(false, true, true, false, false, false, false);

    assert(debug_precedes_fatal == Option::<usize>::Some(LOG_LEVEL_DEBUG));
    assert(info_precedes_warning == Option::<usize>::Some(LOG_LEVEL_INFO));
}

fn scheduler_policy_smoke() {
    let parsed_rr = sched_policy_from_match_flags(true, false, false, false, false);
    let parsed_round_robin = sched_policy_from_match_flags(false, true, false, false, false);
    let parsed_edf = sched_policy_from_match_flags(false, false, true, false, false);
    let parsed_credit = sched_policy_from_match_flags(false, false, false, true, false);
    let parsed_fair = sched_policy_from_match_flags(false, false, false, false, true);
    let parsed_none = sched_policy_from_match_flags(false, false, false, false, false);
    let rr_precedes_edf = sched_policy_from_match_flags(true, false, true, false, false);
    let edf_precedes_credit = sched_policy_from_match_flags(false, false, true, true, false);
    let credit_precedes_fair = sched_policy_from_match_flags(false, false, false, true, true);

    assert(parsed_rr == Option::<usize>::Some(SCHED_POLICY_RR));
    assert(parsed_round_robin == Option::<usize>::Some(SCHED_POLICY_RR));
    assert(parsed_edf == Option::<usize>::Some(SCHED_POLICY_EDF));
    assert(parsed_credit == Option::<usize>::Some(SCHED_POLICY_CREDIT));
    assert(parsed_fair == Option::<usize>::Some(SCHED_POLICY_FAIR));
    assert(parsed_none == Option::<usize>::None);
    assert(rr_precedes_edf == Option::<usize>::Some(SCHED_POLICY_RR));
    assert(edf_precedes_credit == Option::<usize>::Some(SCHED_POLICY_EDF));
    assert(credit_precedes_fair == Option::<usize>::Some(SCHED_POLICY_CREDIT));

    let any_cpu = sched_task_allowed_on_cpu(true, 1, false, 0);
    let matching_cpu = sched_task_allowed_on_cpu(true, 1, true, 1);
    let wrong_cpu = sched_task_allowed_on_cpu(true, 1, true, 0);
    let no_affinity = sched_task_allowed_on_cpu(false, 0, true, 3);

    assert(any_cpu);
    assert(matching_cpu);
    assert(!wrong_cpu);
    assert(no_affinity);

    let first_priority = sched_priority_better(1, false, 0);
    let higher_priority = sched_priority_better(5, true, 3);
    let equal_priority = sched_priority_better(3, true, 3);
    let lower_priority = sched_priority_better(2, true, 3);
    let priority_preempts = sched_priority_should_preempt(3, true, 5);
    let equal_priority_does_not_preempt = sched_priority_should_preempt(5, true, 5);
    let no_ready_priority_does_not_preempt = sched_priority_should_preempt(3, false, 9);

    assert(first_priority);
    assert(higher_priority);
    assert(!equal_priority);
    assert(!lower_priority);
    assert(priority_preempts);
    assert(!equal_priority_does_not_preempt);
    assert(!no_ready_priority_does_not_preempt);

    let first_edf = sched_edf_better(40, false, u64::MAX);
    let earlier_edf = sched_edf_better(30, true, 40);
    let later_edf = sched_edf_better(50, true, 40);
    let first_credit = sched_credit_better(10, false, i32::MIN);
    let higher_credit = sched_credit_better(80, true, 10);
    let lower_credit = sched_credit_better(5, true, 10);
    let first_fair = sched_fair_better(100, 1, false, 0, 1);
    let weighted_fair = sched_fair_better(20, 5, true, 12, 1);
    let unfair = sched_fair_better(18, 1, true, 20, 5);

    assert(first_edf);
    assert(earlier_edf);
    assert(!later_edf);
    assert(first_credit);
    assert(higher_credit);
    assert(!lower_credit);
    assert(first_fair);
    assert(weighted_fair);
    assert(!unfair);
}

fn scheduler_tick_accounting_smoke() {
    let slice_zero = sched_time_slice_after_tick(0);
    let slice_next = sched_time_slice_after_tick(7);
    let credit_zero = sched_credit_after_tick(0);
    let credit_negative = sched_credit_after_tick(-3);
    let credit_next = sched_credit_after_tick(5);

    assert(slice_zero == 0);
    assert(slice_next == 6);
    assert(credit_zero == 0);
    assert(credit_negative == -3);
    assert(credit_next == 4);

    let due_by_slice = sched_deadline_due(0, 10, 20);
    let due_by_deadline = sched_deadline_due(3, 20, 20);
    let not_due = sched_deadline_due(3, 19, 20);

    assert(due_by_slice);
    assert(due_by_deadline);
    assert(!not_due);

    let advanced_from_deadline = sched_advance_deadline(50, 10, 5);
    let advanced_from_tick = sched_advance_deadline(10, 50, 5);
    let advanced_zero_period = sched_advance_deadline(10, 50, 0);
    let saturated = sched_advance_deadline(u64::MAX, 10, 5);

    assert(advanced_from_deadline == 55);
    assert(advanced_from_tick == 55);
    assert(advanced_zero_period == 51);
    assert(saturated == u64::MAX);

    let refill_cap = sched_refill_credit(250, 1);
    let refill_weight = sched_refill_credit(50, 3);
    let refill_min = sched_refill_credit(0, 0);
    let refill_saturated = sched_refill_credit(0, u32::MAX);

    assert(sched_refill_credit_spec(250, 1, SCHED_DEFAULT_CREDIT as int) == 250) by(nonlinear_arith);
    assert(sched_refill_credit_spec(50, 3, SCHED_DEFAULT_CREDIT as int) == 300) by(nonlinear_arith);
    assert(sched_refill_credit_spec(0, 0, SCHED_DEFAULT_CREDIT as int) == 1) by(nonlinear_arith);
    assert(sched_refill_credit_spec(0, u32::MAX as int, SCHED_DEFAULT_CREDIT as int) == i32::MAX as int) by(nonlinear_arith);
    assert(refill_cap == 250);
    assert(refill_weight == 300);
    assert(refill_min == 1);
    assert(refill_saturated == i32::MAX);
}

fn scheduler_preemption_policy_smoke() {
    let rr_slice_left = sched_should_preempt_policy(SCHED_POLICY_RR, 1, 2, 0, 0, 0);
    let rr_slice_done = sched_should_preempt_policy(SCHED_POLICY_RR, 0, 2, 0, 0, 0);
    let rr_single = sched_should_preempt_policy(SCHED_POLICY_RR, 0, 1, 0, 0, 0);
    let edf_due = sched_should_preempt_policy(SCHED_POLICY_EDF, 3, 2, 10, 10, 1);
    let edf_slice_done = sched_should_preempt_policy(SCHED_POLICY_EDF, 0, 2, 99, 10, 1);
    let edf_not_due = sched_should_preempt_policy(SCHED_POLICY_EDF, 3, 2, 11, 10, 1);
    let credit_empty = sched_should_preempt_policy(SCHED_POLICY_CREDIT, 3, 2, 0, 0, 0);
    let credit_slice_done = sched_should_preempt_policy(SCHED_POLICY_CREDIT, 0, 2, 0, 0, 3);
    let credit_ready = sched_should_preempt_policy(SCHED_POLICY_CREDIT, 3, 2, 0, 0, 3);
    let fair_slice_done = sched_should_preempt_policy(SCHED_POLICY_FAIR, 0, 2, 0, 0, 3);
    let fair_slice_left = sched_should_preempt_policy(SCHED_POLICY_FAIR, 3, 2, 0, 0, 3);

    assert(!rr_slice_left);
    assert(rr_slice_done);
    assert(!rr_single);
    assert(edf_due);
    assert(edf_slice_done);
    assert(!edf_not_due);
    assert(credit_empty);
    assert(credit_slice_done);
    assert(!credit_ready);
    assert(fair_slice_done);
    assert(!fair_slice_left);
}

fn hypervisor_name_policy_smoke() {
    let empty = hypervisor_name_len_valid(0, HYPERVISOR_VM_NAME_MAX);
    let max_ok = hypervisor_name_len_valid(HYPERVISOR_VM_NAME_MAX, HYPERVISOR_VM_NAME_MAX);
    let too_long = hypervisor_name_len_valid(
        HYPERVISOR_VM_NAME_MAX + 1,
        HYPERVISOR_VM_NAME_MAX,
    );
    let lower = hypervisor_name_byte_valid(97);
    let upper = hypervisor_name_byte_valid(90);
    let digit = hypervisor_name_byte_valid(57);
    let dash = hypervisor_name_byte_valid(45);
    let slash = hypervisor_name_byte_valid(47);

    assert(!empty);
    assert(max_ok);
    assert(!too_long);
    assert(lower);
    assert(upper);
    assert(digit);
    assert(dash);
    assert(!slash);
}

fn hypervisor_accounting_smoke() {
    let running_uptime = hypervisor_uptime_ticks(HYPERVISOR_STATE_RUNNING, 10, 99, 40);
    let stopped_uptime = hypervisor_uptime_ticks(HYPERVISOR_STATE_STOPPED, 10, 25, 40);
    let backward_running = hypervisor_uptime_ticks(HYPERVISOR_STATE_RUNNING, 40, 99, 10);
    let idle_cpu = hypervisor_cpu_usage_percent(0, 1000, 80);
    let normal_cpu = hypervisor_cpu_usage_percent(50, 1000, 80);
    let capped_cpu = hypervisor_cpu_usage_percent(50, 10_000, 99);
    let running_delta = hypervisor_state_count_delta(HYPERVISOR_STATE_RUNNING);
    let stopped_delta = hypervisor_state_count_delta(HYPERVISOR_STATE_STOPPED);
    let crashed_delta = hypervisor_state_count_delta(HYPERVISOR_STATE_CRASHED);
    let unknown_delta = hypervisor_state_count_delta(0);

    assert(running_uptime == 30);
    assert(stopped_uptime == 15);
    assert(backward_running == 0);
    assert(idle_cpu == 0);
    assert(normal_cpu == 18);
    assert(capped_cpu == 100);
    assert(running_delta == (1usize, 0usize, 0usize));
    assert(stopped_delta == (0usize, 1usize, 0usize));
    assert(crashed_delta == (0usize, 0usize, 1usize));
    assert(unknown_delta == (0usize, 0usize, 0usize));
}

fn hypervisor_lifecycle_smoke() {
    let restarted = hypervisor_crash_transition(true, 0, 3, 100, 200);
    let restart_limit_hit = hypervisor_crash_transition(true, 3, 3, 100, 200);
    let restart_disabled = hypervisor_crash_transition(false, 0, 3, 100, 200);
    let killed = hypervisor_kill_transition(333);
    let inc = hypervisor_saturating_inc_u32(7);
    let inc_saturated = hypervisor_saturating_inc_u32(u32::MAX);

    assert(restarted == (HYPERVISOR_STATE_RUNNING, 1u32, 200u64, true));
    assert(restart_limit_hit == (HYPERVISOR_STATE_CRASHED, 3u32, 100u64, false));
    assert(restart_disabled == (HYPERVISOR_STATE_CRASHED, 0u32, 100u64, false));
    assert(killed == (HYPERVISOR_STATE_STOPPED, 333u64, true));
    assert(inc == 8);
    assert(inc_saturated == u32::MAX);
}

fn verified_campaign_deadline_exceeded(armed: bool, deadline: u64, now: u64) -> (out: bool)
    ensures
        out == (armed && deadline != 0 && now >= deadline),
{
    smros_campaign_deadline_exceeded_body!(armed, deadline, now)
}

fn verified_empty_peer_queue_read_error(
    peer_open: bool,
    would_wait_error: u32,
    peer_closed_error: u32,
) -> (out: u32)
    ensures
        peer_open ==> out == would_wait_error,
        !peer_open ==> out == peer_closed_error,
{
    smros_ko_empty_peer_queue_read_error_body!(peer_open, would_wait_error, peer_closed_error)
}

fn verified_time_slice_after_elapsed(time_slice: u32, elapsed: u64) -> (out: u32)
    ensures
        elapsed == 0 || time_slice == 0 ==> out == time_slice,
        elapsed > 0 && time_slice > 0 && elapsed >= time_slice as u64 ==> out == 0,
        elapsed > 0 && time_slice > 0 && elapsed < time_slice as u64 ==> out == time_slice - elapsed as u32,
{
    smros_sched_time_slice_after_elapsed_body!(time_slice, elapsed)
}

fn verified_credit_after_elapsed(credit: i32, elapsed: u64) -> (out: i32)
    ensures
        credit <= 0 || elapsed == 0 ==> out == credit,
        credit > 0 && elapsed >= credit as u64 ==> out == 0,
        credit > 0 && elapsed < credit as u64 ==> out == credit - elapsed as i32,
{
    smros_sched_credit_after_elapsed_body!(credit, elapsed)
}

fn verified_sched_block_step(
    state: u8,
    token: bool,
    blocked: u8,
    runnable: bool,
) -> (out: (u8, bool, u8))
    ensures
        token ==> out == (state, false, 2u8),
        !token && runnable ==> out == (blocked, false, 1u8),
        !token && !runnable ==> out == (state, token, 0u8),
{
    smros_sched_block_step!(state, token, blocked, runnable)
}

fn verified_sched_wake_step(
    state: u8,
    token: bool,
    ready: u8,
    is_blocked: bool,
    runnable: bool,
    post_token: bool,
) -> (out: (u8, bool, u8))
    ensures
        is_blocked ==> out == (ready, false, 1u8),
        !is_blocked && runnable && post_token ==> out == (state, true, 2u8),
        !is_blocked && !(runnable && post_token) ==> out == (state, token, 0u8),
{
    smros_sched_wake_step!(state, token, ready, is_blocked, runnable, post_token)
}

/// I1: after S3 then W1, a posted token is consumed as a race, not a sleep.
fn verified_signal_i1_token_handshake(post_token: bool) -> (out: u8)
    ensures
        post_token ==> out == 2u8,
        !post_token ==> out == 1u8,
{
    let (_state1, token1, _code1) = smros_sched_wake_step!(
        THREAD_RUNNING,
        false,
        THREAD_READY,
        false,
        true,
        post_token
    );
    let (_state2, _token2, code2) =
        smros_sched_block_step!(THREAD_RUNNING, token1, THREAD_BLOCKED, true);
    code2
}

fn verified_signal_i1_holds(sched_blocked: bool, token: bool, complete: bool) -> (out: bool)
    ensures
        out == !(sched_blocked && complete && !token),
{
    smros_signal_i1_holds_body!(sched_blocked, token, complete)
}

fn verified_signal_i2_holds(
    sched_blocked: bool,
    linux_blocked: bool,
    token: bool,
    wait_on: bool,
    complete: bool,
) -> (out: bool)
    ensures
        out == (
            !(sched_blocked && !linux_blocked && !token && !complete && !wait_on)
                && !(linux_blocked && !wait_on && !complete)
        ),
{
    smros_signal_i2_holds_body!(sched_blocked, linux_blocked, token, wait_on, complete)
}



fn verified_sched_pick_allowed(
    ready: bool,
    on_cpu: bool,
    affinity_ok: bool,
    is_local_current: bool,
) -> (out: bool)
    ensures
        on_cpu ==> !out,
        is_local_current ==> !out,
        out ==> ready && !on_cpu && affinity_ok && !is_local_current,
{
    smros_sched_pick_allowed_body!(ready, on_cpu, affinity_ok, is_local_current)
}

fn verified_kobj_owned_by(owner: usize, cpu: usize) -> (out: bool)
    requires
        cpu != usize::MAX,
    ensures
        out == (owner == cpu),
        owner == usize::MAX ==> !out,
{
    smros_kobj_owned_by_body!(owner, cpu)
}

fn verified_kobj_depth_enter(depth: usize) -> (out: usize)
    ensures
        depth < usize::MAX ==> out == depth + 1,
        depth == usize::MAX ==> out == depth,
        out >= depth,
        out >= 1 || depth == 0 && out == 1,
{
    smros_kobj_depth_enter_body!(depth)
}

fn verified_kobj_depth_exit(depth: usize) -> (out: (usize, bool))
    ensures
        depth > 1 ==> out.0 == depth - 1 && !out.1,
        depth <= 1 ==> out.0 == 0 && out.1,
        out.1 ==> out.0 == 0,
        !out.1 ==> out.0 >= 1,
{
    smros_kobj_depth_exit_body!(depth)
}

pub struct KobjCpuModel {
    pub cpu: int,
    pub masked: bool,
}

pub open spec fn kobj_model_mask(s: KobjCpuModel) -> KobjCpuModel {
    KobjCpuModel { cpu: s.cpu, masked: true }
}

pub open spec fn kobj_model_migrate(s: KobjCpuModel, to: int) -> KobjCpuModel {
    if s.masked {
        s
    } else {
        KobjCpuModel { cpu: to, masked: s.masked }
    }
}

proof fn lemma_kobj_sample_after_mask_is_stable(s: KobjCpuModel, to: int)
    ensures
        kobj_model_migrate(kobj_model_mask(s), to).cpu == kobj_model_mask(s).cpu,
        kobj_model_migrate(kobj_model_mask(s), to).masked,
{
}

proof fn lemma_kobj_sample_before_mask_can_be_stale(s: KobjCpuModel, to: int)
    requires
        !s.masked,
        to != s.cpu,
    ensures
        kobj_model_migrate(s, to).cpu != s.cpu,
{
}

pub open spec fn spec_cap_count_prefix(nodes: Seq<u8>, state: u8, end: int) -> int
    decreases end
{
    if end <= 0 || end > nodes.len() {
        0
    } else {
        spec_cap_count_prefix(nodes, state, end - 1) + if nodes[end - 1] == state {
            1int
        } else {
            0int
        }
    }
}

pub open spec fn spec_count(nodes: Seq<u8>, state: u8) -> int {
    spec_cap_count_prefix(nodes, state, nodes.len() as int)
}

fn verified_cap_id_encode(index: u32, gen: u32) -> (id: u64)
    requires
        index < 0xffff_ffff,
    ensures
        id / 0x1_0000_0000 == index as u64 + 1,
        id % 0x1_0000_0000 == gen as u64,
{
    smros_cap_id_encode_body!(index, gen)
}

fn verified_cap_id_decode(id: u64, len: usize) -> (r: Option<(usize, u32)>)
    ensures
        match r {
            None => id / 0x1_0000_0000 == 0 || id / 0x1_0000_0000 > len as u64,
            Some((i, g)) => i as u64 + 1 == id / 0x1_0000_0000 && g as u64 == id % 0x1_0000_0000,
        },
        r is None <==> id / 0x1_0000_0000 == 0 || id / 0x1_0000_0000 > len as u64,
{
    smros_cap_id_decode_body!(id, len)
}

proof fn lemma_cap_id_injective(i1: u64, g1: u64, i2: u64, g2: u64)
    requires
        i1 < 0xffff_ffff,
        i2 < 0xffff_ffff,
        g1 <= 0xffff_ffff,
        g2 <= 0xffff_ffff,
        0x1_0000_0000u64 * (i1 + 1) + g1 == 0x1_0000_0000u64 * (i2 + 1) + g2,
    ensures
        i1 == i2 && g1 == g2,
{
    assert(i1 == i2 && g1 == g2) by (bit_vector)
        requires
            i1 < 0xffff_ffffu64,
            i2 < 0xffff_ffffu64,
            g1 <= 0xffff_ffffu64,
            g2 <= 0xffff_ffffu64,
            0x1_0000_0000u64 * (i1 + 1) + g1 == 0x1_0000_0000u64 * (i2 + 1) + g2,
    ;
}

fn verified_cap_gen_step(gen: u32, max: u32) -> (r: Option<u32>)
    requires
        1 <= gen <= max,
    ensures
        r is None <==> gen == max,
        match r {
            Some(next) => next == gen + 1,
            None => gen == max,
        },
{
    smros_cap_gen_step_body!(gen, max)
}

fn verified_cap_derive_rights(requested: u32, existing: u32) -> (ok: bool)
    ensures
        ok == ((requested & !existing) == 0),
{
    smros_ko_rights_subset_body!(requested, existing)
}

proof fn lemma_derive_chain_attenuates(a: u32, b: u32, c: u32)
    requires
        (a & !b) == 0,
        (b & !c) == 0,
    ensures
        (a & !c) == 0,
{
    assert((a & !c) == 0) by (bit_vector)
        requires
            (a & !b) == 0u32,
            (b & !c) == 0u32,
    ;
}

fn verified_cap_release_decision(slot_refs_after: u16, children: u32) -> (d: u8)
    ensures
        slot_refs_after > 0 ==> d == 0,
        slot_refs_after == 0 && children == 0 ==> d == 1,
        slot_refs_after == 0 && children > 0 ==> d == 2,
        children > 0 ==> d != 1,
{
    smros_cap_release_decision_body!(slot_refs_after, children)
}

spec fn cap_audit_local(
    state: u8,
    retired: bool,
    slot_refs: u16,
    children: u32,
    depth: u16,
    parent: u32,
    rights: u32,
    parent_state: u8,
    parent_rights: u32,
    parent_depth: u16,
    has_parent: bool,
) -> bool {
    let state_ok = state <= 3u8;
    let retired_ok = !retired || state == 0u8;
    let live_ok = state != 1u8 || slot_refs > 0;
    let zombie_ok = state != 3u8 || (slot_refs == 0 && children > 0);
    let free_ok = state != 0u8
        || (slot_refs == 0 && children == 0 && depth == 0 && parent == 0xffff_ffffu32);
    let root_ok = has_parent || (parent == 0xffff_ffffu32 && (state == 0u8 || depth == 0));
    let parent_ok = !has_parent
        || (parent != 0xffff_ffffu32
            && state != 0u8
            && parent_state != 0u8
            && (depth as u32) == (parent_depth as u32) + 1
            && (rights & !parent_rights) == 0);
    state_ok && retired_ok && live_ok && zombie_ok && free_ok && root_ok && parent_ok
}

fn verified_cap_audit_node(
    state: u8,
    retired: bool,
    slot_refs: u16,
    children: u32,
    depth: u16,
    parent: u32,
    rights: u32,
    parent_state: u8,
    parent_rights: u32,
    parent_depth: u16,
    has_parent: bool,
) -> (ok: bool)
    ensures
        ok == cap_audit_local(
            state,
            retired,
            slot_refs,
            children,
            depth,
            parent,
            rights,
            parent_state,
            parent_rights,
            parent_depth,
            has_parent,
        ),
{
    smros_cap_audit_node_body!(
        state,
        retired,
        slot_refs,
        children,
        depth,
        parent,
        rights,
        parent_state,
        parent_rights,
        parent_depth,
        has_parent
    )
}

fn verified_cap_count_state(nodes: &Vec<u8>, state: u8) -> (n: usize)
    requires
        nodes.len() < usize::MAX,
    ensures
        n as int == spec_count(nodes@, state),
{
    smros_cap_count_state_body!(verus_exec_expr, nodes, state, i, n, [
        invariant
            i <= nodes.len(),
            n <= i,
            nodes.len() < usize::MAX,
            n as int == spec_cap_count_prefix(nodes@, state, i as int),
        decreases nodes.len() - i,
    ])
}

} // verus!

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CapModelNode {
    pub present: bool,
    pub gen: u32,
    pub retired: bool,
    pub state: u8,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
    pub owner: u32,
    pub parent: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    pub prev_sibling: u32,
    pub children: u32,
    pub slot_refs: u32,
    pub depth: u16,
    pub next_free: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CapShadowSlot {
    pub pid: u32,
    pub handle: u32,
    pub cap: u64,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CapHandleRow {
    pub pid: u32,
    pub handle: u32,
    pub cap: u64,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
}

include!("../../../src/kernel_objects/cap_shadow_model_shared.rs");
include!("../../../src/kernel_objects/cap_arena_ops_shared.rs");
include!("../../../src/kernel_objects/cap_shadow_policy_logic_shared.rs");

fn verified_close_slot_err_is_not_drop(cap: u64) -> (drop_slot: bool)
    requires
        cap != 0,
    ensures
        !drop_slot,
{
    smros_close_slot_arena_ok!(cap, false)
}

fn verified_cap_close_slot_policy(cap: u64, arena_ok: bool) -> (drop_slot: bool)
    ensures
        drop_slot == (cap == 0 || arena_ok),
{
    smros_cap_close_slot_policy_body!(cap, arena_ok)
}

fn verified_cap_error_namespace(tag: u8) -> (out: u8)
    ensures
        tag == 2u8 ==> out == 2u8,
        tag == 0u8 ==> out == 3u8,
        tag != 2u8 && tag != 0u8 ==> out == 4u8,
{
    smros_cap_error_namespace_body!(tag)
}

pub open spec fn cm_id(i: int, gen: u32) -> u64 {
    ((i + 1) * 0x1_0000_0000int + gen as int) as u64
}

pub open spec fn cm_live(n: CapModelNode) -> bool {
    n.present && n.state == 1u8
}

/// I1: every present non-root node has a present parent whose rights contain its rights.
pub open spec fn cm_i1(nodes: Seq<CapModelNode>) -> bool {
    forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32 ==>
        nodes[i].parent < nodes.len()
        && nodes[nodes[i].parent as int].present
        && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0
}

/// I2: roots have depth 0; non-roots sit one level below a present parent.
pub open spec fn cm_i2(nodes: Seq<CapModelNode>) -> bool {
    forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==>
        if nodes[i].parent == 0xFFFF_FFFFu32 {
            nodes[i].depth == 0
        } else {
            nodes[i].parent < nodes.len()
            && nodes[nodes[i].parent as int].present
            && nodes[i].depth as int == nodes[nodes[i].parent as int].depth as int + 1
        }
}

pub open spec fn cm_child_count(nodes: Seq<CapModelNode>, p: int, hi: int) -> int
    decreases hi
{
    if hi <= 0 {
        0
    } else {
        cm_child_count(nodes, p, hi - 1)
        + if nodes[hi - 1].present && nodes[hi - 1].parent as int == p { 1int } else { 0int }
    }
}

pub open spec fn cm_refs(slots: Seq<CapShadowSlot>, id: u64, hi: int) -> int
    decreases hi
{
    if hi <= 0 {
        0
    } else {
        cm_refs(slots, id, hi - 1) + if slots[hi - 1].cap == id { 1int } else { 0int }
    }
}

/// I3: no orphans. children equals the number of present nodes naming it as
/// parent; live nodes are referenced by exactly slot_refs > 0 slots; zombies
/// have no slot refs and at least one child; revoked nodes are not empty
/// (a revoked node with neither refs nor children is freed by cascade);
/// absent nodes are named by nobody.
pub open spec fn cm_i3(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>) -> bool {
    &&& forall|p: int| 0 <= p < nodes.len() && (#[trigger] nodes[p]).present ==>
        nodes[p].children as int == cm_child_count(nodes, p, nodes.len() as int)
    &&& forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> {
        &&& nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8
        &&& nodes[i].state == 1u8 ==> nodes[i].slot_refs > 0
        &&& nodes[i].state == 3u8 ==> (nodes[i].slot_refs == 0 && nodes[i].children > 0)
        &&& nodes[i].state == 2u8 ==> (nodes[i].slot_refs > 0 || nodes[i].children > 0)
        &&& nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
    }
    &&& forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present ==>
        nodes.len() <= 0xFFFF_FFFEusize
        && cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
        && cm_child_count(nodes, i, nodes.len() as int) == 0
    &&& forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 ==>
        slots[s].cap / 0x1_0000_0000u64 >= 1
        && slots[s].cap / 0x1_0000_0000u64 <= nodes.len()
}

pub open spec fn cm_free_has(nodes: Seq<CapModelNode>, head: u32, target: int, fuel: int) -> bool
    decreases fuel
{
    if fuel <= 0 || head == 0xFFFF_FFFFu32 || head as int >= nodes.len() {
        false
    } else if head as int == target {
        true
    } else {
        cm_free_has(nodes, nodes[head as int].next_free, target, fuel - 1)
    }
}

pub open spec fn cm_free_chain_ok(nodes: Seq<CapModelNode>, head: u32, fuel: int, seen: Set<int>) -> bool
    decreases fuel
{
    if head == 0xFFFF_FFFFu32 {
        true
    } else if fuel <= 0 || head as int >= nodes.len() || seen.contains(head as int) {
        false
    } else {
        &&& !nodes[head as int].present
        &&& !nodes[head as int].retired
        &&& nodes[head as int].state == 0u8
        &&& cm_free_chain_ok(
            nodes,
            nodes[head as int].next_free,
            fuel - 1,
            seen.insert(head as int),
        )
    }
}

/// Free-list shape shared with `alloc_index` / `free_node`. `free_head` is the
/// next index; `next_free` is the rest of the chain. Retired nodes stay off it.
pub open spec fn cm_free_ok(nodes: Seq<CapModelNode>, free_head: u32) -> bool {
    &&& free_head == 0xFFFF_FFFFu32 || free_head < nodes.len()
    &&& cm_free_chain_ok(nodes, free_head, (nodes.len() as int) + 1, Set::<int>::empty())
    &&& forall|k: int| 0 <= k < nodes.len() && (#[trigger] nodes[k]).present ==>
        nodes[k].next_free == 0xFFFF_FFFFu32 && !nodes[k].retired
    &&& forall|k: int| 0 <= k < nodes.len() && (#[trigger] nodes[k]).retired ==>
        !nodes[k].present && nodes[k].state == 0u8 && nodes[k].next_free == 0xFFFF_FFFFu32
    &&& forall|k: int|
        0 <= k < nodes.len() && !nodes[k].present && !nodes[k].retired && nodes[k].state == 0u8 ==>
        cm_free_has(nodes, free_head, k, (nodes.len() as int) + 1)
}

/// S: every non-NONE shadow names a live node with identical koid/object/otype/
/// rights and owner == pid, and a (pid, handle) names at most one slot.
pub open spec fn cm_shadow(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>) -> bool {
    &&& forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 ==> {
        let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
        &&& slots[s].cap / 0x1_0000_0000u64 >= 1
        &&& k < nodes.len()
        &&& cm_live(nodes[k])
        &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
        &&& nodes[k].koid == slots[s].koid
        &&& nodes[k].object == slots[s].object
        &&& nodes[k].otype == slots[s].otype
        &&& nodes[k].rights == slots[s].rights
        &&& nodes[k].owner == slots[s].pid
    }
    &&& forall|a: int, b: int| #![trigger slots[a].pid, slots[b].pid] 0 <= a < b < slots.len() ==>
        !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle)
}

pub open spec fn cm_inv(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, free_head: u32) -> bool {
    cm_i1(nodes) && cm_i2(nodes) && cm_i3(nodes, slots) && cm_shadow(nodes, slots)
        && cm_free_ok(nodes, free_head)
}

/// A node a handle may still name after revoke: live or revoked.
pub open spec fn cm_held(n: CapModelNode) -> bool {
    n.present && (n.state == 1u8 || n.state == 2u8)
}

/// cm_shadow with cm_live replaced by cm_held, so a revoked node may still be named.
pub open spec fn cm_shadow_revoked(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>) -> bool {
    &&& forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 ==> {
        let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
        &&& slots[s].cap / 0x1_0000_0000u64 >= 1
        &&& k < nodes.len()
        &&& cm_held(nodes[k])
        &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
        &&& nodes[k].koid == slots[s].koid
        &&& nodes[k].object == slots[s].object
        &&& nodes[k].otype == slots[s].otype
        &&& nodes[k].rights == slots[s].rights
        &&& nodes[k].owner == slots[s].pid
    }
    &&& forall|a: int, b: int| #![trigger slots[a].pid, slots[b].pid] 0 <= a < b < slots.len() ==>
        !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle)
}

pub open spec fn cm_inv_revoked(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, free_head: u32) -> bool {
    cm_i1(nodes) && cm_i2(nodes) && cm_i3(nodes, slots) && cm_shadow_revoked(nodes, slots)
        && cm_free_ok(nodes, free_head)
}

proof fn lemma_inv_implies_revoked(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, free_head: u32)
    requires
        cm_inv(nodes, slots, free_head),
    ensures
        cm_inv_revoked(nodes, slots, free_head),
{
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < nodes.len()
            &&& cm_held(nodes[k])
            &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[k].koid == slots[s].koid
            &&& nodes[k].object == slots[s].object
            &&& nodes[k].otype == slots[s].otype
            &&& nodes[k].rights == slots[s].rights
            &&& nodes[k].owner == slots[s].pid
        } by {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(nodes[k]));
            assert(nodes[k].state == 1u8);
        };
    };
}

proof fn lemma_revoked_restore(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, free_head: u32)
    requires
        cm_inv_revoked(nodes, slots, free_head),
        forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 ==> {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            nodes[k].state == 1u8
        },
    ensures
        cm_inv(nodes, slots, free_head),
{
    assert(cm_shadow(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < nodes.len()
            &&& cm_live(nodes[k])
            &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[k].koid == slots[s].koid
            &&& nodes[k].object == slots[s].object
            &&& nodes[k].otype == slots[s].otype
            &&& nodes[k].rights == slots[s].rights
            &&& nodes[k].owner == slots[s].pid
        } by {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_held(nodes[k]));
            assert(nodes[k].state == 1u8);
        };
    };
}

pub open spec fn cm_keys_unique_below(slots: Seq<CapShadowSlot>, hi: int) -> bool {
    forall|a: int, b: int| 0 <= a < b < hi ==>
        !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle)
}

// ---------------------------------------------------------------- lemmas

proof fn lemma_cm_child_count_push(old: Seq<CapModelNode>, new: Seq<CapModelNode>, p: int)
    requires
        new.len() == old.len() + 1,
        forall|j: int| 0 <= j < old.len() ==> new[j] == old[j],
    ensures
        cm_child_count(new, p, new.len() as int) == cm_child_count(old, p, old.len() as int)
            + if new[old.len() as int].present && new[old.len() as int].parent as int == p { 1int } else { 0int },
{
    lemma_cm_child_count_same(new, old, p, old.len() as int);
}

proof fn lemma_cm_child_count_same(a: Seq<CapModelNode>, b: Seq<CapModelNode>, p: int, hi: int)
    requires
        0 <= hi <= a.len(),
        hi <= b.len(),
        forall|j: int| 0 <= j < hi ==> a[j].present == b[j].present && a[j].parent == b[j].parent,
    ensures
        cm_child_count(a, p, hi) == cm_child_count(b, p, hi),
    decreases hi
{
    if hi > 0 {
        lemma_cm_child_count_same(a, b, p, hi - 1);
    }
}

proof fn lemma_cm_refs_push(old: Seq<CapShadowSlot>, new: Seq<CapShadowSlot>, id: u64)
    requires
        new.len() == old.len() + 1,
        forall|j: int| 0 <= j < old.len() ==> new[j] == old[j],
    ensures
        cm_refs(new, id, new.len() as int) == cm_refs(old, id, old.len() as int) + if new[old.len() as int].cap == id {
 1int } else { 0int },
{
    lemma_cm_refs_same(new, old, id, old.len() as int);
}

proof fn lemma_cm_refs_same(a: Seq<CapShadowSlot>, b: Seq<CapShadowSlot>, id: u64, hi: int)
    requires
        0 <= hi <= a.len(),
        hi <= b.len(),
        forall|j: int| 0 <= j < hi ==> a[j].cap == b[j].cap,
    ensures
        cm_refs(a, id, hi) == cm_refs(b, id, hi),
    decreases hi
{
    if hi > 0 {
        lemma_cm_refs_same(a, b, id, hi - 1);
    }
}

proof fn lemma_cm_id_injective(i: int, g1: u32, j: int, g2: u32)
    requires
        0 <= i < 0xFFFF_FFFEint,
        0 <= j < 0xFFFF_FFFEint,
        cm_id(i, g1) == cm_id(j, g2),
    ensures
        i == j && g1 == g2,
{
    let a: u64 = cm_id(i, g1);
    let b: u64 = cm_id(j, g2);
    assert((i + 1) * 0x1_0000_0000int + g1 as int == (j + 1) * 0x1_0000_0000int + g2 as int);
    if i < j {
        assert((i + 1) * 0x1_0000_0000int + g1 as int <= (i + 1) * 0x1_0000_0000int + 0xFFFF_FFFFint) ;
        assert((i + 1) * 0x1_0000_0000int + 0xFFFF_FFFFint < (j + 1) * 0x1_0000_0000int) by (nonlinear_arith)
            requires i + 1 <= j;
    }
    if j < i {
        assert((j + 1) * 0x1_0000_0000int + 0xFFFF_FFFFint < (i + 1) * 0x1_0000_0000int) by (nonlinear_arith)
            requires j + 1 <= i;
    }
}

proof fn lemma_cm_refs_zero_absent(slots: Seq<CapShadowSlot>, nodes: Seq<CapModelNode>, i: int, hi: int)
    requires
        cm_shadow(nodes, slots),
        nodes.len() <= 0xFFFF_FFFEint,
        0 <= i < nodes.len(),
        !nodes[i].present,
        0 <= hi <= slots.len(),
    ensures
        cm_refs(slots, cm_id(i, nodes[i].gen), hi) == 0,
    decreases hi
{
    if hi > 0 {
        lemma_cm_refs_zero_absent(slots, nodes, i, hi - 1);
        if slots[hi - 1].cap == cm_id(i, nodes[i].gen) {
            let s = slots[hi - 1];
            assert(s.cap != 0) by {
                assert((i + 1) * 0x1_0000_0000int + nodes[i].gen as int >= 0x1_0000_0000int) by (nonlinear_arith)
                    requires i >= 0;
                assert(cm_id(i, nodes[i].gen) >= 0x1_0000_0000u64);
            }
            let k = (s.cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(nodes[k]));
            assert(nodes[k].gen as u64 == s.cap % 0x1_0000_0000u64);
            assert(s.cap / 0x1_0000_0000u64 == (k + 1) as u64);
            assert(s.cap as int == (k + 1) * 0x1_0000_0000int + nodes[k].gen as int) by {
                let tag = s.cap / 0x1_0000_0000u64;
                let g = s.cap % 0x1_0000_0000u64;
                assert(s.cap as int == tag as int * 0x1_0000_0000int + g as int);
            }
            assert(k < 0xFFFF_FFFEint);
            assert(i < 0xFFFF_FFFEint);
            lemma_cm_id_injective(k, nodes[k].gen, i, nodes[i].gen);
            assert(false);
        }
    }
}


proof fn lemma_cm_no_children_of_new(nodes: Seq<CapModelNode>, p: int, hi: int)
    requires
        cm_i1(nodes),
        p >= nodes.len(),
        p < 0xFFFF_FFFFint,
        0 <= hi <= nodes.len(),
    ensures
        cm_child_count(nodes, p, hi) == 0,
    decreases hi
{
    if hi > 0 {
        lemma_cm_no_children_of_new(nodes, p, hi - 1);
        if nodes[hi - 1].present && nodes[hi - 1].parent as int == p {
            assert(nodes[hi - 1].parent != 0xFFFF_FFFFu32);
            assert(nodes[hi - 1].parent < nodes.len());
        }
    }
}

proof fn lemma_cm_refs_unreferenced_id(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, id: u64, hi: int)
    requires
        cm_shadow(nodes, slots),
        id != 0,
        forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> cm_id(i, nodes[i].gen) != id,
        0 <= hi <= slots.len(),
    ensures
        cm_refs(slots, id, hi) == 0,
    decreases hi
{
    if hi > 0 {
        lemma_cm_refs_unreferenced_id(nodes, slots, id, hi - 1);
        if slots[hi - 1].cap == id {
            let s = slots[hi - 1];
            assert(s.cap != 0);
            let k = (s.cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(nodes[k]));
            assert(nodes[k].present);
            assert(nodes[k].gen as u64 == s.cap % 0x1_0000_0000u64);
            assert(s.cap as int == (k + 1) * 0x1_0000_0000int + nodes[k].gen as int) by {
                let tag = s.cap / 0x1_0000_0000u64;
                let g = s.cap % 0x1_0000_0000u64;
                assert(s.cap as int == tag as int * 0x1_0000_0000int + g as int);
            }
            assert(cm_id(k, nodes[k].gen) == s.cap);
        }
    }
}

proof fn lemma_cm_refs_unreferenced_id_revoked(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    id: u64,
    hi: int,
)
    requires
        cm_shadow_revoked(nodes, slots),
        id != 0,
        forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> cm_id(i, nodes[i].gen) != id,
        0 <= hi <= slots.len(),
    ensures
        cm_refs(slots, id, hi) == 0,
    decreases hi,
{
    if hi > 0 {
        lemma_cm_refs_unreferenced_id_revoked(nodes, slots, id, hi - 1);
        if slots[hi - 1].cap == id {
            let s = slots[hi - 1];
            assert(s.cap != 0);
            let k = (s.cap / 0x1_0000_0000u64) - 1;
            assert(cm_held(nodes[k]));
            assert(nodes[k].present);
            assert(nodes[k].gen as u64 == s.cap % 0x1_0000_0000u64);
            assert(s.cap as int == (k + 1) * 0x1_0000_0000int + nodes[k].gen as int) by {
                let tag = s.cap / 0x1_0000_0000u64;
                let g = s.cap % 0x1_0000_0000u64;
                assert(s.cap as int == tag as int * 0x1_0000_0000int + g as int);
            }
            assert(cm_id(k, nodes[k].gen) == s.cap);
        }
    }
}

proof fn lemma_cm_child_count_update(a: Seq<CapModelNode>, b: Seq<CapModelNode>, p: int, hi: int)
    requires
        hi <= a.len(),
        hi <= b.len(),
        0 <= hi,
    ensures
        cm_child_count(b, p, hi) == cm_child_count(a, p, hi)
            + cm_delta_children(a, b, p, hi),
    decreases hi
{
    if hi > 0 {
        lemma_cm_child_count_update(a, b, p, hi - 1);
    }
}

pub open spec fn cm_delta_children(a: Seq<CapModelNode>, b: Seq<CapModelNode>, p: int, hi: int) -> int
    decreases hi
{
    if hi <= 0 {
        0
    } else {
        cm_delta_children(a, b, p, hi - 1)
        + (if b[hi - 1].present && b[hi - 1].parent as int == p { 1int } else { 0int })
        - (if a[hi - 1].present && a[hi - 1].parent as int == p { 1int } else { 0int })
    }
}

pub open spec fn cm_delta_refs(a: Seq<CapShadowSlot>, b: Seq<CapShadowSlot>, id: u64, hi: int) -> int
    decreases hi
{
    if hi <= 0 {
        0
    } else {
        cm_delta_refs(a, b, id, hi - 1)
        + (if b[hi - 1].cap == id { 1int } else { 0int })
        - (if a[hi - 1].cap == id { 1int } else { 0int })
    }
}

proof fn lemma_cm_refs_update(a: Seq<CapShadowSlot>, b: Seq<CapShadowSlot>, id: u64, hi: int)
    requires
        0 <= hi <= a.len(),
        hi <= b.len(),
    ensures
        cm_refs(b, id, hi) == cm_refs(a, id, hi) + cm_delta_refs(a, b, id, hi),
    decreases hi
{
    if hi > 0 {
        lemma_cm_refs_update(a, b, id, hi - 1);
    }
}


proof fn lemma_cm_child_count_revive(
    old: Seq<CapModelNode>,
    new: Seq<CapModelNode>,
    p: int,
    hi: int,
    idx: int,
)
    requires
        0 <= hi <= old.len(),
        hi <= new.len(),
        p < 0xFFFF_FFFFint,
        forall|j: int| 0 <= j < hi && j != idx ==> old[j].present == new[j].present && old[j].parent == new[j].parent,
        idx < hi ==> !old[idx].present,
        idx < hi ==> new[idx].parent == 0xFFFF_FFFFu32,
    ensures
        cm_child_count(old, p, hi) == cm_child_count(new, p, hi),
    decreases hi
{
    if hi > 0 {
        lemma_cm_child_count_revive(old, new, p, hi - 1, idx);
    }
}

proof fn lemma_cm_free_chain_unsee(
    nodes: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    seen: Set<int>,
    extra: int,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, seen.insert(extra)),
    ensures
        cm_free_chain_ok(nodes, head, fuel, seen),
    decreases fuel
{
    if head != 0xFFFF_FFFFu32 && fuel > 0 && (head as int) < nodes.len() && !seen.insert(extra).contains(head as int) {
        assert(head as int != extra);
        assert(seen.insert(extra).insert(head as int) =~= seen.insert(head as int).insert(extra));
        lemma_cm_free_chain_unsee(nodes, nodes[head as int].next_free, fuel - 1, seen.insert(head as int), extra);
    }
}

proof fn lemma_cm_free_seen_blocks(
    nodes: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    seen: Set<int>,
    blocked: int,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, seen),
        seen.contains(blocked),
    ensures
        !cm_free_has(nodes, head, blocked, fuel),
    decreases fuel
{
    if fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < nodes.len() {
        assert(head as int != blocked);
        assert(seen.insert(head as int).contains(blocked));
        lemma_cm_free_seen_blocks(nodes, nodes[head as int].next_free, fuel - 1, seen.insert(head as int), blocked);
        lemma_cm_free_has_tail(nodes, head, blocked, fuel);
    }
}

proof fn lemma_cm_free_has_shorter(nodes: Seq<CapModelNode>, head: u32, target: int, fuel: int, more: int)
    requires
        !cm_free_has(nodes, head, target, fuel),
        more >= fuel,
        cm_free_chain_ok(nodes, head, fuel, Set::<int>::empty()),
    ensures
        !cm_free_has(nodes, head, target, more),
    decreases fuel
{
    if more > fuel {
        if head == 0xFFFF_FFFFu32 || fuel <= 0 {
        } else if (head as int) >= nodes.len() {
        } else if head as int == target {
            assert(false);
        } else {
            let next = nodes[head as int].next_free;
            lemma_cm_free_has_tail(nodes, head, target, fuel);
            assert(cm_free_chain_ok(nodes, next, fuel - 1, Set::<int>::empty().insert(head as int)));
            lemma_cm_free_chain_unsee(nodes, next, fuel - 1, Set::<int>::empty(), head as int);
            lemma_cm_free_has_shorter(nodes, next, target, fuel - 1, more - 1);
            lemma_cm_free_has_tail(nodes, head, target, more);
        }
    }
}

proof fn lemma_cm_free_pop(nodes: Seq<CapModelNode>, head: u32)
    requires
        cm_free_chain_ok(nodes, head, (nodes.len() as int) + 1, Set::<int>::empty()),
        head != 0xFFFF_FFFFu32,
    ensures
        (head as int) < nodes.len(),
        !nodes[head as int].present,
        !nodes[head as int].retired,
        nodes[head as int].state == 0u8,
        cm_free_chain_ok(nodes, nodes[head as int].next_free, nodes.len() as int, Set::<int>::empty()),
        !cm_free_has(nodes, nodes[head as int].next_free, head as int, (nodes.len() as int) + 1),
{
    let next = nodes[head as int].next_free;
    assert(cm_free_chain_ok(nodes, next, nodes.len() as int, Set::<int>::empty().insert(head as int)));
    lemma_cm_free_chain_unsee(nodes, next, nodes.len() as int, Set::<int>::empty(), head as int);
    lemma_cm_free_seen_blocks(
        nodes,
        next,
        nodes.len() as int,
        Set::<int>::empty().insert(head as int),
        head as int,
    );
    lemma_cm_free_has_shorter(nodes, next, head as int, nodes.len() as int, (nodes.len() as int) + 1);
}

proof fn lemma_cm_free_has_longer(
    nodes: Seq<CapModelNode>,
    head: u32,
    target: int,
    fuel: int,
    more: int,
)
    requires
        cm_free_has(nodes, head, target, fuel),
        more >= fuel,
    ensures
        cm_free_has(nodes, head, target, more),
    decreases fuel
{
    if !(fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < nodes.len()) {
        assert(false);
    } else if head as int == target {
    } else {
        lemma_cm_free_has_longer(nodes, nodes[head as int].next_free, target, fuel - 1, more - 1);
        lemma_cm_free_has_tail(nodes, head, target, more);
    }
}

proof fn lemma_cm_free_has_not_fewer(
    nodes: Seq<CapModelNode>,
    head: u32,
    target: int,
    fuel: int,
    more: int,
)
    requires
        !cm_free_has(nodes, head, target, more),
        more >= fuel,
    ensures
        !cm_free_has(nodes, head, target, fuel),
{
    if cm_free_has(nodes, head, target, fuel) {
        lemma_cm_free_has_longer(nodes, head, target, fuel, more);
        assert(false);
    }
}

proof fn lemma_cm_free_has_tail(nodes: Seq<CapModelNode>, head: u32, target: int, fuel: int)
    requires
        head != 0xFFFF_FFFFu32,
        (head as int) < nodes.len(),
        target != head as int,
        fuel > 0,
    ensures
        cm_free_has(nodes, head, target, fuel)
            == cm_free_has(nodes, nodes[head as int].next_free, target, fuel - 1),
{
}

proof fn lemma_cm_free_has_not_negative(nodes: Seq<CapModelNode>, head: u32, fuel: int)
    ensures
        !cm_free_has(nodes, head, -1, fuel),
    decreases fuel
{
    if fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < nodes.len() {
        lemma_cm_free_has_not_negative(nodes, nodes[head as int].next_free, fuel - 1);
    }
}

proof fn lemma_cm_free_has_transfer(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    target: int,
    idx: int,
    fuel: int,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int| 0 <= j < oldn.len() && j != idx ==> oldn[j].next_free == newn[j].next_free
            && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired
            && oldn[j].state == newn[j].state,
        !cm_free_has(oldn, head, idx, fuel),
        0 <= fuel,
    ensures
        cm_free_has(oldn, head, target, fuel) == cm_free_has(newn, head, target, fuel),
    decreases fuel
{
    if fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < oldn.len() && head as int != target {
        assert(head as int != idx);
        assert(oldn[head as int].next_free == newn[head as int].next_free);
        lemma_cm_free_has_transfer(oldn, newn, oldn[head as int].next_free, target, idx, fuel - 1);
    }
}

proof fn lemma_cm_free_chain_more_fuel(
    nodes: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    more: int,
    seen: Set<int>,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, seen),
        more >= fuel,
    ensures
        cm_free_chain_ok(nodes, head, more, seen),
    decreases fuel
{
    if head != 0xFFFF_FFFFu32 {
        if fuel <= 0 || (head as int) >= nodes.len() || seen.contains(head as int) {
            assert(false);
        } else {
            lemma_cm_free_chain_more_fuel(
                nodes,
                nodes[head as int].next_free,
                fuel - 1,
                more - 1,
                seen.insert(head as int),
            );
        }
    }
}

proof fn lemma_cm_free_chain_transfer(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    idx: int,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int| 0 <= j < oldn.len() && j != idx ==> oldn[j].next_free == newn[j].next_free
            && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired
            && oldn[j].state == newn[j].state,
        cm_free_chain_ok(oldn, head, oldn.len() as int, Set::<int>::empty()),
        !cm_free_has(oldn, head, idx, (oldn.len() as int) + 1),
    ensures
        cm_free_chain_ok(newn, head, (newn.len() as int) + 1, Set::<int>::empty()),
    decreases oldn.len()
{
    lemma_cm_free_has_not_fewer(oldn, head, idx, oldn.len() as int, (oldn.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(oldn, newn, head, idx, oldn.len() as int, Set::<int>::empty());
    lemma_cm_free_chain_more_fuel(
        newn,
        head,
        oldn.len() as int,
        (oldn.len() as int) + 1,
        Set::<int>::empty(),
    );
}

proof fn lemma_cm_free_chain_transfer_fuel(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    idx: int,
    fuel: int,
    seen: Set<int>,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int| 0 <= j < oldn.len() && j != idx ==> oldn[j].next_free == newn[j].next_free
            && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired
            && oldn[j].state == newn[j].state,
        cm_free_chain_ok(oldn, head, fuel, seen),
        !cm_free_has(oldn, head, idx, fuel),
        fuel <= (oldn.len() as int) + 1,
    ensures
        cm_free_chain_ok(newn, head, fuel, seen),
    decreases fuel
{
    if head != 0xFFFF_FFFFu32 && fuel > 0 && (head as int) < oldn.len() && !seen.contains(head as int) {
        assert(head as int != idx);
        assert(oldn[head as int].next_free == newn[head as int].next_free);
        assert(oldn[head as int].present == newn[head as int].present);
        assert(oldn[head as int].retired == newn[head as int].retired);
        assert(oldn[head as int].state == newn[head as int].state);
        lemma_cm_free_has_tail(oldn, head, idx, fuel);
        lemma_cm_free_chain_transfer_fuel(
            oldn,
            newn,
            oldn[head as int].next_free,
            idx,
            fuel - 1,
            seen.insert(head as int),
        );
    }
}

fn verified_cap_model_mint(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: &mut u32,
    limit: usize,
    pid: u32,
    handle: u32,
    koid: u64,
    object: u32,
    otype: u8,
    rights: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEusize,
        cm_inv(old(nodes)@, old(slots)@, *old(free_head)),
        forall|s: int| 0 <= s < old(slots)@.len() ==> (#[trigger] old(slots)@[s]).pid != pid
            || old(slots)@[s].handle != handle,
    ensures
        !ok ==> nodes@ == old(nodes)@ && slots@ == old(slots)@ && *free_head == *old(free_head),
        ok ==> cm_inv(nodes@, slots@, *free_head),
        ok ==> slots@.len() == old(slots)@.len() + 1,
        ok ==> slots@[old(slots)@.len() as int].pid == pid
            && slots@[old(slots)@.len() as int].handle == handle,
        ok ==> {
            let idx = if *old(free_head) == 0xFFFF_FFFFu32 {
                old(nodes)@.len() as int
            } else {
                *old(free_head) as int
            };
            let gen = if *old(free_head) == 0xFFFF_FFFFu32 {
                1u32
            } else {
                old(nodes)@[idx].gen
            };
            &&& 0 <= idx < nodes@.len()
            &&& slots@[old(slots)@.len() as int].cap == cm_id(idx, gen)
            &&& nodes@[idx].present
            &&& nodes@[idx].gen == gen
            &&& nodes@[idx].state == 1u8
            &&& nodes@[idx].parent == 0xFFFF_FFFFu32
            &&& nodes@[idx].children == 0
            &&& nodes@[idx].slot_refs == 1
            &&& nodes@[idx].depth == 0
            &&& nodes@[idx].owner == pid
            &&& nodes@[idx].retired == false
            &&& nodes@[idx].next_free == 0xFFFF_FFFFu32
            &&& (*old(free_head) == 0xFFFF_FFFFu32 ==> nodes@.len() == old(nodes)@.len() + 1
                && *free_head == *old(free_head))
            &&& (*old(free_head) != 0xFFFF_FFFFu32 ==> nodes@.len() == old(nodes)@.len()
                && *free_head == old(nodes)@[*old(free_head) as int].next_free)
        },
{
    let ghost n0 = nodes@;
    let ghost s0 = slots@;
    let ghost head0: u32 = *free_head;
    let ok = smros_cap_model_mint_body!(
        verus_exec_expr, nodes, slots, free_head, limit, pid, handle, koid, object, otype, rights
    );
    if ok {
        proof {
            let n1 = nodes@;
            let s1 = slots@;
            if head0 == 0xFFFF_FFFFu32 {
            let idx = n0.len() as int;
            let id = cm_id(idx, 1u32);
            assert(n1.len() == n0.len() + 1);
            assert(s1.len() == s0.len() + 1);
            assert(forall|j: int| 0 <= j < n0.len() ==> n1[j] == n0[j]);
            assert(forall|j: int| 0 <= j < s0.len() ==> s1[j] == s0[j]);
            let nn = n1[idx];
            let ns = s1[s0.len() as int];
            assert(nn.present && nn.gen == 1u32 && nn.state == 1u8 && nn.parent == 0xFFFF_FFFFu32);
            assert(nn.slot_refs == 1 && nn.children == 0 && nn.depth == 0 && nn.owner == pid);
            assert(nn.koid == koid && nn.object == object && nn.otype == otype && nn.rights == rights);
            assert(ns.cap == (((idx as u32) as u64) + 1) * 0x1_0000_0000u64 + 1u64);
            assert(ns.cap == id);
            assert(ns.pid == pid && ns.handle == handle);
            assert(ns.koid == koid && ns.object == object && ns.otype == otype && ns.rights == rights);
            assert(id as int == (idx + 1) * 0x1_0000_0000int + 1);
            assert(id != 0);

            // no old present node carries the new id
            assert forall|i: int| 0 <= i < n0.len() && (#[trigger] n0[i]).present implies cm_id(i, n0[i].gen) != id by {
                if cm_id(i, n0[i].gen) == id {
                    lemma_cm_id_injective(i, n0[i].gen, idx, 1u32);
                }
            }
            lemma_cm_refs_unreferenced_id(n0, s0, id, s0.len() as int);
            lemma_cm_no_children_of_new(n0, idx, n0.len() as int);

            // I1
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
                n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
                assert(i < n0.len());
            }
            // I2
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
                (if n1[i].parent == 0xFFFF_FFFFu32 { n1[i].depth == 0 } else {
                    n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                    && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
                }) by {
            }
            // children counts
            assert forall|p: int| 0 <= p < n1.len() && (#[trigger] n1[p]).present implies
                n1[p].children as int == cm_child_count(n1, p, n1.len() as int) by {
                lemma_cm_child_count_push(n0, n1, p);
            }
            // refs
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
                &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
                &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
                &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
                &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
                &&& n1[i].slot_refs as int == cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int)
            } by {
                lemma_cm_refs_push(s0, s1, cm_id(i, n1[i].gen));
                if i < n0.len() {
                    assert(n1[i].state == n0[i].state);
                    assert(n1[i].slot_refs == n0[i].slot_refs);
                    assert(n1[i].children == n0[i].children);
                    assert(cm_id(i, n0[i].gen) != id);
                } else {
                    assert(n1[i].state == 1u8);
                    assert(n1[i].slot_refs == 1);
                }
            }
            assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
                n1.len() <= 0xFFFF_FFFEusize
                && cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == 0
                && cm_child_count(n1, i, n1.len() as int) == 0 by {
                assert(i < n0.len());
                lemma_cm_refs_push(s0, s1, cm_id(i, n0[i].gen));
                lemma_cm_child_count_push(n0, n1, i);
                // old absent node: its id differs from new id? if gen changed? absent keeps gen.
                if cm_id(i, n0[i].gen) == id {
                    lemma_cm_id_injective(i, n0[i].gen, idx, 1u32);
                }
            }
            assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies
                s1[s].cap / 0x1_0000_0000u64 >= 1
                && s1[s].cap / 0x1_0000_0000u64 <= n1.len() by {
            }
            // shadow
            assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
                let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                &&& s1[s].cap / 0x1_0000_0000u64 >= 1
                &&& k < n1.len()
                &&& cm_live(n1[k])
                &&& n1[k].gen as u64 == s1[s].cap % 0x1_0000_0000u64
                &&& n1[k].koid == s1[s].koid
                &&& n1[k].object == s1[s].object
                &&& n1[k].otype == s1[s].otype
                &&& n1[k].rights == s1[s].rights
                &&& n1[k].owner == s1[s].pid
            } by {
                if s < s0.len() {
                    let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                    assert(k < n0.len());
                } else {
                    assert(s1[s].cap / 0x1_0000_0000u64 == idx + 1) by {
                        assert(id / 0x1_0000_0000u64 == idx + 1);
                    }
                }
            }
            assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
                !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
                if b < s0.len() as int {
                } else {
                    assert(s1[b].pid == pid);
                    assert(a < s0.len());
                    assert(!(s0[a].pid == pid) || s0[a].handle != handle);
                    assert(s0[a].pid != pid || s0[a].handle != handle);
                    assert(s1[a] == s0[a]);
                    assert(s1[b] == s1[s0.len() as int]);
                }
            }
            assert(nn.next_free == 0xFFFF_FFFFu32 && nn.retired == false);
            assert(*free_head == head0);
            assert(cm_free_chain_ok(n1, head0, (n1.len() as int) + 1, Set::<int>::empty())) by {
                assert(head0 == 0xFFFF_FFFFu32);
            }
            assert forall|k: int| 0 <= k < n1.len() && (#[trigger] n1[k]).present implies
                n1[k].next_free == 0xFFFF_FFFFu32 && !n1[k].retired by {
                if k < n0.len() {
                    assert(n1[k] == n0[k]);
                }
            }
            assert forall|k: int| 0 <= k < n1.len() && (#[trigger] n1[k]).retired implies
                !n1[k].present && n1[k].state == 0u8 && n1[k].next_free == 0xFFFF_FFFFu32 by {
                assert(k < n0.len());
                assert(n1[k] == n0[k]);
            }
            assert forall|k: int|
                0 <= k < n1.len() && !n1[k].present && !n1[k].retired && n1[k].state == 0u8 implies
                cm_free_has(n1, head0, k, (n1.len() as int) + 1) by {
                assert(k < n0.len());
                assert(n1[k] == n0[k]);
                assert(!cm_free_has(n0, head0, k, (n0.len() as int) + 1));
                assert(cm_free_has(n0, head0, k, (n0.len() as int) + 1));
            }
            assert(cm_i1(n1));
            assert(cm_i2(n1));
            assert(cm_i3(n1, s1));
            assert(cm_shadow(n1, s1));
            assert(cm_free_ok(n1, *free_head));
            } else {
                let idx = head0 as int;
                let gen = n0[idx].gen;
                let id = cm_id(idx, gen);
                let new_head = n0[idx].next_free;
                assert(n1.len() == n0.len());
                assert(s1.len() == s0.len() + 1);
                assert(forall|j: int| 0 <= j < n0.len() && j != idx ==> n1[j] == n0[j]);
                assert(forall|j: int| 0 <= j < s0.len() ==> s1[j] == s0[j]);
                assert(*free_head == new_head);
                let nn = n1[idx];
                let ns = s1[s0.len() as int];
                assert(!n0[idx].present && !n0[idx].retired && n0[idx].state == 0u8);
                assert(nn.present && nn.gen == gen && nn.state == 1u8 && nn.parent == 0xFFFF_FFFFu32);
                assert(nn.slot_refs == 1 && nn.children == 0 && nn.depth == 0 && nn.owner == pid);
                assert(nn.koid == koid && nn.object == object && nn.otype == otype && nn.rights == rights);
                assert(nn.retired == false && nn.next_free == 0xFFFF_FFFFu32);
                assert(ns.cap == ((idx as u64) + 1) * 0x1_0000_0000u64 + (gen as u64));
                assert(ns.cap == id && ns.pid == pid && ns.handle == handle);
                assert(ns.koid == koid && ns.rights == rights);
                assert(id != 0);
                assert forall|i: int| 0 <= i < n0.len() && (#[trigger] n0[i]).present implies
                    cm_id(i, n0[i].gen) != id by {
                    if cm_id(i, n0[i].gen) == id {
                        lemma_cm_id_injective(i, n0[i].gen, idx, gen);
                    }
                }
                lemma_cm_refs_zero_absent(s0, n0, idx, s0.len() as int);
                lemma_cm_refs_unreferenced_id(n0, s0, id, s0.len() as int);
                assert(cm_i1(n1)) by {
                    assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
                        n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                        && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
                        assert(i != idx);
                        assert(n1[i] == n0[i]);
                    }
                }
                assert(cm_i2(n1)) by {
                    assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
                        (if n1[i].parent == 0xFFFF_FFFFu32 { n1[i].depth == 0 } else {
                            n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                            && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
                        }) by {
                        if i != idx {
                            assert(n1[i] == n0[i]);
                        }
                    }
                }
                assert forall|p: int| 0 <= p < n1.len() && (#[trigger] n1[p]).present implies
                    n1[p].children as int == cm_child_count(n1, p, n1.len() as int) by {
                    lemma_cm_child_count_revive(n0, n1, p, n0.len() as int, idx);
                    if p == idx {
                        assert(n1[p].children == 0);
                        assert(cm_child_count(n0, p, n0.len() as int) == 0);
                    } else {
                        assert(n1[p] == n0[p]);
                        assert(n0[p].children as int == cm_child_count(n0, p, n0.len() as int));
                    }
                }
                assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
                    &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
                    &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
                    &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
                    &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
                    &&& n1[i].slot_refs as int == cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int)
                } by {
                    lemma_cm_refs_push(s0, s1, cm_id(i, n1[i].gen));
                    if i == idx {
                        assert(n1[i].state == 1u8);
                        assert(n1[i].slot_refs == 1);
                        assert(cm_refs(s0, id, s0.len() as int) == 0);
                    } else {
                        assert(n1[i] == n0[i]);
                        assert(cm_id(i, n0[i].gen) != id);
                    }
                }
                assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
                    n1.len() <= 0xFFFF_FFFEusize
                    && cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == 0
                    && cm_child_count(n1, i, n1.len() as int) == 0 by {
                    assert(i != idx);
                    assert(n1[i] == n0[i]);
                    lemma_cm_refs_push(s0, s1, cm_id(i, n0[i].gen));
                    lemma_cm_child_count_revive(n0, n1, i, n0.len() as int, idx);
                    if cm_id(i, n0[i].gen) == id {
                        lemma_cm_id_injective(i, n0[i].gen, idx, gen);
                    }
                }
                assert(cm_i3(n1, s1));
                assert(cm_shadow(n1, s1)) by {
                    assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
                        let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                        &&& s1[s].cap / 0x1_0000_0000u64 >= 1
                        &&& k < n1.len()
                        &&& cm_live(n1[k])
                        &&& n1[k].gen as u64 == s1[s].cap % 0x1_0000_0000u64
                        &&& n1[k].koid == s1[s].koid
                        &&& n1[k].object == s1[s].object
                        &&& n1[k].otype == s1[s].otype
                        &&& n1[k].rights == s1[s].rights
                        &&& n1[k].owner == s1[s].pid
                    } by {
                        if s < s0.len() {
                            let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                            assert(k != idx);
                            assert(n1[k] == n0[k]);
                        } else {
                            assert(s1[s].cap == id);
                        }
                    }
                    assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
                        !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
                        if b < s0.len() {
                        } else {
                            assert(s1[b].pid == pid && s1[b].handle == handle);
                            assert(a < s0.len());
                            assert(s1[a] == s0[a]);
                        }
                    }
                }
                lemma_cm_free_pop(n0, head0);
                assert(cm_free_ok(n1, *free_head)) by {
                    assert(*free_head == new_head);
                    lemma_cm_free_chain_transfer(n0, n1, new_head, idx);
                    assert forall|k: int| 0 <= k < n1.len() && (#[trigger] n1[k]).present implies
                        n1[k].next_free == 0xFFFF_FFFFu32 && !n1[k].retired by {
                        if k != idx {
                            assert(n1[k] == n0[k]);
                        }
                    }
                    assert forall|k: int| 0 <= k < n1.len() && (#[trigger] n1[k]).retired implies
                        !n1[k].present && n1[k].state == 0u8 && n1[k].next_free == 0xFFFF_FFFFu32 by {
                        assert(k != idx);
                        assert(n1[k] == n0[k]);
                    }
                    assert forall|k: int|
                        0 <= k < n1.len() && !n1[k].present && !n1[k].retired && n1[k].state == 0u8 implies
                        cm_free_has(n1, *free_head, k, (n1.len() as int) + 1) by {
                        assert(k != idx);
                        assert(n1[k] == n0[k]);
                        assert(cm_free_has(n0, head0, k, (n0.len() as int) + 1));
                        lemma_cm_free_has_tail(n0, head0, k, (n0.len() as int) + 1);
                        lemma_cm_free_has_longer(
                            n0,
                            new_head,
                            k,
                            n0.len() as int,
                            (n0.len() as int) + 1,
                        );
                        assert(!cm_free_has(n0, new_head, idx, (n0.len() as int) + 1));
                        lemma_cm_free_has_transfer(n0, n1, new_head, k, idx, (n0.len() as int) + 1);
                    }
                }
            }
        }
    }
    ok
}



proof fn lemma_cm_delta_children_prefix_zero(a: Seq<CapModelNode>, b: Seq<CapModelNode>, q: int, h: int)
    requires
        0 <= h <= a.len(),
        h <= b.len(),
        forall|j: int| 0 <= j < h ==> a[j].present == b[j].present && a[j].parent == b[j].parent,
    ensures
        cm_delta_children(a, b, q, h) == 0,
    decreases h
{
    if h > 0 {
        lemma_cm_delta_children_prefix_zero(a, b, q, h - 1);
    }
}

proof fn lemma_cm_delta_refs_prefix(a: Seq<CapShadowSlot>, b: Seq<CapShadowSlot>, id: u64, h: int)
    requires
        0 <= h <= a.len(),
        h <= b.len(),
        forall|j: int| 0 <= j < h ==> a[j].cap == b[j].cap,
    ensures
        cm_delta_refs(a, b, id, h) == 0,
    decreases h
{
    if h > 0 {
        lemma_cm_delta_refs_prefix(a, b, id, h - 1);
    }
}

proof fn lemma_cm_child_count_insert(
    old: Seq<CapModelNode>,
    new: Seq<CapModelNode>,
    q: int,
    hi: int,
    idx: int,
    parent: int,
)
    requires
        0 <= hi <= old.len(),
        hi <= new.len(),
        0 <= idx < old.len(),
        idx < new.len(),
        forall|j: int| 0 <= j < hi && j != idx ==> old[j].present == new[j].present && old[j].parent == new[j].parent,
        idx < hi ==> !old[idx].present,
        idx < hi ==> new[idx].present && new[idx].parent as int == parent,
    ensures
        cm_child_count(new, q, hi) == cm_child_count(old, q, hi)
            + if idx < hi && q == parent { 1int } else { 0int },
    decreases hi
{
    if hi > 0 {
        lemma_cm_child_count_insert(old, new, q, hi - 1, idx, parent);
    }
}

#[verifier::rlimit(30)]
fn verified_cap_model_derive(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: &mut u32,
    limit: usize,
    parent_slot: usize,
    pid: u32,
    handle: u32,
    rights: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEusize,
        cm_inv(old(nodes)@, old(slots)@, *old(free_head)),
        forall|s: int| 0 <= s < old(slots)@.len() ==> (#[trigger] old(slots)@[s]).pid != pid
            || old(slots)@[s].handle != handle,
    ensures
        !ok ==> nodes@ == old(nodes)@ && slots@ == old(slots)@ && *free_head == *old(free_head),
        ok ==> cm_inv(nodes@, slots@, *free_head),
        ok ==> slots@.len() == old(slots)@.len() + 1,
        ok ==> {
            let idx = if *old(free_head) == 0xFFFF_FFFFu32 {
                old(nodes)@.len() as int
            } else {
                *old(free_head) as int
            };
            let gen = if *old(free_head) == 0xFFFF_FFFFu32 {
                1u32
            } else {
                old(nodes)@[idx].gen
            };
            &&& slots@[old(slots)@.len() as int].pid == pid
            &&& slots@[old(slots)@.len() as int].handle == handle
            &&& slots@[old(slots)@.len() as int].cap == cm_id(idx, gen)
            &&& slots@[old(slots)@.len() as int].rights == rights
            &&& nodes@[idx].parent != 0xFFFF_FFFFu32
            &&& nodes@[idx].gen == gen
            &&& (*old(free_head) == 0xFFFF_FFFFu32 ==> nodes@.len() == old(nodes)@.len() + 1)
            &&& (*old(free_head) != 0xFFFF_FFFFu32 ==> nodes@.len() == old(nodes)@.len()
                && *free_head == old(nodes)@[*old(free_head) as int].next_free)
        },
        // permission monotonicity: derived rights are a subset of the parent's
        ok ==> parent_slot < old(slots)@.len()
            && (rights & !old(slots)@[parent_slot as int].rights) == 0,
{
    let ghost n0 = nodes@;
    let ghost s0 = slots@;
    let ghost head0: u32 = *free_head;
    let ok = smros_cap_model_derive_body!(
        verus_exec_expr, nodes, slots, free_head, limit, parent_slot, pid, handle, rights
    );
    if ok {
        proof {
            let n1 = nodes@;
            let s1 = slots@;
            if head0 == 0xFFFF_FFFFu32 {
            let idx = n0.len() as int;
            let id = cm_id(idx, 1u32);
            let pslot = s0[parent_slot as int];
            let p = ((pslot.cap / 0x1_0000_0000u64) - 1) as int;
            assert(parent_slot < s0.len());
            assert(pslot.cap != 0);
            assert(p < n0.len());
            let parent = n0[p];
            assert(cm_live(parent));
            assert(parent.gen as u64 == pslot.cap % 0x1_0000_0000u64);
            assert(parent.rights == pslot.rights);
            assert((rights & !parent.rights) == 0);
            assert(n1.len() == n0.len() + 1);
            assert(s1.len() == s0.len() + 1);
            let nn = n1[idx];
            assert(nn.present && nn.gen == 1u32 && nn.state == 1u8);
            assert(nn.parent as int == p);
            assert(nn.depth as int == parent.depth as int + 1);
            assert(nn.rights == rights && nn.owner == pid && nn.slot_refs == 1 && nn.children == 0);
            assert(nn.koid == parent.koid && nn.object == parent.object && nn.otype == parent.otype);
            assert(n1[p].children == parent.children + 1);
            assert(n1[p].present == parent.present && n1[p].parent == parent.parent && n1[p].rights == parent.rights);
            assert(n1[p].gen == parent.gen && n1[p].state == parent.state && n1[p].owner == parent.owner);
            assert(n1[p].depth == parent.depth && n1[p].slot_refs == parent.slot_refs);
            assert(forall|j: int| 0 <= j < n0.len() && j != p ==> n1[j] == n0[j]);
            assert(forall|j: int| 0 <= j < s0.len() ==> s1[j] == s0[j]);
            let ns = s1[s0.len() as int];
            assert(ns.cap == id && ns.pid == pid && ns.handle == handle && ns.rights == rights);
            assert(ns.koid == parent.koid && ns.object == parent.object && ns.otype == parent.otype);
            assert(id as int == (idx + 1) * 0x1_0000_0000int + 1);
            assert(id != 0);

            assert forall|i: int| 0 <= i < n0.len() && (#[trigger] n0[i]).present implies cm_id(i, n0[i].gen) != id by {
                if cm_id(i, n0[i].gen) == id {
                    lemma_cm_id_injective(i, n0[i].gen, idx, 1u32);
                }
            }
            lemma_cm_refs_unreferenced_id(n0, s0, id, s0.len() as int);
            lemma_cm_no_children_of_new(n0, idx, n0.len() as int);

            // I1
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
                n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
                if i < n0.len() {
                    assert(n0[i].parent < n0.len());
                    assert(n1[n1[i].parent as int].rights == n0[n0[i].parent as int].rights);
                } else {
                    assert(n1[p].rights == parent.rights);
                }
            }
            // I2
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
                (if n1[i].parent == 0xFFFF_FFFFu32 { n1[i].depth == 0 } else {
                    n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                    && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
                }) by {
                if i < n0.len() && n0[i].parent != 0xFFFF_FFFFu32 {
                    assert(n1[n1[i].parent as int].depth == n0[n0[i].parent as int].depth);
                }
            }
            // children counts completed
            assert forall|q: int| 0 <= q < n1.len() && (#[trigger] n1[q]).present implies
                n1[q].children as int == cm_child_count(n1, q, n1.len() as int) by {
                lemma_cm_child_count_update(n0, n1, q, n0.len() as int);
                lemma_cm_delta_children_prefix_zero(n0, n1, q, n0.len() as int);
                if q < n0.len() {
                    assert(n1[q].present == n0[q].present);
                    if q == p {
                        assert(n1[q].children == n0[q].children + 1);
                    } else {
                        assert(n1[q] == n0[q]);
                    }
                } else {
                    assert(q == idx);
                    assert(nn.parent as int == p);
                    assert(p != idx);
                }
            }
            // refs
            assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
                &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
                &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
                &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
                &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
                &&& n1[i].slot_refs as int == cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int)
            } by {
                lemma_cm_refs_push(s0, s1, cm_id(i, n1[i].gen));
                if i < n0.len() {
                    assert(n1[i].gen == n0[i].gen);
                    assert(n1[i].slot_refs == n0[i].slot_refs);
                    assert(n1[i].state == n0[i].state);
                    if cm_id(i, n0[i].gen) == id {
                        lemma_cm_id_injective(i, n0[i].gen, idx, 1u32);
                    }
                    if n1[i].state == 3u8 {
                        if i == p {
                        } else {
                            assert(n1[i] == n0[i]);
                        }
                    }
                }
            }
            assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
                n1.len() <= 0xFFFF_FFFEusize
                && cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == 0
                && cm_child_count(n1, i, n1.len() as int) == 0 by {
                assert(i < n0.len());
                assert(i != p);
                assert(n1[i] == n0[i]);
                lemma_cm_refs_push(s0, s1, cm_id(i, n0[i].gen));
                lemma_cm_child_count_update(n0, n1, i, n0.len() as int);
                lemma_cm_delta_children_prefix_zero(n0, n1, i, n0.len() as int);
                if cm_id(i, n0[i].gen) == id {
                    lemma_cm_id_injective(i, n0[i].gen, idx, 1u32);
                }
                assert(p != i);
            }
            assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies
                s1[s].cap / 0x1_0000_0000u64 >= 1
                && s1[s].cap / 0x1_0000_0000u64 <= n1.len() by {
            }
            assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
                let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                &&& s1[s].cap / 0x1_0000_0000u64 >= 1
                &&& k < n1.len()
                &&& cm_live(n1[k])
                &&& n1[k].gen as u64 == s1[s].cap % 0x1_0000_0000u64
                &&& n1[k].koid == s1[s].koid
                &&& n1[k].object == s1[s].object
                &&& n1[k].otype == s1[s].otype
                &&& n1[k].rights == s1[s].rights
                &&& n1[k].owner == s1[s].pid
            } by {
                if s < s0.len() {
                    let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                    assert(k < n0.len());
                    if k == p {
                        assert(n1[p].state == parent.state);
                        assert(n1[p].gen == parent.gen);
                    } else {
                        assert(n1[k] == n0[k]);
                    }
                } else {
                    assert(s1[s].cap / 0x1_0000_0000u64 == idx + 1) by {
                        assert(id / 0x1_0000_0000u64 == idx + 1);
                    }
                }
            }
            assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
                !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
                if b < s0.len() as int {
                } else {
                    assert(s1[b].pid == pid);
                    assert(a < s0.len());
                    assert(s0[a].pid != pid || s0[a].handle != handle);
                    assert(s1[a] == s0[a]);
                }
            }
            assert(n1[idx as int].next_free == 0xFFFF_FFFFu32 && n1[idx as int].retired == false);
            assert(n1[p].next_free == n0[p].next_free && n1[p].retired == n0[p].retired && n1[p].present);
            assert(*free_head == head0);
            assert(cm_free_ok(n1, *free_head)) by {
                assert(cm_free_chain_ok(n1, head0, (n1.len() as int) + 1, Set::<int>::empty()));
            }
            } else {
                let idx = head0 as int;
                let gen = n0[idx].gen;
                let id = cm_id(idx, gen);
                let pslot = s0[parent_slot as int];
                let p = ((pslot.cap / 0x1_0000_0000u64) - 1) as int;
                let parent = n0[p];
                let new_head = n0[idx].next_free;
                assert(pslot.cap != 0);
                assert(cm_live(parent));
                assert(p != idx);
                assert(n1.len() == n0.len());
                assert(s1.len() == s0.len() + 1);
                assert(forall|j: int| 0 <= j < s0.len() ==> s1[j] == s0[j]);
                assert(*free_head == new_head);
                assert(forall|j: int| 0 <= j < n0.len() && j != idx && j != p ==> n1[j] == n0[j]);
                assert(n1[p].children == parent.children + 1);
                assert(n1[p].present && n1[p].parent == parent.parent && n1[p].rights == parent.rights);
                assert(n1[p].gen == parent.gen && n1[p].state == parent.state && n1[p].next_free == parent.next_free);
                assert(n1[p].retired == parent.retired && n1[p].slot_refs == parent.slot_refs && n1[p].depth == parent.depth);
                let nn = n1[idx];
                let ns = s1[s0.len() as int];
                assert(!n0[idx].present);
                assert(nn.present && nn.gen == gen && nn.state == 1u8 && nn.parent as int == p);
                assert(nn.depth as int == parent.depth as int + 1);
                assert(nn.rights == rights && nn.slot_refs == 1 && nn.children == 0 && nn.owner == pid);
                assert(nn.next_free == 0xFFFF_FFFFu32 && nn.retired == false);
                assert((rights & !parent.rights) == 0);
                assert(ns.cap == id && ns.pid == pid && ns.handle == handle && ns.rights == rights);
                assert forall|i: int| 0 <= i < n0.len() && (#[trigger] n0[i]).present implies cm_id(i, n0[i].gen) != id by {
                    if cm_id(i, n0[i].gen) == id {
                        lemma_cm_id_injective(i, n0[i].gen, idx, gen);
                    }
                }
                lemma_cm_refs_zero_absent(s0, n0, idx, s0.len() as int);
                assert(cm_i1(n1)) by {
                    assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
                        n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                        && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
                        if i == idx {
                            assert(n1[p].rights == parent.rights);
                        } else if i == p {
                            assert(n1[i].parent == parent.parent);
                        } else {
                            assert(n1[i] == n0[i]);
                        }
                    }
                }
                assert(cm_i2(n1)) by {
                    assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
                        (if n1[i].parent == 0xFFFF_FFFFu32 { n1[i].depth == 0 } else {
                            n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                            && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
                        }) by {
                        if i == idx {
                            assert(n1[p].depth == parent.depth);
                        } else if i != p {
                            assert(n1[i] == n0[i]);
                        }
                    }
                }
                assert forall|q: int| 0 <= q < n1.len() && (#[trigger] n1[q]).present implies
                    n1[q].children as int == cm_child_count(n1, q, n1.len() as int) by {
                    lemma_cm_child_count_insert(n0, n1, q, n0.len() as int, idx, p);
                    if q == p {
                        assert(n1[q].children == n0[q].children + 1);
                        assert(n0[q].children as int == cm_child_count(n0, q, n0.len() as int));
                    } else if q == idx {
                        assert(n1[q].children == 0);
                        assert(cm_child_count(n0, q, n0.len() as int) == 0);
                    } else {
                        assert(n1[q] == n0[q]);
                    }
                }
                assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
                    &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
                    &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
                    &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
                    &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
                    &&& n1[i].slot_refs as int == cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int)
                } by {
                    lemma_cm_refs_push(s0, s1, cm_id(i, n1[i].gen));
                    if i == idx {
                        assert(cm_refs(s0, id, s0.len() as int) == 0);
                        assert(n1[i].slot_refs == 1);
                    } else {
                        assert(n1[i].gen == n0[i].gen);
                        assert(n1[i].slot_refs == n0[i].slot_refs);
                        assert(n1[i].state == n0[i].state);
                        assert(cm_id(i, n0[i].gen) != id);
                    }
                }
                assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
                    cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == 0
                    && cm_child_count(n1, i, n1.len() as int) == 0 by {
                    assert(i != idx);
                    assert(n1[i].present == n0[i].present);
                    assert(n1[i].gen == n0[i].gen);
                    lemma_cm_refs_push(s0, s1, cm_id(i, n0[i].gen));
                    lemma_cm_child_count_insert(n0, n1, i, n0.len() as int, idx, p);
                }
                assert(cm_i3(n1, s1));
                assert(cm_shadow(n1, s1)) by {
                    assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
                        let k2 = (s1[s].cap / 0x1_0000_0000u64) - 1;
                        &&& k2 < n1.len()
                        &&& cm_live(n1[k2])
                        &&& n1[k2].gen as u64 == s1[s].cap % 0x1_0000_0000u64
                        &&& n1[k2].koid == s1[s].koid
                        &&& n1[k2].object == s1[s].object
                        &&& n1[k2].otype == s1[s].otype
                        &&& n1[k2].rights == s1[s].rights
                        &&& n1[k2].owner == s1[s].pid
                    } by {
                        if s < s0.len() {
                            let k2 = (s1[s].cap / 0x1_0000_0000u64) - 1;
                            assert(k2 != idx);
                            if k2 == p {
                                assert(n1[p].state == parent.state && n1[p].gen == parent.gen);
                                assert(n1[p].rights == parent.rights && n1[p].owner == parent.owner);
                                assert(n1[p].koid == parent.koid);
                            } else {
                                assert(n1[k2] == n0[k2]);
                            }
                        }
                    }
                }
                lemma_cm_free_pop(n0, head0);
                assert(cm_free_ok(n1, *free_head)) by {
                    assert(*free_head == new_head);
                    assert forall|j: int| 0 <= j < n0.len() && j != idx implies
                        n1[j].next_free == n0[j].next_free && n1[j].present == n0[j].present
                        && n1[j].retired == n0[j].retired && n1[j].state == n0[j].state by {
                        if j == p {
                            assert(n1[p].state == parent.state);
                        } else {
                            assert(n1[j] == n0[j]);
                        }
                    }
                    lemma_cm_free_chain_transfer(n0, n1, new_head, idx);
                    assert forall|k: int|
                        0 <= k < n1.len() && !n1[k].present && !n1[k].retired && n1[k].state == 0u8 implies
                        cm_free_has(n1, *free_head, k, (n1.len() as int) + 1) by {
                        assert(k != idx);
                        assert(n1[k].present == n0[k].present && n1[k].retired == n0[k].retired && n1[k].state == n0[k].state);
                        assert(cm_free_has(n0, head0, k, (n0.len() as int) + 1));
                        lemma_cm_free_has_tail(n0, head0, k, (n0.len() as int) + 1);
                        lemma_cm_free_has_longer(n0, new_head, k, n0.len() as int, (n0.len() as int) + 1);
                        assert(!cm_free_has(n0, new_head, idx, (n0.len() as int) + 1));
                        lemma_cm_free_has_transfer(n0, n1, new_head, k, idx, (n0.len() as int) + 1);
                    }
                }
            }
        }
    }
    ok
}



proof fn lemma_cm_refs_lower(slots: Seq<CapShadowSlot>, id: u64, hi: int, lo: int)
    requires
        0 <= lo <= hi <= slots.len(),
    ensures
        cm_refs(slots, id, lo) <= cm_refs(slots, id, hi),
    decreases hi - lo
{
    if lo < hi {
        lemma_cm_refs_lower(slots, id, hi - 1, lo);
    }
}

proof fn lemma_cm_refs_nonneg(slots: Seq<CapShadowSlot>, id: u64, hi: int)
    requires
        0 <= hi <= slots.len(),
    ensures
        cm_refs(slots, id, hi) >= 0,
    decreases hi
{
    if hi > 0 {
        lemma_cm_refs_nonneg(slots, id, hi - 1);
    }
}

proof fn lemma_cm_two_refs(slots: Seq<CapShadowSlot>, id: u64, a: int, b: int, hi: int)
    requires
        0 <= a < b < hi <= slots.len(),
        slots[a].cap == id,
        slots[b].cap == id,
    ensures
        cm_refs(slots, id, hi) >= 2,
    decreases hi
{
    if hi - 1 > b {
        lemma_cm_two_refs(slots, id, a, b, hi - 1);
    } else {
        assert(hi - 1 == b);
        assert(slots[hi - 1].cap == id);
        if b > a + 1 {
            lemma_cm_refs_lower(slots, id, b, a + 1);
        }
        assert(cm_refs(slots, id, a + 1) == cm_refs(slots, id, a) + (if slots[a].cap == id { 1int } else { 0int }));
        assert(cm_refs(slots, id, a) >= 0) by {
            lemma_cm_refs_nonneg(slots, id, a);
        }
    }
}

proof fn lemma_cm_unique_ref(slots: Seq<CapShadowSlot>, id: u64, si: int)
    requires
        0 <= si < slots.len(),
        slots[si].cap == id,
        cm_refs(slots, id, slots.len() as int) == 1,
    ensures
        forall|j: int| 0 <= j < slots.len() && (#[trigger] slots[j]).cap == id ==> j == si,
{
    assert forall|j: int| 0 <= j < slots.len() && (#[trigger] slots[j]).cap == id implies j == si by {
        if j < si {
            lemma_cm_two_refs(slots, id, j, si, slots.len() as int);
        } else if j > si {
            lemma_cm_two_refs(slots, id, si, j, slots.len() as int);
        }
    }
}

#[verifier::rlimit(20)]
fn verified_cap_model_transfer(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: u32,
    slot: usize,
    src: u32,
    dest: u32,
) -> (ok: bool)
    requires
        cm_inv(old(nodes)@, old(slots)@, free_head),
        forall|s: int| 0 <= s < old(slots)@.len() && s != slot as int ==>
            (#[trigger] old(slots)@[s]).pid != dest
            || slot >= old(slots)@.len()
            || old(slots)@[s].handle != old(slots)@[slot as int].handle,
    ensures
        !ok ==> nodes@ == old(nodes)@ && slots@ == old(slots)@,
        ok ==> cm_inv(nodes@, slots@, free_head),
        ok ==> slot < old(slots)@.len(),
        ok ==> nodes@.len() == old(nodes)@.len() && slots@.len() == old(slots)@.len(),
        ok ==> slots@[slot as int].pid == dest
            && slots@[slot as int].handle == old(slots)@[slot as int].handle
            && slots@[slot as int].cap == old(slots)@[slot as int].cap,
        // owner sync is part of the same successful step
        ok ==> slots@[slot as int].cap != 0 ==> {
            let k = (slots@[slot as int].cap / 0x1_0000_0000u64) - 1;
            nodes@[k as int].owner == dest
        },
        ok ==> forall|s: int| 0 <= s < slots@.len() && s != slot as int ==> (#[trigger] slots@[s]) == old(slots)@[s],
{
    let ghost n0 = nodes@;
    let ghost s0 = slots@;
    let ok = smros_cap_model_transfer_body!(verus_exec_expr, nodes, slots, slot, src, dest);
    if ok {
        proof {
            let n1 = nodes@;
            let s1 = slots@;
            let si = slot as int;
            assert(si < s0.len());
            let s = s0[si];
            assert(s.pid == src);
            assert(s1.len() == s0.len());
            assert(n1.len() == n0.len());
            assert(forall|j: int| 0 <= j < s0.len() && j != si ==> s1[j] == s0[j]);
            assert(s1[si].pid == dest && s1[si].handle == s.handle && s1[si].cap == s.cap);
            assert(s1[si].koid == s.koid && s1[si].object == s.object && s1[si].otype == s.otype && s1[si].rights == s.rights);
            if s.cap == 0 {
                assert(n1 == n0);
            } else {
                let k = (s.cap / 0x1_0000_0000u64) - 1;
                assert(k < n0.len());
                assert(forall|j: int| 0 <= j < n0.len() && j != k ==> n1[j] == n0[j]);
                assert(n1[k].owner == dest);
                assert(n1[k].present == n0[k].present && n1[k].gen == n0[k].gen && n1[k].state == n0[k].state);
                assert(n1[k].rights == n0[k].rights && n1[k].parent == n0[k].parent && n1[k].depth == n0[k].depth);
                assert(n1[k].children == n0[k].children && n1[k].slot_refs == n0[k].slot_refs);
                assert(n1[k].koid == n0[k].koid && n1[k].object == n0[k].object && n1[k].otype == n0[k].otype);
                assert(n0[k].slot_refs == 1);
                // the only slot naming this node is si
                assert(cm_refs(s0, s.cap, s0.len() as int) == 1);
                lemma_cm_unique_ref(s0, s.cap, si);
            }

            // caps unchanged, so reference counts are unchanged
            assert(forall|j: int| 0 <= j < s0.len() ==> s1[j].cap == s0[j].cap);
            lemma_cm_refs_same(s1, s0, 0u64, s0.len() as int);
            assert forall|i: int| 0 <= i < n0.len() implies
                cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
                assert(n1[i].gen == n0[i].gen);
                lemma_cm_refs_same(s1, s0, cm_id(i, n0[i].gen), s0.len() as int);
            }
            assert(forall|i: int| 0 <= i < n0.len() ==> n1[i].present == n0[i].present && n1[i].parent == n0[i].parent);
            assert forall|q: int| 0 <= q < n0.len() implies
                cm_child_count(n1, q, n1.len() as int) == cm_child_count(n0, q, n0.len() as int) by {
                lemma_cm_child_count_same(n1, n0, q, n0.len() as int);
            }
            assert(cm_i1(n1)) by {
                assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
                    n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                    && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
                    assert(n0[i].parent < n0.len());
                }
            }
            assert(cm_i2(n1)) by {
                assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
                    (if n1[i].parent == 0xFFFF_FFFFu32 { n1[i].depth == 0 } else {
                        n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                        && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
                    }) by {
                }
            }
            assert(cm_i3(n1, s1));
            assert forall|x: int| 0 <= x < s1.len() && (#[trigger] s1[x]).cap != 0 implies {
                let k2 = (s1[x].cap / 0x1_0000_0000u64) - 1;
                &&& s1[x].cap / 0x1_0000_0000u64 >= 1
                &&& k2 < n1.len()
                &&& cm_live(n1[k2])
                &&& n1[k2].gen as u64 == s1[x].cap % 0x1_0000_0000u64
                &&& n1[k2].koid == s1[x].koid
                &&& n1[k2].object == s1[x].object
                &&& n1[k2].otype == s1[x].otype
                &&& n1[k2].rights == s1[x].rights
                &&& n1[k2].owner == s1[x].pid
            } by {
                let k2 = (s1[x].cap / 0x1_0000_0000u64) - 1;
                assert(k2 < n0.len());
                if x == si {
                    assert(s.cap != 0);
                    let k = (s.cap / 0x1_0000_0000u64) - 1;
                    assert(k2 == k);
                    assert(n1[k].owner == dest);
                } else {
                    assert(s1[x] == s0[x]);
                    if s.cap != 0 {
                        let k = (s.cap / 0x1_0000_0000u64) - 1;
                        if k2 == k {
                            // only si names this node
                            assert(s0[x].cap == s.cap) by {
                                assert(s.cap as int == (k + 1) * 0x1_0000_0000int + n0[k].gen as int) by {
                                    let tag = s.cap / 0x1_0000_0000u64;
                                    let g = s.cap % 0x1_0000_0000u64;
                                    assert(s.cap as int == tag as int * 0x1_0000_0000int + g as int);
                                }
                            }
                        } else {
                            assert(n1[k2] == n0[k2]);
                        }
                    } else {
                        assert(n1[k2] == n0[k2]);
                    }
                }
            }
            assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
                !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
                if a != si && b != si {
                } else if b == si {
                    assert(s1[a] == s0[a]);
                    assert(s0[a].pid != dest || s0[a].handle != s.handle);
                } else {
                    assert(a == si);
                    assert(s1[b] == s0[b]);
                    assert(s0[b].pid != dest || s0[b].handle != s.handle);
                    // old uniqueness between si and b
                    if s0[si].pid == s0[b].pid && s0[si].handle == s0[b].handle {
                        assert(false);
                    }
                }
            }
            assert(cm_shadow(n1, s1));
            assert forall|j: int| 0 <= j < n0.len() implies
                n1[j].next_free == n0[j].next_free && n1[j].present == n0[j].present
                && n1[j].retired == n0[j].retired && n1[j].state == n0[j].state by {
                assert(n1[j].gen == n0[j].gen);
            }
            assert(cm_free_chain_ok(n0, free_head, (n0.len() as int) + 1, Set::<int>::empty()));
            lemma_cm_free_has_not_negative(n0, free_head, (n0.len() as int) + 1);
            lemma_cm_free_chain_transfer_fuel(
                n0,
                n1,
                free_head,
                -1,
                (n0.len() as int) + 1,
                Set::<int>::empty(),
            );
            assert(cm_free_ok(n1, free_head)) by {
                assert forall|k: int|
                    0 <= k < n1.len() && !n1[k].present && !n1[k].retired && n1[k].state == 0u8 implies
                    cm_free_has(n1, free_head, k, (n1.len() as int) + 1) by {
                    assert(cm_free_has(n0, free_head, k, (n0.len() as int) + 1));
                    lemma_cm_free_has_transfer(n0, n1, free_head, k, -1, (n0.len() as int) + 1);
                }
            }
        }
    }
    ok
}

proof fn lemma_cm_refs_skip_zero(slots: Seq<CapShadowSlot>, id: u64, lo: int, hi: int)
    requires
        0 <= lo <= hi <= slots.len(),
        id != 0,
        forall|t: int| lo <= t < hi ==> (#[trigger] slots[t]).cap == 0,
    ensures
        cm_refs(slots, id, hi) == cm_refs(slots, id, lo),
    decreases hi - lo
{
    if lo < hi {
        lemma_cm_refs_skip_zero(slots, id, lo, hi - 1);
    }
}

pub open spec fn cm_parent_prefix(slots: Seq<CapShadowSlot>, pid: u32, hi: int) -> int
    decreases hi
{
    if hi <= 0 {
        0
    } else {
        cm_parent_prefix(slots, pid, hi - 1) + if slots[hi - 1].pid == pid { 1int } else { 0int }
    }
}

pub open spec fn cm_child_of(s: CapShadowSlot, child_pid: u32) -> CapShadowSlot {
    CapShadowSlot {
        pid: child_pid,
        handle: s.handle,
        cap: 0,
        koid: s.koid,
        object: s.object,
        otype: s.otype,
        rights: s.rights,
    }
}

pub open spec fn cm_strictly_increasing(src: Seq<int>) -> bool {
    forall|a: int, b: int| 0 <= a < b < src.len() ==> #[trigger] src[a] < #[trigger] src[b]
}

proof fn lemma_fork_parent_prefix_step(slots: Seq<CapShadowSlot>, pid: u32, hi: int)
    requires
        0 < hi <= slots.len(),
    ensures
        cm_parent_prefix(slots, pid, hi)
            == cm_parent_prefix(slots, pid, hi - 1)
                + if slots[hi - 1].pid == pid { 1int } else { 0int },
{
    reveal_with_fuel(cm_parent_prefix, 2);
}

proof fn lemma_fork_src_push_increasing(src: Seq<int>, next: int)
    requires
        cm_strictly_increasing(src),
        forall|k: int| 0 <= k < src.len() ==> #[trigger] src[k] < next,
    ensures
        cm_strictly_increasing(src.push(next)),
{
    let src2 = src.push(next);
    assert forall|a: int, b: int| 0 <= a < b < src2.len() implies #[trigger] src2[a] < #[trigger] src2[b] by {
        if b < src.len() {
            assert(src2[a] == src[a]);
            assert(src2[b] == src[b]);
        } else {
            assert(b == src.len());
            assert(src2[b] == next);
            assert(src2[a] == src[a]);
        }
    };
}

proof fn lemma_fork_shadow_keys(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>)
    requires
        cm_shadow(nodes, slots),
    ensures
        cm_keys_unique_below(slots, slots.len() as int),
{
    assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
        !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
        assert(slots[a].pid == slots[a].pid);
        assert(slots[b].pid == slots[b].pid);
    };
}

proof fn lemma_fork_kids_unique(
    s0: Seq<CapShadowSlot>,
    src: Seq<int>,
    kids: Seq<CapShadowSlot>,
    parent_pid: u32,
    child_pid: u32,
)
    requires
        cm_keys_unique_below(s0, s0.len() as int),
        cm_strictly_increasing(src),
        kids.len() == src.len(),
        forall|k: int|
            0 <= k < src.len() ==> 0 <= src[k] < s0.len() && s0[src[k]].pid == parent_pid
                && #[trigger] kids[k] == cm_child_of(s0[src[k]], child_pid),
    ensures
        cm_keys_unique_below(kids, kids.len() as int),
{
    assert forall|a: int, b: int| 0 <= a < b < kids.len() implies
        !((#[trigger] kids[a]).pid == (#[trigger] kids[b]).pid && kids[a].handle == kids[b].handle) by {
        assert(0 <= a < b < src.len());
        assert(src[a] < src[b]);
        assert(kids[a] == cm_child_of(s0[src[a]], child_pid));
        assert(kids[b] == cm_child_of(s0[src[b]], child_pid));
        assert(s0[src[a]].pid == parent_pid);
        assert(s0[src[b]].pid == parent_pid);
        assert(s0[src[a]].pid == s0[src[b]].pid);
        assert(0 <= src[a] < src[b] < s0.len());
        assert(kids[a].handle == s0[src[a]].handle);
        assert(kids[b].handle == s0[src[b]].handle);
    };
}

proof fn lemma_fork_keys_unique_concat(s0: Seq<CapShadowSlot>, kids: Seq<CapShadowSlot>, child_pid: u32)
    requires
        cm_keys_unique_below(s0, s0.len() as int),
        cm_keys_unique_below(kids, kids.len() as int),
        forall|t: int| 0 <= t < s0.len() ==> (#[trigger] s0[t]).pid != child_pid,
        forall|k: int| 0 <= k < kids.len() ==> (#[trigger] kids[k]).pid == child_pid,
    ensures
        cm_keys_unique_below(s0 + kids, (s0.len() + kids.len()) as int),
{
    let s1 = s0 + kids;
    assert(s1.len() == s0.len() + kids.len());
    assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
        !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
        if b < s0.len() {
            assert(s1[a] == s0[a]);
            assert(s1[b] == s0[b]);
        } else if a >= s0.len() {
            let ia = a - s0.len();
            let ib = b - s0.len();
            assert(0 <= ia < ib);
            assert(ib < kids.len());
            assert(s1[a] == kids[ia]);
            assert(s1[b] == kids[ib]);
        } else {
            let ib = b - s0.len();
            assert(0 <= ib < kids.len());
            assert(s1[a] == s0[a]);
            assert(s1[b] == kids[ib]);
            assert(s0[a].pid != child_pid);
            assert(kids[ib].pid == child_pid);
        }
    };
}

proof fn lemma_fork_keeps_i3(nodes: Seq<CapModelNode>, s0: Seq<CapShadowSlot>, kids: Seq<CapShadowSlot>)
    requires
        cm_i3(nodes, s0),
        cm_shadow(nodes, s0),
        nodes.len() <= 0xFFFF_FFFEint,
        forall|k: int| 0 <= k < kids.len() ==> (#[trigger] kids[k]).cap == 0,
    ensures
        cm_i3(nodes, s0 + kids),
{
    let s1 = s0 + kids;
    assert(s1.len() == s0.len() + kids.len());
    assert forall|t: int| 0 <= t < s0.len() implies s1[t].cap == s0[t].cap by {
        assert(s1[t] == s0[t]);
    };
    assert forall|t: int| s0.len() <= t < s1.len() implies (#[trigger] s1[t]).cap == 0 by {
        assert(s1[t] == kids[t - s0.len()]);
    };
    assert forall|p: int| 0 <= p < nodes.len() && (#[trigger] nodes[p]).present implies
        nodes[p].children as int == cm_child_count(nodes, p, nodes.len() as int) by {};
    assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
        nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8 by {};
    assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
        nodes[i].slot_refs as int == cm_refs(s1, cm_id(i, nodes[i].gen), s1.len() as int) by {
        let id = cm_id(i, nodes[i].gen);
        lemma_cm_refs_same(s1, s0, id, s0.len() as int);
        assert(0 <= i && i < 0xFFFF_FFFEint);
        assert(id != 0) by {
            assert(id as int == (i + 1) * 0x1_0000_0000int + nodes[i].gen as int);
            assert((i + 1) * 0x1_0000_0000int >= 0x1_0000_0000int) by (nonlinear_arith)
                requires i >= 0;
        };
        lemma_cm_refs_skip_zero(s1, id, s0.len() as int, s1.len() as int);
        assert(nodes[i].slot_refs as int == cm_refs(s0, id, s0.len() as int));
    };
    assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
        cm_refs(s1, cm_id(i, nodes[i].gen), s1.len() as int) == 0 by {
        let id = cm_id(i, nodes[i].gen);
        lemma_cm_refs_same(s1, s0, id, s0.len() as int);
        lemma_cm_refs_zero_absent(s0, nodes, i, s0.len() as int);
        assert(id != 0) by {
            assert(id as int == (i + 1) * 0x1_0000_0000int + nodes[i].gen as int);
            assert((i + 1) * 0x1_0000_0000int >= 0x1_0000_0000int) by (nonlinear_arith)
                requires i >= 0;
        };
        lemma_cm_refs_skip_zero(s1, id, s0.len() as int, s1.len() as int);
        assert(cm_child_count(nodes, i, nodes.len() as int) == 0);
        assert(nodes.len() <= 0xFFFF_FFFEusize);
    };
    assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies
        s1[s].cap / 0x1_0000_0000u64 >= 1 && s1[s].cap / 0x1_0000_0000u64 <= nodes.len() by {
        if s >= s0.len() {
            assert(s1[s].cap == 0);
        }
        assert(s < s0.len());
        assert(s1[s] == s0[s]);
    };
}

proof fn lemma_fork_keeps_shadow(
    nodes: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    kids: Seq<CapShadowSlot>,
    child_pid: u32,
)
    requires
        cm_shadow(nodes, s0),
        cm_keys_unique_below(s0 + kids, (s0.len() + kids.len()) as int),
        forall|k: int| 0 <= k < kids.len() ==> (#[trigger] kids[k]).cap == 0,
    ensures
        cm_shadow(nodes, s0 + kids),
{
    let s1 = s0 + kids;
    assert forall|t: int| s0.len() <= t < s1.len() implies (#[trigger] s1[t]).cap == 0 by {
        assert(s1[t] == kids[t - s0.len()]);
    };
    assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
        let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
        &&& s1[s].cap / 0x1_0000_0000u64 >= 1
        &&& k < nodes.len()
        &&& cm_live(nodes[k])
        &&& nodes[k].gen as u64 == s1[s].cap % 0x1_0000_0000u64
        &&& nodes[k].koid == s1[s].koid
        &&& nodes[k].object == s1[s].object
        &&& nodes[k].otype == s1[s].otype
        &&& nodes[k].rights == s1[s].rights
        &&& nodes[k].owner == s1[s].pid
    } by {
        if s >= s0.len() {
            assert(s1[s].cap == 0);
        }
        assert(s < s0.len());
        assert(s1[s] == s0[s]);
    };
    assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
        !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
        assert(cm_keys_unique_below(s1, s1.len() as int));
    };
}

fn verified_cap_model_fork(
    nodes: &Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: u32,
    parent_pid: u32,
    child_pid: u32,
) -> (ok: bool)
    requires
        cm_inv(nodes@, old(slots)@, free_head),
        nodes@.len() <= 0xFFFF_FFFEint,
        parent_pid != child_pid,
        forall|s: int| 0 <= s < old(slots)@.len() ==> (#[trigger] old(slots)@[s]).pid == parent_pid,
    ensures
        !ok ==> slots@ == old(slots)@,
        ok ==> cm_inv(nodes@, slots@, free_head),
        ok ==> slots@.len() == old(slots)@.len() * 2,
        ok ==> forall|i: int| 0 <= i < old(slots)@.len() ==> (#[trigger] slots@[i]) == old(slots)@[i],
        ok ==> forall|i: int| 0 <= i < old(slots)@.len() ==>
            (#[trigger] slots@[old(slots)@.len() + i]).pid == child_pid
            && slots@[old(slots)@.len() + i].cap == 0
            && slots@[old(slots)@.len() + i].handle == old(slots)@[i].handle
            && slots@[old(slots)@.len() + i].koid == old(slots)@[i].koid
            && slots@[old(slots)@.len() + i].rights == old(slots)@[i].rights,
{
    let ghost s0 = slots@;
    let ghost count0 = slots.len();
    let ok = smros_cap_model_fork_body!(
        verus_exec_expr, slots, parent_pid, child_pid, i, [
            invariant
                i <= slots.len(),
                slots@.len() == s0.len(),
                forall|t: int| 0 <= t < slots@.len() ==> (#[trigger] slots@[t]).pid == parent_pid,
                forall|t: int| 0 <= t < slots@.len() ==> slots@[t] == s0[t],
                need as int == i as int,
            decreases slots.len() - i,
        ], [], [], j, [
            invariant
                j <= count,
                count == s0.len(),
                forall|t: int| 0 <= t < count as int ==> (#[trigger] slots@[t]).pid == parent_pid,
                forall|t: int| 0 <= t < count as int ==> slots@[t] == s0[t],
                slots@.len() == count as int + j as int,
                forall|t: int| 0 <= t < j as int ==> (#[trigger] slots@[count as int + t]).cap == 0
                    && slots@[count as int + t].pid == child_pid
                    && slots@[count as int + t].handle == s0[t].handle
                    && slots@[count as int + t].koid == s0[t].koid
                    && slots@[count as int + t].object == s0[t].object
                    && slots@[count as int + t].otype == s0[t].otype
                    && slots@[count as int + t].rights == s0[t].rights,
            decreases count - j,
        ], [], s, [], count, need, child_seen, [], [], []);
    if ok {
        proof {
            let s1 = slots@;
            assert(s1.len() == s0.len() * 2);
            assert forall|i: int| 0 <= i < s0.len() implies s1[i] == s0[i] by {}
            assert forall|i: int| 0 <= i < s0.len() implies
                (#[trigger] s1[s0.len() + i]).cap == 0 && s1[s0.len() + i].pid == child_pid
                && s1[s0.len() + i].handle == s0[i].handle by {}
            assert(cm_i1(nodes@));
            assert(cm_i2(nodes@));
            assert(cm_free_ok(nodes@, free_head));
            assert(cm_i3(nodes@, s1)) by {
                assert forall|p: int| 0 <= p < nodes@.len() && (#[trigger] nodes@[p]).present implies
                    nodes@[p].children as int == cm_child_count(nodes@, p, nodes@.len() as int) by {}
                assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
                    nodes@[i].state == 1u8 || nodes@[i].state == 2u8 || nodes@[i].state == 3u8 by {}
                assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
                    nodes@[i].slot_refs as int == cm_refs(s1, cm_id(i, nodes@[i].gen), s1.len() as int) by {
                    let id = cm_id(i, nodes@[i].gen);
                    lemma_cm_refs_same(s1, s0, id, s0.len() as int);
                    assert(0 <= i && i < 0xFFFF_FFFEint);
                    assert(id == (((i + 1) * 0x1_0000_0000int + nodes@[i].gen as int) as u64));
                    assert(id != 0);
                    assert forall|t: int| s0.len() <= t < s1.len() implies (#[trigger] s1[t]).cap == 0 by {
                        let k = t - s0.len();
                        assert(s1[s0.len() + k].cap == 0);
                    }
                    lemma_cm_refs_skip_zero(s1, id, s0.len() as int, s1.len() as int);
                    assert(nodes@[i].slot_refs as int == cm_refs(s0, id, s0.len() as int));
                }
                assert forall|i: int| 0 <= i < nodes@.len() && !(#[trigger] nodes@[i]).present implies
                    cm_refs(s1, cm_id(i, nodes@[i].gen), s1.len() as int) == 0 by {
                    let id = cm_id(i, nodes@[i].gen);
                    lemma_cm_refs_same(s1, s0, id, s0.len() as int);
                    lemma_cm_refs_zero_absent(s0, nodes@, i, s0.len() as int);
                    assert(id != 0) by {
                        assert(id as int == (i + 1) * 0x1_0000_0000int + nodes@[i].gen as int);
                        assert((i + 1) * 0x1_0000_0000int >= 0x1_0000_0000int) by (nonlinear_arith)
                            requires i >= 0;
                    }
                    assert forall|t: int| s0.len() <= t < s1.len() implies (#[trigger] s1[t]).cap == 0 by {
                        let k = t - s0.len();
                        assert(s1[s0.len() + k].cap == 0);
                    }
                    lemma_cm_refs_skip_zero(s1, id, s0.len() as int, s1.len() as int);
                    assert(cm_child_count(nodes@, i, nodes@.len() as int) == 0);
                    assert(nodes@.len() <= 0xFFFF_FFFEusize);
                }
                assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies
                    s1[s].cap / 0x1_0000_0000u64 >= 1 && s1[s].cap / 0x1_0000_0000u64 <= nodes@.len() by {
                    if s >= s0.len() {
                        let k = s - s0.len();
                        assert(s1[s0.len() + k].cap == 0);
                        assert(s1[s].cap == 0);
                    }
                    assert(s < s0.len());
                    assert(s1[s] == s0[s]);
                }
            }
            assert(cm_shadow(nodes@, s1)) by {
                assert forall|s: int| 0 <= s < s1.len() && (#[trigger] s1[s]).cap != 0 implies {
                    let k = (s1[s].cap / 0x1_0000_0000u64) - 1;
                    &&& s1[s].cap / 0x1_0000_0000u64 >= 1
                    &&& k < nodes@.len()
                    &&& cm_live(nodes@[k])
                    &&& nodes@[k].gen as u64 == s1[s].cap % 0x1_0000_0000u64
                    &&& nodes@[k].koid == s1[s].koid
                    &&& nodes@[k].object == s1[s].object
                    &&& nodes@[k].otype == s1[s].otype
                    &&& nodes@[k].rights == s1[s].rights
                    &&& nodes@[k].owner == s1[s].pid
                } by {
                    if s >= s0.len() {
                        let k = s - s0.len();
                        assert(s1[s0.len() + k].cap == 0);
                        assert(s1[s].cap == 0);
                    }
                    assert(s < s0.len());
                    assert(s1[s] == s0[s]);
                }
                assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
                    !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
                    if b < s0.len() {
                        assert(s1[a] == s0[a] && s1[b] == s0[b]);
                    } else if a < s0.len() {
                        assert(s1[a] == s0[a]);
                        assert(s1[a].pid == parent_pid);
                        let ib = b - s0.len();
                        assert(0 <= ib < s0.len());
                        assert(s1[s0.len() + ib].pid == child_pid);
                        assert(s1[b].pid == child_pid);
                        assert(parent_pid != child_pid);
                    } else {
                        let ia = a - s0.len();
                        let ib = b - s0.len();
                        assert(0 <= ia < s0.len() && 0 <= ib < s0.len());
                        assert(s1[s0.len() + ia].handle == s0[ia].handle);
                        assert(s1[s0.len() + ib].handle == s0[ib].handle);
                        assert(s0[ia].pid == parent_pid && s0[ib].pid == parent_pid);
                        assert(s0[ia].handle != s0[ib].handle);
                    }
                }
            }
        }
    }
    ok
}

fn verified_cap_model_fork_global(
    nodes: &Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: u32,
    parent_pid: u32,
    child_pid: u32,
) -> (ok: bool)
    requires
        cm_inv(nodes@, old(slots)@, free_head),
        nodes@.len() <= 0xFFFF_FFFEint,
    ensures
        !ok ==> slots@ == old(slots)@,
        ok ==> cm_inv(nodes@, slots@, free_head),
        ok ==> forall|t: int| 0 <= t < old(slots)@.len() ==> (#[trigger] slots@[t]) == old(slots)@[t],
{
    let ghost s0 = slots@;
    let ghost mut src: Seq<int> = Seq::empty();
    let ghost mut kids: Seq<CapShadowSlot> = Seq::empty();
    let ok = smros_cap_model_fork_body!(
        verus_exec_expr, slots, parent_pid, child_pid, i, [
            invariant
                i <= slots.len(),
                slots@ == s0,
                need <= i,
                need as int == cm_parent_prefix(s0, parent_pid, i as int),
                !child_seen ==> forall|t: int| 0 <= t < i as int ==> (#[trigger] s0[t]).pid != child_pid,
            decreases slots.len() - i,
        ], [
            let ghost i0: int = i as int;
            let ghost need0: int = need as int;
            let ghost seen0: bool = child_seen;
            proof {
                assert(i < slots.len());
                assert(need <= i);
                assert(need < usize::MAX);
                assert(slots@[i0] == s0[i0]);
                assert(need0 == cm_parent_prefix(s0, parent_pid, i0));
            }
        ], [
            proof {
                assert(i as int == i0 + 1);
                lemma_fork_parent_prefix_step(s0, parent_pid, i as int);
                assert(child_seen == (seen0 || s0[i0].pid == child_pid));
                if s0[i0].pid == parent_pid {
                    assert(need as int == need0 + 1);
                } else {
                    assert(need as int == need0);
                }
                assert(need as int == cm_parent_prefix(s0, parent_pid, i as int));
                assert(need as int <= i as int);
                if !child_seen {
                    assert(!seen0);
                    assert(s0[i0].pid != child_pid);
                    assert forall|t: int| 0 <= t < i as int implies (#[trigger] s0[t]).pid != child_pid by {
                        if t < i0 {
                            assert(s0[t].pid != child_pid);
                        } else {
                            assert(t == i0);
                        }
                    };
                }
            }
        ], j, [
            invariant
                j <= count,
                count as int == s0.len(),
                slots@ == s0 + kids,
                kids.len() == src.len(),
                cm_strictly_increasing(src),
                forall|k: int|
                    #![trigger src[k]]
                    #![trigger kids[k]]
                    0 <= k < src.len() ==> 0 <= src[k] < j as int && s0[src[k]].pid == parent_pid
                        && kids[k] == cm_child_of(s0[src[k]], child_pid),
                forall|t: int| 0 <= t < s0.len() ==> (#[trigger] s0[t]).pid != child_pid,
                slots@.len() == s0.len() + kids.len(),
                count <= slots.len(),
                !child_seen,
            decreases count - j,
        ], [
            let ghost slots_before = slots@;
            let ghost kids_before = kids;
            let ghost src_before = src;
            let ghost j_before: int = j as int;
            proof {
                assert(j < count);
                assert(count <= slots.len());
                assert(j < slots.len());
                assert(slots_before == s0 + kids_before);
                assert(j_before < s0.len());
                assert(slots_before[j_before] == s0[j_before]);
                assert(src == src_before);
                assert(kids == kids_before);
                assert(j as int == j_before);
                assert(cm_strictly_increasing(src_before));
                assert forall|k: int| 0 <= k < src_before.len() implies
                    0 <= #[trigger] src_before[k] < j_before
                    && s0[src_before[k]].pid == parent_pid
                    && kids_before[k] == cm_child_of(s0[src_before[k]], child_pid) by {
                    assert(src[k] == src_before[k]);
                    assert(kids[k] == kids_before[k]);
                    assert(0 <= src[k] < j as int);
                    assert(kids[k] == cm_child_of(s0[src[k]], child_pid));
                };
            }
        ], s, [
            proof {
                assert(s == slots_before[j_before]);
                assert(s == s0[j_before]);
            }
        ], count, need, child_seen, [
            proof {
                assert(!child_seen);
                assert(i == slots.len());
                assert(slots@ == s0);
                assert(count as int == s0.len());
                assert forall|t: int| 0 <= t < s0.len() implies (#[trigger] s0[t]).pid != child_pid by {};
                assert(src == Seq::<int>::empty());
                assert(kids == Seq::<CapShadowSlot>::empty());
                assert(s0 + kids == s0);
                assert(cm_strictly_increasing(src)) by {
                    assert forall|a: int, b: int| 0 <= a < b < src.len() implies #[trigger] src[a] < #[trigger] src[b] by {};
                };
            }
        ], [
            proof {
                assert(j as int == j_before + 1);
                if s.pid == parent_pid {
                    assert(s0[j_before].pid == parent_pid);
                    assert(cm_child_of(s0[j_before], child_pid) == CapShadowSlot {
                        pid: child_pid,
                        handle: s.handle,
                        cap: 0,
                        koid: s.koid,
                        object: s.object,
                        otype: s.otype,
                        rights: s.rights,
                    });
                    assert(slots@ == slots_before.push(cm_child_of(s0[j_before], child_pid)));
                    assert((s0 + kids_before).push(cm_child_of(s0[j_before], child_pid))
                        == s0 + kids_before.push(cm_child_of(s0[j_before], child_pid)));
                    src = src_before.push(j_before);
                    kids = kids_before.push(cm_child_of(s0[j_before], child_pid));
                    assert(slots@ == s0 + kids);
                    lemma_fork_src_push_increasing(src_before, j_before);
                    assert(cm_strictly_increasing(src));
                    assert forall|k: int| 0 <= k < src.len() implies
                        0 <= src[k] < j as int && s0[src[k]].pid == parent_pid
                        && #[trigger] kids[k] == cm_child_of(s0[src[k]], child_pid) by {
                        if k < src_before.len() {
                            assert(src[k] == src_before[k]);
                            assert(kids[k] == kids_before[k]);
                            assert(src_before[k] < j_before);
                            assert(kids_before[k] == cm_child_of(s0[src_before[k]], child_pid));
                            assert(j_before < j as int);
                        } else {
                            assert(k == src_before.len());
                            assert(src[k] == j_before);
                            assert(0 <= j_before < j as int);
                            assert(s0[j_before].pid == parent_pid);
                            assert(kids[k] == cm_child_of(s0[j_before], child_pid));
                        }
                    };
                    assert(kids.len() == src.len());
                    assert(slots@.len() == s0.len() + kids.len());
                } else {
                    assert(s0[j_before].pid != parent_pid);
                    assert(slots@ == slots_before);
                    assert(src == src_before);
                    assert(kids == kids_before);
                    assert(slots@ == s0 + kids);
                    assert forall|k: int| 0 <= k < src.len() implies
                        0 <= src[k] < j as int && s0[src[k]].pid == parent_pid
                        && #[trigger] kids[k] == cm_child_of(s0[src[k]], child_pid) by {
                        assert(src[k] == src_before[k]);
                        assert(kids[k] == kids_before[k]);
                        assert(src_before[k] < j_before);
                        assert(kids_before[k] == cm_child_of(s0[src_before[k]], child_pid));
                        assert(j_before < j as int);
                    };
                }
            }
        ], [
            proof {
                assert(j == count);
                assert(slots@ == s0 + kids);
                assert(kids.len() == src.len());
                assert(cm_strictly_increasing(src));
                assert forall|k: int| 0 <= k < src.len() implies
                    0 <= #[trigger] src[k] < s0.len() && s0[src[k]].pid == parent_pid
                    && kids[k] == cm_child_of(s0[src[k]], child_pid) by {
                    assert(src[k] < j as int);
                    assert(j == count);
                    assert(count as int == s0.len());
                    assert(kids[k] == cm_child_of(s0[src[k]], child_pid));
                };
                assert forall|k: int| 0 <= k < kids.len() implies (#[trigger] kids[k]).cap == 0 by {
                    assert(kids[k] == cm_child_of(s0[src[k]], child_pid));
                };
                assert forall|k: int| 0 <= k < kids.len() implies (#[trigger] kids[k]).pid == child_pid by {
                    assert(kids[k] == cm_child_of(s0[src[k]], child_pid));
                };
                assert forall|t: int| 0 <= t < s0.len() implies (#[trigger] s0[t]).pid != child_pid by {};
                lemma_fork_shadow_keys(nodes@, s0);
                lemma_fork_kids_unique(s0, src, kids, parent_pid, child_pid);
                lemma_fork_keys_unique_concat(s0, kids, child_pid);
                lemma_fork_keeps_i3(nodes@, s0, kids);
                lemma_fork_keeps_shadow(nodes@, s0, kids, child_pid);
                assert(cm_i1(nodes@));
                assert(cm_i2(nodes@));
                assert(cm_free_ok(nodes@, free_head));
                assert(cm_inv(nodes@, s0 + kids, free_head));
                assert(slots@ == s0 + kids);
                assert forall|t: int| 0 <= t < s0.len() implies slots@[t] == s0[t] by {
                    assert(slots@[t] == (s0 + kids)[t]);
                };
            }
        ]
    );
    ok
}

fn verified_cap_model_clear_freed(
    nodes: &mut Vec<CapModelNode>,
    index: usize,
    free_head: &mut u32,
) -> (pushed: bool)
    requires
        index < old(nodes).len(),
    ensures
        nodes@.len() == old(nodes)@.len(),
        forall|j: int| 0 <= j < nodes@.len() && j != index as int ==> (#[trigger] nodes@[j]) == old(nodes)@[j],
        !nodes@[index as int].present,
        nodes@[index as int].state == 0u8,
        nodes@[index as int].slot_refs == 0,
        nodes@[index as int].children == 0,
        nodes@[index as int].parent == 0xFFFF_FFFFu32,
        old(nodes)@[index as int].gen < 0xFFFF_FFFEu32 ==> {
            &&& pushed
            &&& *free_head == index as u32
            &&& nodes@[index as int].gen == old(nodes)@[index as int].gen + 1
            &&& !nodes@[index as int].retired
            &&& nodes@[index as int].next_free == *old(free_head)
        },
        old(nodes)@[index as int].gen >= 0xFFFF_FFFEu32 ==> {
            &&& !pushed
            &&& *free_head == *old(free_head)
            &&& nodes@[index as int].retired
            &&& nodes@[index as int].gen == old(nodes)@[index as int].gen
            &&& nodes@[index as int].next_free == 0xFFFF_FFFFu32
        },
{
    let pushed = smros_cap_model_clear_freed!(verus_exec_expr, nodes, index, free_head);
    let absent = smros_cap_model_absent!(1u32);
    let retired = smros_cap_model_retired!(absent);
    let live = smros_cap_model_live!(1u32, 0u64, 0u32, 0u8, 0u32, 0u32, 0xFFFF_FFFFu32, 0u16);
    let mut scratch_nodes: Vec<CapModelNode> = Vec::new();
    let mut scratch_slots: Vec<CapShadowSlot> = Vec::new();
    let mut scratch_head: u32 = 0xFFFF_FFFFu32;
    let mut out_index: u32 = 0;
    let mut out_gen: u32 = 0;
    let _allocated = smros_cap_model_alloc!(
        verus_exec_expr,
        scratch_nodes,
        scratch_slots,
        &mut scratch_head,
        4usize,
        &mut out_index,
        &mut out_gen
    );
    smros_cap_model_write!(verus_exec_expr, nodes, index, nodes[index]);
    let _ = (retired.retired, live.present, _allocated);
    pushed
}

// Close restores cm_inv. Each success arm of the shared macro calls the lemma
// that matches that arm. The cascade arm keeps one pending ancestor.

pub open spec fn swapped_out(old: Seq<CapShadowSlot>, new: Seq<CapShadowSlot>, si: int) -> bool {
    &&& 0 <= si < old.len()
    &&& new == old.update(si, old.last()).drop_last()
}

proof fn lemma_cm_refs_drop_last(slots: Seq<CapShadowSlot>, id: u64)
    requires
        slots.len() > 0,
    ensures
        cm_refs(slots.drop_last(), id, slots.drop_last().len() as int)
            == cm_refs(slots, id, slots.len() as int) - if slots.last().cap == id { 1int } else { 0int },
{
    let n = slots.len() as int;
    assert(cm_refs(slots, id, n) == cm_refs(slots, id, n - 1) + if slots[n - 1].cap == id { 1int } else { 0int });
    lemma_cm_refs_same(slots.drop_last(), slots, id, n - 1);
}

proof fn lemma_cm_refs_replace(old: Seq<CapShadowSlot>, idx: int, id: u64)
    requires
        0 <= idx < old.len(),
    ensures
        cm_refs(old.update(idx, old[idx]), id, old.len() as int) == cm_refs(old, id, old.len() as int),
{
    lemma_cm_refs_same(old.update(idx, old[idx]), old, id, old.len() as int);
}

proof fn lemma_cm_refs_swapped(old: Seq<CapShadowSlot>, si: int, id: u64)
    requires
        0 <= si < old.len(),
    ensures
        cm_refs(old.update(si, old.last()).drop_last(), id, (old.len() - 1) as int)
            == cm_refs(old, id, old.len() as int) - if old[si].cap == id { 1int } else { 0int },
    decreases old.len()
{
    let mid = old.update(si, old.last());
    let new = mid.drop_last();
    if si == old.len() as int - 1 {
        assert(mid == old) by {
            assert forall|j: int| 0 <= j < old.len() implies mid[j] == old[j] by {
                if j == si {
                    assert(mid[j] == old.last());
                    assert(old.last() == old[si]);
                }
            };
        }
        lemma_cm_refs_drop_last(old, id);
    } else {
        assert forall|j: int| 0 <= j < old.len() && j != si implies (#[trigger] old[j]).cap == mid[j].cap by {
            assert(mid[j] == old[j]);
        }
        lemma_delta_one(old, mid, id, si, old.len() as int);
        lemma_cm_refs_drop_last(mid, id);
        assert(mid[old.len() as int - 1] == old[old.len() as int - 1]);
        assert(mid.last().cap == old.last().cap);
        assert(mid[si].cap == old.last().cap);
        let old_refs = cm_refs(old, id, old.len() as int);
        let mid_refs = cm_refs(mid, id, mid.len() as int);
        let new_refs = cm_refs(new, id, new.len() as int);
        assert(mid_refs == old_refs + (if old.last().cap == id { 1int } else { 0int }) - (if old[si].cap == id { 1int } else { 0int }));
        assert(new_refs == mid_refs - if old.last().cap == id { 1int } else { 0int });
        assert(new_refs == old_refs - if old[si].cap == id { 1int } else { 0int });
    }
}

proof fn lemma_delta_one(
    a: Seq<CapShadowSlot>,
    b: Seq<CapShadowSlot>,
    id: u64,
    idx: int,
    hi: int,
)
    requires
        0 <= hi <= a.len(),
        hi <= b.len(),
        0 <= idx < a.len(),
        idx < b.len(),
        forall|j: int| 0 <= j < hi && j != idx ==> (#[trigger] a[j]).cap == b[j].cap,
    ensures
        cm_refs(b, id, hi) == cm_refs(a, id, hi)
            + (if idx < hi && b[idx].cap == id { 1int } else { 0int })
            - (if idx < hi && a[idx].cap == id { 1int } else { 0int }),
    decreases hi,
{
    if hi > 0 {
        lemma_delta_one(a, b, id, idx, hi - 1);
    }
}

proof fn lemma_close_none(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
)
    requires
        cm_inv(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        nodes == n0,
        head == head0,
        swapped_out(s0, slots, si),
        s0[si].cap == 0,
    ensures
        cm_inv(nodes, slots, head),
{
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_free_ok(nodes, head));
    assert forall|i: int| 0 <= i < nodes.len() implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let id = cm_id(i, nodes[i].gen);
        lemma_cm_refs_swapped(s0, si, id);
        assert(s0[si].cap == 0);
        assert(id != 0) by {
            assert(0 <= i < nodes.len());
            assert(nodes.len() <= 0xFFFF_FFFEint);
            assert((i + 1) * 0x1_0000_0000int + nodes[i].gen as int >= 0x1_0000_0000int) by (nonlinear_arith)
                requires
                    i >= 0,
                    i < 0xFFFF_FFFEint,
            ;
            assert(cm_id(i, nodes[i].gen) >= 0x1_0000_0000u64);
        }
    }
    assert(cm_i3(nodes, slots));
    assert(cm_shadow(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < nodes.len()
            &&& cm_live(nodes[k])
            &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[k].koid == slots[s].koid
            &&& nodes[k].object == slots[s].object
            &&& nodes[k].otype == slots[s].otype
            &&& nodes[k].rights == slots[s].rights
            &&& nodes[k].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(s0[src].cap != 0);
        }
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa]);
            assert(slots[b] == s0[sb]);
            assert(sa != sb);
        }
    }
}

proof fn lemma_close_none_revoked(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
)
    requires
        cm_inv_revoked(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        nodes == n0,
        head == head0,
        swapped_out(s0, slots, si),
        s0[si].cap == 0,
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_free_ok(nodes, head));
    assert forall|i: int| 0 <= i < nodes.len() implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let id = cm_id(i, nodes[i].gen);
        lemma_cm_refs_swapped(s0, si, id);
        assert(s0[si].cap == 0);
        assert(id != 0) by {
            assert(0 <= i < nodes.len());
            assert(nodes.len() <= 0xFFFF_FFFEint);
            assert((i + 1) * 0x1_0000_0000int + nodes[i].gen as int >= 0x1_0000_0000int) by (nonlinear_arith)
                requires
                    i >= 0,
                    i < 0xFFFF_FFFEint,
            ;
            assert(cm_id(i, nodes[i].gen) >= 0x1_0000_0000u64);
        }
    }
    assert(cm_i3(nodes, slots));
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < nodes.len()
            &&& cm_held(nodes[k])
            &&& nodes[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[k].koid == slots[s].koid
            &&& nodes[k].object == slots[s].object
            &&& nodes[k].otype == slots[s].otype
            &&& nodes[k].rights == slots[s].rights
            &&& nodes[k].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(s0[src].cap != 0);
            assert(cm_held(n0[(s0[src].cap / 0x1_0000_0000u64) - 1]));
        }
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa]);
            assert(slots[b] == s0[sb]);
            assert(sa != sb);
        }
    }
}

// Close / release invariant proofs. The harness splices these into the shared
// macros; the kernel passes empty splices.

pub open spec fn cm_cleared_node(gen: u32, retired: bool, next_free: u32) -> CapModelNode {
    CapModelNode {
        present: false,
        gen: gen,
        retired: retired,
        state: 0u8,
        koid: 0u64,
        object: 0u32,
        otype: 0u8,
        rights: 0u32,
        owner: 0u32,
        parent: 0xFFFF_FFFFu32,
        first_child: 0xFFFF_FFFFu32,
        next_sibling: 0xFFFF_FFFFu32,
        prev_sibling: 0xFFFF_FFFFu32,
        children: 0u32,
        slot_refs: 0u32,
        depth: 0u16,
        next_free: next_free,
    }
}

pub open spec fn cm_state_ok_node(n: CapModelNode) -> bool {
    &&& (n.state == 1u8 || n.state == 2u8 || n.state == 3u8)
    &&& (n.state == 1u8 ==> n.slot_refs > 0)
    &&& (n.state == 3u8 ==> (n.slot_refs == 0 && n.children > 0))
    &&& (n.state == 2u8 ==> (n.slot_refs > 0 || n.children > 0))
}

pub open spec fn cm_counts_ok(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>) -> bool {
    &&& forall|p: int| 0 <= p < nodes.len() && (#[trigger] nodes[p]).present ==>
        nodes[p].children as int == cm_child_count(nodes, p, nodes.len() as int)
    &&& forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==>
        nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
    &&& forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present ==>
        nodes.len() <= 0xFFFF_FFFEusize
        && cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
        && cm_child_count(nodes, i, nodes.len() as int) == 0
    &&& forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 ==>
        slots[s].cap / 0x1_0000_0000u64 >= 1
        && slots[s].cap / 0x1_0000_0000u64 <= nodes.len()
}

pub open spec fn cm_states_except(nodes: Seq<CapModelNode>, skip: int) -> bool {
    forall|i: int|
        0 <= i < nodes.len() && i != skip && (#[trigger] nodes[i]).present ==> cm_state_ok_node(nodes[i])
}

pub open spec fn cm_pending_empty(nodes: Seq<CapModelNode>, up: int) -> bool {
    &&& 0 <= up < nodes.len()
    &&& nodes[up].present
    &&& (nodes[up].state == 2u8 || nodes[up].state == 3u8)
    &&& nodes[up].slot_refs == 0
    &&& nodes[up].children == 0
}

pub open spec fn cm_base_inv(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, head: u32) -> bool {
    &&& cm_i1(nodes)
    &&& cm_i2(nodes)
    &&& cm_shadow(nodes, slots)
    &&& cm_free_ok(nodes, head)
    &&& cm_counts_ok(nodes, slots)
}

pub open spec fn cm_close_ok(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
) -> bool {
    &&& cm_base_inv(nodes, slots, head)
    &&& cm_states_except(nodes, up)
    &&& (cm_pending_empty(nodes, up) || (
        forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> cm_state_ok_node(nodes[i])
    ))
}

/// Close/cascade shape. `held` selects slots that may still name a revoked node.
/// Closed so the body is not unfolded into every other query.
pub closed spec fn cm_close_ok_revoked(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
) -> bool {
    &&& cm_i1(nodes)
    &&& cm_i2(nodes)
    &&& cm_shadow_revoked(nodes, slots)
    &&& cm_free_ok(nodes, head)
    &&& cm_counts_ok(nodes, slots)
    &&& cm_states_except(nodes, up)
    &&& (cm_pending_empty(nodes, up) || (
        forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> cm_state_ok_node(nodes[i])
    ))
}

pub open spec fn cm_cascade_fuel(nodes: Seq<CapModelNode>, up: int, ci: int) -> bool {
    &&& 0 <= ci <= nodes.len()
    &&& (up != 0xFFFF_FFFFu32 as int ==> {
        &&& 0 <= up < nodes.len()
        &&& nodes[up].present
        &&& ci + nodes[up].depth as int + 1 <= nodes.len()
    })
}

pub open spec fn cm_same_owner_fields(a: CapModelNode, b: CapModelNode) -> bool {
    &&& a.present == b.present
    &&& a.gen == b.gen
    &&& a.retired == b.retired
    &&& a.state == b.state
    &&& a.koid == b.koid
    &&& a.object == b.object
    &&& a.otype == b.otype
    &&& a.rights == b.rights
    &&& a.owner == b.owner
    &&& a.parent == b.parent
    &&& a.children == b.children
    &&& a.slot_refs == b.slot_refs
    &&& a.depth == b.depth
    &&& a.next_free == b.next_free
}

proof fn lemma_below_len(s: Set<int>, n: int)
    requires
        s.finite(),
        n >= 0,
        forall|i: int| #[trigger] s.contains(i) ==> 0 <= i < n,
    ensures
        s.len() as int <= n,
    decreases n,
{
    broadcast use vstd::set::group_set_axioms;
    if n == 0 {
        assert(s =~= Set::<int>::empty());
        assert(Set::<int>::empty().len() == 0);
    } else {
        let rest = s.remove(n - 1);
        assert(rest.finite());
        assert forall|i: int| #[trigger] rest.contains(i) implies 0 <= i < n - 1 by {
            assert(s.contains(i));
        };
        lemma_below_len(rest, n - 1);
        assert(s.len() == rest.len() + if s.contains(n - 1) { 1int } else { 0int });
    }
}

proof fn lemma_child_nonneg(nodes: Seq<CapModelNode>, p: int, hi: int)
    requires
        0 <= hi <= nodes.len(),
    ensures
        cm_child_count(nodes, p, hi) >= 0,
    decreases hi,
{
    if hi > 0 {
        lemma_child_nonneg(nodes, p, hi - 1);
    }
}

proof fn lemma_child_count_hits(nodes: Seq<CapModelNode>, p: int, i: int, hi: int)
    requires
        0 <= i < hi <= nodes.len(),
        nodes[i].present,
        nodes[i].parent as int == p,
    ensures
        cm_child_count(nodes, p, hi) >= 1,
    decreases hi - i,
{
    if hi - 1 > i {
        lemma_child_count_hits(nodes, p, i, hi - 1);
    } else {
        lemma_child_nonneg(nodes, p, i);
        assert(cm_child_count(nodes, p, i + 1) == cm_child_count(nodes, p, i) + 1);
    }
}

proof fn lemma_present_not_on_free(
    nodes: Seq<CapModelNode>,
    head: u32,
    idx: int,
    fuel: int,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, Set::<int>::empty()),
        0 <= idx < nodes.len(),
        nodes[idx].present,
    ensures
        !cm_free_has(nodes, head, idx, fuel),
    decreases fuel,
{
    if fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < nodes.len() {
        assert(!nodes[head as int].present);
        assert(head as int != idx);
        let next = nodes[head as int].next_free;
        assert(cm_free_chain_ok(nodes, next, fuel - 1, Set::<int>::empty().insert(head as int)));
        lemma_cm_free_chain_unsee(nodes, next, fuel - 1, Set::<int>::empty(), head as int);
        lemma_present_not_on_free(nodes, next, idx, fuel - 1);
        lemma_cm_free_has_tail(nodes, head, idx, fuel);
    }
}

proof fn lemma_chain_budget(
    nodes: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    seen: Set<int>,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, seen),
        seen.finite(),
        forall|i: int| #[trigger] seen.contains(i) ==> 0 <= i < nodes.len(),
        (seen.len() as int) + fuel >= (nodes.len() as int) + 1,
    ensures
        cm_free_chain_ok(nodes, head, (nodes.len() as int) - (seen.len() as int), seen),
    decreases fuel,
{
    broadcast use vstd::set::group_set_axioms;
    if head != 0xFFFF_FFFFu32 {
        let n = nodes.len() as int;
        lemma_below_len(seen, n);
        let seen2 = seen.insert(head as int);
        assert(seen2.finite());
        assert(seen2.len() == seen.len() + 1);
        if (seen.len() as int) == n {
            lemma_below_len(seen2, n);
            assert(false);
        }
        let next = nodes[head as int].next_free;
        assert(cm_free_chain_ok(nodes, next, fuel - 1, seen2));
        assert forall|i: int| #[trigger] seen2.contains(i) implies 0 <= i < n by {
            if i != head as int {
                assert(seen.contains(i));
            }
        };
        lemma_chain_budget(nodes, next, fuel - 1, seen2);
        let budget = n - (seen.len() as int);
        assert(cm_free_chain_ok(nodes, next, budget - 1, seen2));
        assert(!nodes[head as int].present && !nodes[head as int].retired && nodes[head as int].state == 0u8);
        assert(cm_free_chain_ok(nodes, head, budget, seen));
    }
}

proof fn lemma_chain_add_seen(
    nodes: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    seen: Set<int>,
    extra: int,
)
    requires
        cm_free_chain_ok(nodes, head, fuel, seen),
        !cm_free_has(nodes, head, extra, fuel),
    ensures
        cm_free_chain_ok(nodes, head, fuel, seen.insert(extra)),
    decreases fuel,
{
    if head == 0xFFFF_FFFFu32 {
    } else {
        assert(fuel > 0);
        assert((head as int) < nodes.len());
        assert(!seen.contains(head as int));
        assert(head as int != extra);
        let next = nodes[head as int].next_free;
        assert(!nodes[head as int].present && !nodes[head as int].retired && nodes[head as int].state == 0u8);
        lemma_cm_free_has_tail(nodes, head, extra, fuel);
        lemma_chain_add_seen(nodes, next, fuel - 1, seen.insert(head as int), extra);
        assert(seen.insert(head as int).insert(extra) =~= seen.insert(extra).insert(head as int));
        assert(cm_free_chain_ok(nodes, head, fuel, seen.insert(extra)));
    }
}

proof fn lemma_has_budget(
    nodes: Seq<CapModelNode>,
    head: u32,
    target: int,
    fuel: int,
    seen: Set<int>,
)
    requires
        cm_free_has(nodes, head, target, fuel),
        cm_free_chain_ok(nodes, head, fuel, seen),
        seen.finite(),
        forall|i: int| #[trigger] seen.contains(i) ==> 0 <= i < nodes.len(),
        (seen.len() as int) + fuel >= (nodes.len() as int) + 1,
        0 <= target < nodes.len(),
    ensures
        cm_free_has(nodes, head, target, (nodes.len() as int) - (seen.len() as int)),
    decreases fuel,
{
    broadcast use vstd::set::group_set_axioms;
    let n = nodes.len() as int;
    let budget = n - (seen.len() as int);
    lemma_below_len(seen, n);
    if head as int == target {
        if (seen.len() as int) == n {
            let seen2 = seen.insert(head as int);
            assert(seen2.len() == seen.len() + 1);
            lemma_below_len(seen2, n);
            assert(false);
        }
        assert(budget >= 1);
        assert(cm_free_has(nodes, head, target, 1));
        lemma_cm_free_has_longer(nodes, head, target, 1, budget);
    } else {
        let seen2 = seen.insert(head as int);
        assert(seen2.finite());
        assert(seen2.len() == seen.len() + 1);
        let next = nodes[head as int].next_free;
        lemma_cm_free_has_tail(nodes, head, target, fuel);
        assert(cm_free_has(nodes, next, target, fuel - 1));
        assert(cm_free_chain_ok(nodes, next, fuel - 1, seen2));
        assert forall|i: int| #[trigger] seen2.contains(i) implies 0 <= i < n by {
            if i != head as int {
                assert(seen.contains(i));
            }
        };
        lemma_has_budget(nodes, next, target, fuel - 1, seen2);
        assert(cm_free_has(nodes, next, target, budget - 1));
        lemma_cm_free_has_tail(nodes, head, target, budget);
    }
}

proof fn lemma_depth_bounded(nodes: Seq<CapModelNode>, i: int, banned: Set<int>)
    requires
        cm_i2(nodes),
        0 <= i < nodes.len(),
        nodes[i].present,
        banned.finite(),
        forall|b: int| #[trigger] banned.contains(b) ==> 0 <= b < nodes.len() && b != i
            && nodes[b].present && nodes[b].depth > nodes[i].depth,
    ensures
        (nodes[i].depth as int) < ((nodes.len() as int) - (banned.len() as int)),
    decreases nodes[i].depth,
{
    broadcast use vstd::set::group_set_axioms;
    let n = nodes.len() as int;
    lemma_below_len(banned, n);
    if (banned.len() as int) == n {
        let extra = banned.insert(i);
        assert(extra.finite());
        assert(extra.len() == banned.len() + 1);
        assert forall|b: int| #[trigger] extra.contains(b) implies 0 <= b < n by {
            if b != i {
                assert(banned.contains(b));
            }
        };
        lemma_below_len(extra, n);
        assert(false);
    }
    if nodes[i].parent == 0xFFFF_FFFFu32 {
        assert(nodes[i].depth == 0);
        assert((n - (banned.len() as int)) >= 1);
    } else {
        let p = nodes[i].parent as int;
        assert(0 <= p < n);
        assert(nodes[p].present);
        assert(nodes[i].depth as int == nodes[p].depth as int + 1);
        assert(p != i);
        let banned2 = banned.insert(i);
        assert(banned2.finite());
        assert(banned2.len() == banned.len() + 1);
        assert forall|b: int| #[trigger] banned2.contains(b) implies 0 <= b < n && b != p
            && nodes[b].present && nodes[b].depth > nodes[p].depth by {
            if b == i {
                assert(nodes[i].depth > nodes[p].depth);
            } else {
                assert(banned.contains(b));
                assert(nodes[b].depth > nodes[i].depth);
            }
        };
        lemma_depth_bounded(nodes, p, banned2);
        assert((banned2.len() as int) == (banned.len() as int) + 1);
    }
}

proof fn lemma_prefix_nonneg(slots: Seq<CapShadowSlot>, pid: u32, hi: int)
    requires
        0 <= hi <= slots.len(),
    ensures
        cm_parent_prefix(slots, pid, hi) >= 0,
    decreases hi,
{
    if hi > 0 {
        lemma_prefix_nonneg(slots, pid, hi - 1);
    }
}

proof fn lemma_prefix_zero(slots: Seq<CapShadowSlot>, pid: u32, hi: int)
    requires
        0 <= hi <= slots.len(),
        forall|t: int| 0 <= t < hi ==> (#[trigger] slots[t]).pid != pid,
    ensures
        cm_parent_prefix(slots, pid, hi) == 0,
    decreases hi,
{
    if hi > 0 {
        lemma_prefix_zero(slots, pid, hi - 1);
    }
}

proof fn lemma_prefix_at_most(slots: Seq<CapShadowSlot>, pid: u32, hi: int)
    requires
        0 <= hi <= slots.len(),
    ensures
        cm_parent_prefix(slots, pid, hi) <= hi,
    decreases hi,
{
    if hi > 0 {
        lemma_prefix_at_most(slots, pid, hi - 1);
    }
}

proof fn lemma_prefix_zero_means_none(slots: Seq<CapShadowSlot>, pid: u32, hi: int)
    requires
        0 <= hi <= slots.len(),
        cm_parent_prefix(slots, pid, hi) == 0,
    ensures
        forall|t: int| 0 <= t < hi ==> (#[trigger] slots[t]).pid != pid,
    decreases hi,
{
    if hi > 0 {
        lemma_prefix_nonneg(slots, pid, hi - 1);
        lemma_prefix_zero_means_none(slots, pid, hi - 1);
    }
}

proof fn lemma_close_slot_wellformed(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
)
    requires
        cm_inv(nodes, slots, head),
        nodes.len() <= 0xFFFF_FFFEint,
        0 <= si < slots.len(),
        slots[si].cap != 0,
    ensures
        ({
            let cap = slots[si].cap;
            let tag = cap / 0x1_0000_0000u64;
            let gen = cap % 0x1_0000_0000u64;
            let k = (tag as int) - 1;
            &&& tag >= 1
            &&& k >= 0
            &&& k < nodes.len()
            &&& (tag as int) <= nodes.len()
            &&& nodes[k].present
            &&& nodes[k].state == 1u8
            &&& nodes[k].gen as u64 == gen
            &&& nodes[k].slot_refs > 0
            &&& cm_live(nodes[k])
        }),
{
    let cap = slots[si].cap;
    let tag = cap / 0x1_0000_0000u64;
    let gen = cap % 0x1_0000_0000u64;
    assert(cm_shadow(nodes, slots));
    let k_u = tag - 1;
    assert(tag >= 1);
    let k = k_u as int;
    assert(k < nodes.len());
    assert(cm_live(nodes[k]));
    assert(nodes[k].gen as u64 == gen);
    assert(cm_i3(nodes, slots));
    assert(nodes[k].state == 1u8);
    assert(nodes[k].slot_refs > 0);
    assert(tag as int == k + 1);
    assert((tag as int) <= nodes.len());
}

proof fn lemma_prefix_delta(
    a: Seq<CapShadowSlot>,
    b: Seq<CapShadowSlot>,
    pid: u32,
    idx: int,
    hi: int,
)
    requires
        0 <= hi <= a.len(),
        hi <= b.len(),
        0 <= idx < a.len(),
        idx < b.len(),
        forall|j: int| 0 <= j < hi && j != idx ==> (#[trigger] a[j]).pid == b[j].pid,
    ensures
        cm_parent_prefix(b, pid, hi) == cm_parent_prefix(a, pid, hi)
            + (if idx < hi && b[idx].pid == pid { 1int } else { 0int })
            - (if idx < hi && a[idx].pid == pid { 1int } else { 0int }),
    decreases hi,
{
    if hi > 0 {
        lemma_prefix_delta(a, b, pid, idx, hi - 1);
    }
}

proof fn lemma_prefix_swapped(old: Seq<CapShadowSlot>, si: int, pid: u32)
    requires
        0 <= si < old.len(),
    ensures
        cm_parent_prefix(old.update(si, old.last()).drop_last(), pid, (old.len() - 1) as int)
            == cm_parent_prefix(old, pid, old.len() as int)
                - if old[si].pid == pid { 1int } else { 0int },
    decreases old.len(),
{
    let mid = old.update(si, old.last());
    let new = mid.drop_last();
    if si == old.len() as int - 1 {
        assert(mid == old) by {
            assert forall|j: int| 0 <= j < old.len() implies mid[j] == old[j] by {
                if j == si {
                    assert(mid[j] == old.last());
                }
            };
        }
        assert(cm_parent_prefix(old, pid, old.len() as int)
            == cm_parent_prefix(old, pid, old.len() as int - 1)
                + if old[si].pid == pid { 1int } else { 0int });
        assert(new == old.drop_last());
        if new.len() == 0 {
            assert(cm_parent_prefix(new, pid, 0) == 0);
        } else {
            assert forall|j: int| 0 <= j < new.len() implies new[j].pid == old[j].pid by {};
            lemma_prefix_delta(old, new, pid, 0, new.len() as int);
        }
    } else {
        lemma_prefix_delta(old, mid, pid, si, old.len() as int);
        assert(mid[old.len() as int - 1].pid == old.last().pid);
        assert(cm_parent_prefix(mid, pid, mid.len() as int)
            == cm_parent_prefix(mid, pid, mid.len() as int - 1)
                + if mid.last().pid == pid { 1int } else { 0int });
        assert forall|j: int| 0 <= j < new.len() implies new[j].pid == mid[j].pid by {};
        if new.len() == 0 {
            assert(cm_parent_prefix(new, pid, 0) == 0);
        } else {
            lemma_prefix_delta(mid, new, pid, 0, new.len() as int);
        }
    }
}

proof fn lemma_close_ok_is_inv(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
)
    requires
        nodes.len() <= 0xFFFF_FFFEint,
        cm_close_ok(nodes, slots, head, 0xFFFF_FFFFu32 as int),
    ensures
        cm_inv(nodes, slots, head),
{
    assert(0xFFFF_FFFFu32 as int >= nodes.len());
    assert(!cm_pending_empty(nodes, 0xFFFF_FFFFu32 as int));
    assert(cm_i3(nodes, slots)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies {
            &&& nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8
            &&& nodes[i].state == 1u8 ==> nodes[i].slot_refs > 0
            &&& nodes[i].state == 3u8 ==> (nodes[i].slot_refs == 0 && nodes[i].children > 0)
            &&& nodes[i].state == 2u8 ==> (nodes[i].slot_refs > 0 || nodes[i].children > 0)
            &&& nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            &&& nodes[i].children as int == cm_child_count(nodes, i, nodes.len() as int)
        } by {
            assert(cm_state_ok_node(nodes[i]));
        };
    };
}

proof fn lemma_cascade_exit(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        nodes.len() <= 0xFFFF_FFFEint,
        cm_close_ok(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
        ci >= nodes.len() || up == 0xFFFF_FFFFu32 as int,
    ensures
        up == 0xFFFF_FFFFu32 as int,
        cm_inv(nodes, slots, head),
{
    if up != 0xFFFF_FFFFu32 as int {
        assert(ci >= nodes.len());
        assert(ci + nodes[up].depth as int + 1 <= nodes.len());
        assert(false);
    }
    lemma_close_ok_is_inv(nodes, slots, head);
}


proof fn lemma_close_decrement(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        head == head0,
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8,
        n0[k].slot_refs > 1,
        nodes.len() == n0.len(),
        forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j],
        nodes[k].slot_refs == (n0[k].slot_refs - 1) as u32,
        nodes[k].present == n0[k].present,
        nodes[k].gen == n0[k].gen,
        nodes[k].retired == n0[k].retired,
        nodes[k].state == n0[k].state,
        nodes[k].koid == n0[k].koid,
        nodes[k].object == n0[k].object,
        nodes[k].otype == n0[k].otype,
        nodes[k].rights == n0[k].rights,
        nodes[k].owner == n0[k].owner,
        nodes[k].parent == n0[k].parent,
        nodes[k].children == n0[k].children,
        nodes[k].depth == n0[k].depth,
        nodes[k].next_free == n0[k].next_free,
    ensures
        cm_inv(nodes, slots, head),
{
    let id = cm_id(k, n0[k].gen);
    lemma_cm_refs_swapped(s0, si, id);
    assert(n0[k].slot_refs as int == cm_refs(s0, id, s0.len() as int));
    assert(nodes[k].slot_refs as int == n0[k].slot_refs as int - 1);
    assert forall|i: int| 0 <= i < nodes.len() && i != k implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let oid = cm_id(i, n0[i].gen);
        lemma_cm_refs_swapped(s0, si, oid);
        if s0[si].cap == oid {
            lemma_cm_id_injective(k, n0[k].gen, i, n0[i].gen);
        }
    };
    assert forall|p: int| 0 <= p < nodes.len() implies
        cm_child_count(nodes, p, nodes.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
        lemma_cm_child_count_same(nodes, n0, p, n0.len() as int);
    };
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_i3(nodes, slots));
    assert(cm_shadow(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_live(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(src != si);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa]);
            assert(slots[b] == s0[sb]);
            assert(sa != sb);
        };
    };
    assert forall|j: int| 0 <= j < n0.len() implies
        nodes[j].next_free == n0[j].next_free && nodes[j].present == n0[j].present
        && nodes[j].retired == n0[j].retired && nodes[j].state == n0[j].state by {};
    lemma_cm_free_has_not_negative(n0, head0, (n0.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(n0, nodes, head0, -1, (n0.len() as int) + 1, Set::<int>::empty());
    assert(cm_free_ok(nodes, head)) by {
        assert forall|t: int|
            0 <= t < nodes.len() && !nodes[t].present && !nodes[t].retired && nodes[t].state == 0u8 implies
            cm_free_has(nodes, head, t, (nodes.len() as int) + 1) by {
            assert(cm_free_has(n0, head0, t, (n0.len() as int) + 1));
            lemma_cm_free_has_transfer(n0, nodes, head0, t, -1, (n0.len() as int) + 1);
        };
    };
}

proof fn lemma_close_decrement_revoked(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv_revoked(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        head == head0,
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8 || n0[k].state == 2u8,
        n0[k].slot_refs > 1,
        nodes.len() == n0.len(),
        forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j],
        nodes[k].slot_refs == (n0[k].slot_refs - 1) as u32,
        nodes[k].present == n0[k].present,
        nodes[k].gen == n0[k].gen,
        nodes[k].retired == n0[k].retired,
        nodes[k].state == n0[k].state,
        nodes[k].koid == n0[k].koid,
        nodes[k].object == n0[k].object,
        nodes[k].otype == n0[k].otype,
        nodes[k].rights == n0[k].rights,
        nodes[k].owner == n0[k].owner,
        nodes[k].parent == n0[k].parent,
        nodes[k].children == n0[k].children,
        nodes[k].depth == n0[k].depth,
        nodes[k].next_free == n0[k].next_free,
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    let id = cm_id(k, n0[k].gen);
    lemma_cm_refs_swapped(s0, si, id);
    assert(n0[k].slot_refs as int == cm_refs(s0, id, s0.len() as int));
    assert(nodes[k].slot_refs as int == n0[k].slot_refs as int - 1);
    assert forall|i: int| 0 <= i < nodes.len() && i != k implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let oid = cm_id(i, n0[i].gen);
        lemma_cm_refs_swapped(s0, si, oid);
        if s0[si].cap == oid {
            lemma_cm_id_injective(k, n0[k].gen, i, n0[i].gen);
        }
    };
    assert forall|p: int| 0 <= p < nodes.len() implies
        cm_child_count(nodes, p, nodes.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
        lemma_cm_child_count_same(nodes, n0, p, n0.len() as int);
    };
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_i3(nodes, slots));
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(src != si);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa]);
            assert(slots[b] == s0[sb]);
            assert(sa != sb);
        };
    };
    assert forall|j: int| 0 <= j < n0.len() implies
        nodes[j].next_free == n0[j].next_free && nodes[j].present == n0[j].present
        && nodes[j].retired == n0[j].retired && nodes[j].state == n0[j].state by {};
    lemma_cm_free_has_not_negative(n0, head0, (n0.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(n0, nodes, head0, -1, (n0.len() as int) + 1, Set::<int>::empty());
    assert(cm_free_ok(nodes, head)) by {
        assert forall|t: int|
            0 <= t < nodes.len() && !nodes[t].present && !nodes[t].retired && nodes[t].state == 0u8 implies
            cm_free_has(nodes, head, t, (nodes.len() as int) + 1) by {
            assert(cm_free_has(n0, head0, t, (n0.len() as int) + 1));
            lemma_cm_free_has_transfer(n0, nodes, head0, t, -1, (n0.len() as int) + 1);
        };
    };
}

proof fn lemma_close_zombie(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        head == head0,
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8,
        n0[k].slot_refs == 1,
        n0[k].children > 0,
        nodes.len() == n0.len(),
        forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j],
        nodes[k].slot_refs == 0,
        nodes[k].state == 3u8,
        nodes[k].present == n0[k].present,
        nodes[k].gen == n0[k].gen,
        nodes[k].retired == n0[k].retired,
        nodes[k].koid == n0[k].koid,
        nodes[k].object == n0[k].object,
        nodes[k].otype == n0[k].otype,
        nodes[k].rights == n0[k].rights,
        nodes[k].owner == n0[k].owner,
        nodes[k].parent == n0[k].parent,
        nodes[k].children == n0[k].children,
        nodes[k].depth == n0[k].depth,
        nodes[k].next_free == n0[k].next_free,
    ensures
        cm_inv(nodes, slots, head),
{
    let id = cm_id(k, n0[k].gen);
    lemma_cm_unique_ref(s0, id, si);
    lemma_cm_refs_swapped(s0, si, id);
    assert(cm_refs(slots, id, slots.len() as int) == 0);
    assert forall|i: int| 0 <= i < nodes.len() && i != k implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let oid = cm_id(i, n0[i].gen);
        lemma_cm_refs_swapped(s0, si, oid);
        if s0[si].cap == oid {
            lemma_cm_id_injective(k, n0[k].gen, i, n0[i].gen);
        }
    };
    assert forall|p: int| 0 <= p < nodes.len() implies
        cm_child_count(nodes, p, nodes.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
        lemma_cm_child_count_same(nodes, n0, p, n0.len() as int);
    };
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_i3(nodes, slots)) by {
        assert(nodes[k].state == 3u8 && nodes[k].slot_refs == 0 && nodes[k].children > 0);
    };
    assert(cm_shadow(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_live(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(src != si);
            assert(s0[src].cap != id);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa] && slots[b] == s0[sb] && sa != sb);
        };
    };
    lemma_present_not_on_free(n0, head0, k, (n0.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(n0, nodes, head0, k, (n0.len() as int) + 1, Set::<int>::empty());
    assert(cm_free_ok(nodes, head)) by {
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).present implies
            nodes[t].next_free == 0xFFFF_FFFFu32 && !nodes[t].retired by {
            if t != k {
                assert(nodes[t] == n0[t]);
            }
        };
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).retired implies
            !nodes[t].present && nodes[t].state == 0u8 && nodes[t].next_free == 0xFFFF_FFFFu32 by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
        };
        assert forall|t: int|
            0 <= t < nodes.len() && !nodes[t].present && !nodes[t].retired && nodes[t].state == 0u8 implies
            cm_free_has(nodes, head, t, (nodes.len() as int) + 1) by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
            lemma_cm_free_has_transfer(n0, nodes, head, t, k, (n0.len() as int) + 1);
        };
    };
}

proof fn lemma_close_hold_revoked(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv_revoked(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        head == head0,
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 2u8,
        n0[k].slot_refs == 1,
        n0[k].children > 0,
        nodes.len() == n0.len(),
        forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j],
        nodes[k].slot_refs == 0,
        nodes[k].state == 2u8,
        nodes[k].present == n0[k].present,
        nodes[k].gen == n0[k].gen,
        nodes[k].retired == n0[k].retired,
        nodes[k].koid == n0[k].koid,
        nodes[k].object == n0[k].object,
        nodes[k].otype == n0[k].otype,
        nodes[k].rights == n0[k].rights,
        nodes[k].owner == n0[k].owner,
        nodes[k].parent == n0[k].parent,
        nodes[k].children == n0[k].children,
        nodes[k].depth == n0[k].depth,
        nodes[k].next_free == n0[k].next_free,
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    let id = cm_id(k, n0[k].gen);
    lemma_cm_unique_ref(s0, id, si);
    lemma_cm_refs_swapped(s0, si, id);
    assert(cm_refs(slots, id, slots.len() as int) == 0);
    assert forall|i: int| 0 <= i < nodes.len() && i != k implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let oid = cm_id(i, n0[i].gen);
        lemma_cm_refs_swapped(s0, si, oid);
        if s0[si].cap == oid {
            lemma_cm_id_injective(k, n0[k].gen, i, n0[i].gen);
        }
    };
    assert forall|p: int| 0 <= p < nodes.len() implies
        cm_child_count(nodes, p, nodes.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
        lemma_cm_child_count_same(nodes, n0, p, n0.len() as int);
    };
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_i3(nodes, slots)) by {
        assert(nodes[k].state == 2u8 && nodes[k].slot_refs == 0 && nodes[k].children > 0);
    };
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(src != si);
            assert(s0[src].cap != id);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa] && slots[b] == s0[sb] && sa != sb);
        };
    };
    lemma_present_not_on_free(n0, head0, k, (n0.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(n0, nodes, head0, k, (n0.len() as int) + 1, Set::<int>::empty());
    assert(cm_free_ok(nodes, head)) by {
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).present implies
            nodes[t].next_free == 0xFFFF_FFFFu32 && !nodes[t].retired by {
            if t != k {
                assert(nodes[t] == n0[t]);
            }
        };
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).retired implies
            !nodes[t].present && nodes[t].state == 0u8 && nodes[t].next_free == 0xFFFF_FFFFu32 by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
        };
        assert forall|t: int|
            0 <= t < nodes.len() && !nodes[t].present && !nodes[t].retired && nodes[t].state == 0u8 implies
            cm_free_has(nodes, head, t, (nodes.len() as int) + 1) by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
            lemma_cm_free_has_transfer(n0, nodes, head, t, k, (n0.len() as int) + 1);
        };
    };
}

proof fn lemma_close_free_leaf(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8,
        n0[k].slot_refs == 1,
        n0[k].children == 0,
        nodes.len() == n0.len(),
        !nodes[k].present,
        nodes[k].state == 0,
        nodes[k].slot_refs == 0,
        nodes[k].children == 0,
        nodes[k].parent == 0xFFFF_FFFFu32,
        n0[k].parent as int != k,
        n0[k].gen < 0xFFFF_FFFEu32 ==> !nodes[k].retired && nodes[k].gen == (n0[k].gen + 1) as u32 && nodes[k].next_free == head0 && head == k as u32,
        n0[k].gen >= 0xFFFF_FFFEu32 ==> nodes[k].retired && nodes[k].gen == n0[k].gen && nodes[k].next_free == 0xFFFF_FFFFu32 && head == head0,
        ({
            let p = n0[k].parent as int;
            &&& (n0[k].parent == 0xFFFF_FFFFu32 ==> forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j])
            &&& (n0[k].parent != 0xFFFF_FFFFu32 ==> {
                &&& 0 <= p < n0.len()
                &&& n0[p].children > 0
                &&& nodes[p].children == (n0[p].children - 1) as u32
                &&& nodes[p].present == n0[p].present
                &&& nodes[p].state == n0[p].state
                &&& nodes[p].slot_refs == n0[p].slot_refs
                &&& nodes[p].next_free == n0[p].next_free
                &&& nodes[p].retired == n0[p].retired
                &&& nodes[p].parent == n0[p].parent
                &&& nodes[p].depth == n0[p].depth
                &&& nodes[p].rights == n0[p].rights
                &&& nodes[p].gen == n0[p].gen
                &&& nodes[p].koid == n0[p].koid
                &&& nodes[p].object == n0[p].object
                &&& nodes[p].otype == n0[p].otype
                &&& nodes[p].owner == n0[p].owner
                &&& forall|j: int| 0 <= j < n0.len() && j != k && j != p ==> nodes[j] == n0[j]
            })
        }),
    ensures
        cm_close_ok(nodes, slots, head, n0[k].parent as int),
        cm_cascade_fuel(nodes, n0[k].parent as int, 0),
{
    let p = n0[k].parent as int;
    let id = cm_id(k, n0[k].gen);
    lemma_cm_unique_ref(s0, id, si);
    lemma_cm_refs_swapped(s0, si, id);
    assert(cm_refs(slots, id, slots.len() as int) == 0);
    assert forall|j: int| 0 <= j < n0.len() && j != k implies
        n0[j].next_free == nodes[j].next_free && n0[j].present == nodes[j].present
        && n0[j].retired == nodes[j].retired && n0[j].state == nodes[j].state by {
        if p != 0xFFFF_FFFFu32 as int && j == p {
            assert(nodes[j].next_free == n0[j].next_free);
            assert(nodes[j].present == n0[j].present);
            assert(nodes[j].retired == n0[j].retired);
            assert(nodes[j].state == n0[j].state);
        }
    };
    if n0[k].gen >= 0xFFFF_FFFEu32 {
        lemma_free_ok_retire(n0, nodes, head, k);
    } else {
        lemma_free_ok_push(n0, nodes, head0, k);
    }
    assert(cm_free_ok(nodes, head));
    lemma_depth_bounded(n0, k, Set::<int>::empty());
    assert(cm_child_count(n0, k, n0.len() as int) == 0);
    assert(cm_i1(nodes)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32 implies
            nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
            && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0 by {
            assert(i != k);
            if nodes[i].parent as int == k {
                lemma_child_count_hits(n0, k, i, n0.len() as int);
                assert(false);
            }
        };
    };
    assert(cm_i2(nodes));
    assert(cm_shadow(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& j < nodes.len()
            &&& cm_live(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].owner == slots[s].pid
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(0 <= src < s0.len());
            assert(slots[s] == s0[src]);
            assert(src != si);
            assert(s0[src].cap != id);
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(j != k);
            assert(nodes[j].koid == n0[j].koid);
            assert(nodes[j].owner == n0[j].owner);
            assert(nodes[j].rights == n0[j].rights);
            assert(nodes[j].object == n0[j].object);
            assert(nodes[j].otype == n0[j].otype);
            assert(nodes[j].gen == n0[j].gen);
            assert(nodes[j].present == n0[j].present);
            assert(nodes[j].state == n0[j].state);
        };
    };
    assert(cm_counts_ok(nodes, slots)) by {
        assert forall|j: int| 0 <= j < n0.len() && j != k implies
            n0[j].present == nodes[j].present && n0[j].parent == nodes[j].parent by {
            if p != 0xFFFF_FFFFu32 as int && j == p {
                assert(nodes[j].present == n0[j].present);
                assert(nodes[j].parent == n0[j].parent);
            }
        };
        assert forall|q: int| 0 <= q < nodes.len() && (#[trigger] nodes[q]).present implies
            nodes[q].children as int == cm_child_count(nodes, q, nodes.len() as int) by {
            lemma_child_count_clear(n0, nodes, q, n0.len() as int, k, p);
            if q == p {
                assert(n0[q].children > 0);
                assert(nodes[q].children as int == n0[q].children as int - 1);
                assert(n0[q].children as int == cm_child_count(n0, q, n0.len() as int));
            } else {
                assert(nodes[q].children == n0[q].children);
                assert(n0[q].children as int == cm_child_count(n0, q, n0.len() as int));
            }
        };
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) by {
            let oid = cm_id(i, nodes[i].gen);
            lemma_cm_refs_swapped(s0, si, oid);
            assert(i != k);
            assert(nodes[i].gen == n0[i].gen);
            assert(nodes[i].slot_refs == n0[i].slot_refs);
            if s0[si].cap == oid {
                assert(0 <= i < 0xFFFF_FFFEint);
                assert(0 <= k < 0xFFFF_FFFEint);
                lemma_cm_id_injective(k, n0[k].gen, i, nodes[i].gen);
            }
            assert(s0[si].cap != oid);
            assert(n0[i].slot_refs as int == cm_refs(s0, oid, s0.len() as int));
        };
        assert(nodes.len() <= 0xFFFF_FFFEusize);
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            lemma_child_count_clear(n0, nodes, i, n0.len() as int, k, p);
            if i == k {
                assert(n0[i].children == 0);
                assert(cm_child_count(n0, i, n0.len() as int) == 0);
                if nodes[i].gen == n0[i].gen {
                    lemma_cm_refs_swapped(s0, si, cm_id(i, n0[i].gen));
                    assert(s0[si].cap == cm_id(i, n0[i].gen));
                    assert(n0[i].slot_refs as int == 1);
                } else {
                    let nid = cm_id(i, nodes[i].gen);
                    assert(nid != 0);
                    assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).present implies
                        cm_id(t, nodes[t].gen) != nid by {
                        assert(t != i);
                        assert(nodes[t].gen == n0[t].gen);
                    };
                    lemma_cm_refs_unreferenced_id(nodes, slots, nid, slots.len() as int);
                }
            } else {
                assert(!n0[i].present);
                assert(nodes[i].gen == n0[i].gen);
                lemma_cm_refs_swapped(s0, si, cm_id(i, n0[i].gen));
                assert(s0[si].cap != cm_id(i, n0[i].gen));
                assert(cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) == 0);
            }
        };
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies
            slots[s].cap / 0x1_0000_0000u64 >= 1
            && slots[s].cap / 0x1_0000_0000u64 <= nodes.len() by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(src != si);
        };
    };
    assert(cm_states_except(nodes, p));
    assert(cm_close_ok(nodes, slots, head, p));
    if p != 0xFFFF_FFFFu32 as int {
        lemma_depth_bounded(nodes, p, Set::<int>::empty());
    }
    assert(cm_cascade_fuel(nodes, p, 0));
}

proof fn lemma_close_free_leaf_revoked(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv_revoked(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8 || n0[k].state == 2u8,
        n0[k].slot_refs == 1,
        n0[k].children == 0,
        nodes.len() == n0.len(),
        !nodes[k].present,
        nodes[k].state == 0,
        nodes[k].slot_refs == 0,
        nodes[k].children == 0,
        nodes[k].parent == 0xFFFF_FFFFu32,
        n0[k].parent as int != k,
        n0[k].gen < 0xFFFF_FFFEu32 ==> !nodes[k].retired && nodes[k].gen == (n0[k].gen + 1) as u32 && nodes[k].next_free == head0 && head == k as u32,
        n0[k].gen >= 0xFFFF_FFFEu32 ==> nodes[k].retired && nodes[k].gen == n0[k].gen && nodes[k].next_free == 0xFFFF_FFFFu32 && head == head0,
        ({
            let p = n0[k].parent as int;
            &&& (n0[k].parent == 0xFFFF_FFFFu32 ==> forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j])
            &&& (n0[k].parent != 0xFFFF_FFFFu32 ==> {
                &&& 0 <= p < n0.len()
                &&& n0[p].children > 0
                &&& nodes[p].children == (n0[p].children - 1) as u32
                &&& nodes[p].present == n0[p].present
                &&& nodes[p].state == n0[p].state
                &&& nodes[p].slot_refs == n0[p].slot_refs
                &&& nodes[p].next_free == n0[p].next_free
                &&& nodes[p].retired == n0[p].retired
                &&& nodes[p].parent == n0[p].parent
                &&& nodes[p].depth == n0[p].depth
                &&& nodes[p].rights == n0[p].rights
                &&& nodes[p].gen == n0[p].gen
                &&& nodes[p].koid == n0[p].koid
                &&& nodes[p].object == n0[p].object
                &&& nodes[p].otype == n0[p].otype
                &&& nodes[p].owner == n0[p].owner
                &&& forall|j: int| 0 <= j < n0.len() && j != k && j != p ==> nodes[j] == n0[j]
            })
        }),
    ensures
        cm_close_ok_revoked(nodes, slots, head, n0[k].parent as int),
        cm_cascade_fuel(nodes, n0[k].parent as int, 0),
{
    let p = n0[k].parent as int;
    let id = cm_id(k, n0[k].gen);
    lemma_cm_unique_ref(s0, id, si);
    lemma_cm_refs_swapped(s0, si, id);
    assert(cm_refs(slots, id, slots.len() as int) == 0);
    assert forall|j: int| 0 <= j < n0.len() && j != k implies
        n0[j].next_free == nodes[j].next_free && n0[j].present == nodes[j].present
        && n0[j].retired == nodes[j].retired && n0[j].state == nodes[j].state by {
        if p != 0xFFFF_FFFFu32 as int && j == p {
            assert(nodes[j].next_free == n0[j].next_free);
            assert(nodes[j].present == n0[j].present);
            assert(nodes[j].retired == n0[j].retired);
            assert(nodes[j].state == n0[j].state);
        }
    };
    if n0[k].gen >= 0xFFFF_FFFEu32 {
        lemma_free_ok_retire(n0, nodes, head, k);
    } else {
        lemma_free_ok_push(n0, nodes, head0, k);
    }
    assert(cm_free_ok(nodes, head));
    lemma_depth_bounded(n0, k, Set::<int>::empty());
    assert(cm_child_count(n0, k, n0.len() as int) == 0);
    assert(cm_i1(nodes)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32 implies
            nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
            && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0 by {
            assert(i != k);
            if nodes[i].parent as int == k {
                lemma_child_count_hits(n0, k, i, n0.len() as int);
                assert(false);
            }
        };
    };
    assert(cm_i2(nodes));
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].owner == slots[s].pid
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(0 <= src < s0.len());
            assert(slots[s] == s0[src]);
            assert(src != si);
            assert(s0[src].cap != id);
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(j != k);
            assert(nodes[j].koid == n0[j].koid);
            assert(nodes[j].owner == n0[j].owner);
            assert(nodes[j].rights == n0[j].rights);
            assert(nodes[j].object == n0[j].object);
            assert(nodes[j].otype == n0[j].otype);
            assert(nodes[j].gen == n0[j].gen);
            assert(nodes[j].present == n0[j].present);
            assert(nodes[j].state == n0[j].state);
        };
    };
    assert(cm_counts_ok(nodes, slots)) by {
        assert forall|j: int| 0 <= j < n0.len() && j != k implies
            n0[j].present == nodes[j].present && n0[j].parent == nodes[j].parent by {
            if p != 0xFFFF_FFFFu32 as int && j == p {
                assert(nodes[j].present == n0[j].present);
                assert(nodes[j].parent == n0[j].parent);
            }
        };
        assert forall|q: int| 0 <= q < nodes.len() && (#[trigger] nodes[q]).present implies
            nodes[q].children as int == cm_child_count(nodes, q, nodes.len() as int) by {
            lemma_child_count_clear(n0, nodes, q, n0.len() as int, k, p);
            if q == p {
                assert(n0[q].children > 0);
                assert(nodes[q].children as int == n0[q].children as int - 1);
                assert(n0[q].children as int == cm_child_count(n0, q, n0.len() as int));
            } else {
                assert(nodes[q].children == n0[q].children);
                assert(n0[q].children as int == cm_child_count(n0, q, n0.len() as int));
            }
        };
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) by {
            let oid = cm_id(i, nodes[i].gen);
            lemma_cm_refs_swapped(s0, si, oid);
            assert(i != k);
            assert(nodes[i].gen == n0[i].gen);
            assert(nodes[i].slot_refs == n0[i].slot_refs);
            if s0[si].cap == oid {
                assert(0 <= i < 0xFFFF_FFFEint);
                assert(0 <= k < 0xFFFF_FFFEint);
                lemma_cm_id_injective(k, n0[k].gen, i, nodes[i].gen);
            }
            assert(s0[si].cap != oid);
            assert(n0[i].slot_refs as int == cm_refs(s0, oid, s0.len() as int));
        };
        assert(nodes.len() <= 0xFFFF_FFFEusize);
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            lemma_child_count_clear(n0, nodes, i, n0.len() as int, k, p);
            if i == k {
                assert(n0[i].children == 0);
                assert(cm_child_count(n0, i, n0.len() as int) == 0);
                if nodes[i].gen == n0[i].gen {
                    lemma_cm_refs_swapped(s0, si, cm_id(i, n0[i].gen));
                    assert(s0[si].cap == cm_id(i, n0[i].gen));
                    assert(n0[i].slot_refs as int == 1);
                } else {
                    let nid = cm_id(i, nodes[i].gen);
                    assert(nid != 0);
                    assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).present implies
                        cm_id(t, nodes[t].gen) != nid by {
                        assert(t != i);
                        assert(nodes[t].gen == n0[t].gen);
                    };
                    lemma_cm_refs_unreferenced_id_revoked(nodes, slots, nid, slots.len() as int);
                }
            } else {
                assert(!n0[i].present);
                assert(nodes[i].gen == n0[i].gen);
                lemma_cm_refs_swapped(s0, si, cm_id(i, n0[i].gen));
                assert(s0[si].cap != cm_id(i, n0[i].gen));
                assert(cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) == 0);
            }
        };
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies
            slots[s].cap / 0x1_0000_0000u64 >= 1
            && slots[s].cap / 0x1_0000_0000u64 <= nodes.len() by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(0 <= src < s0.len());
            assert(src != si);
        };
    };
    assert(cm_states_except(nodes, p));
    reveal(cm_close_ok_revoked);
    assert(cm_close_ok_revoked(nodes, slots, head, p));
    if p != 0xFFFF_FFFFu32 as int {
        lemma_depth_bounded(nodes, p, Set::<int>::empty());
    }
    assert(cm_cascade_fuel(nodes, p, 0));
}


proof fn lemma_cascade_stop(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    pre_up: int,
    pre_i: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        cm_close_ok(pre_n, pre_s, pre_h, pre_up),
        cm_cascade_fuel(pre_n, pre_up, pre_i),
        pre_up != 0xFFFF_FFFFu32 as int,
        nodes == pre_n,
        slots == pre_s,
        head == pre_h,
        up == 0xFFFF_FFFFu32 as int,
        ci == pre_i + 1,
        !cm_pending_empty(pre_n, pre_up),
    ensures
        cm_close_ok(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
{
    assert(cm_close_ok(pre_n, pre_s, pre_h, pre_up));
    assert(forall|i: int| 0 <= i < pre_n.len() && (#[trigger] pre_n[i]).present ==> cm_state_ok_node(pre_n[i]));
    reveal(cm_close_ok_revoked);
    assert(cm_close_ok_revoked(pre_n, pre_s, pre_h, pre_up));
    assert(cm_close_ok(nodes, slots, head, up));
    assert(pre_i + 1 <= nodes.len()) by {
        assert(0 <= pre_up < pre_n.len());
        assert(pre_n[pre_up].present);
        assert(pre_i + pre_n[pre_up].depth as int + 1 <= pre_n.len());
    };
    assert(cm_cascade_fuel(nodes, up, ci));
}

proof fn lemma_child_count_clear(
    old: Seq<CapModelNode>,
    new: Seq<CapModelNode>,
    q: int,
    hi: int,
    idx: int,
    parent: int,
)
    requires
        0 <= hi <= old.len(),
        hi <= new.len(),
        0 <= idx < old.len(),
        forall|j: int| 0 <= j < hi && j != idx ==> old[j].present == new[j].present && old[j].parent == new[j].parent,
        idx < hi ==> old[idx].present && old[idx].parent as int == parent,
        idx < hi ==> !new[idx].present,
    ensures
        cm_child_count(new, q, hi) == cm_child_count(old, q, hi) - if idx < hi && q == parent { 1int } else { 0int },
    decreases hi,
{
    if hi > 0 {
        lemma_child_count_clear(old, new, q, hi - 1, idx, parent);
    }
}

proof fn lemma_free_ok_retire(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    idx: int,
)
    requires
        cm_free_ok(oldn, head),
        oldn.len() == newn.len(),
        0 <= idx < oldn.len(),
        oldn[idx].present,
        newn[idx].retired,
        !newn[idx].present,
        newn[idx].state == 0u8,
        newn[idx].next_free == 0xFFFF_FFFFu32,
        forall|j: int| 0 <= j < oldn.len() && j != idx ==> oldn[j].next_free == newn[j].next_free
            && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired
            && oldn[j].state == newn[j].state,
    ensures
        cm_free_ok(newn, head),
{
    let fuel = (oldn.len() as int) + 1;
    lemma_present_not_on_free(oldn, head, idx, fuel);
    lemma_cm_free_chain_transfer_fuel(oldn, newn, head, idx, fuel, Set::<int>::empty());
    assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).present implies
        newn[t].next_free == 0xFFFF_FFFFu32 && !newn[t].retired by {
        assert(t != idx);
        assert(newn[t].present == oldn[t].present);
    };
    assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).retired implies
        !newn[t].present && newn[t].state == 0u8 && newn[t].next_free == 0xFFFF_FFFFu32 by {
        if t != idx {
            assert(newn[t] == oldn[t] || newn[t].retired == oldn[t].retired);
        }
    };
    assert forall|t: int|
        0 <= t < newn.len() && !newn[t].present && !newn[t].retired && newn[t].state == 0u8 implies
        cm_free_has(newn, head, t, fuel) by {
        assert(t != idx);
        assert(!oldn[t].present && !oldn[t].retired && oldn[t].state == 0u8);
        assert(cm_free_has(oldn, head, t, fuel));
        lemma_cm_free_has_transfer(oldn, newn, head, t, idx, fuel);
    };
}

proof fn lemma_free_ok_push(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    old_head: u32,
    idx: int,
)
    requires
        cm_free_ok(oldn, old_head),
        oldn.len() <= 0xFFFF_FFFEint,
        oldn.len() == newn.len(),
        0 <= idx < oldn.len(),
        oldn[idx].present,
        !newn[idx].present,
        !newn[idx].retired,
        newn[idx].state == 0u8,
        newn[idx].next_free == old_head,
        forall|j: int| 0 <= j < oldn.len() && j != idx ==> oldn[j].next_free == newn[j].next_free
            && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired
            && oldn[j].state == newn[j].state,
    ensures
        cm_free_ok(newn, idx as u32),
{
    let fuel = (oldn.len() as int) + 1;
    let n = oldn.len() as int;
    lemma_present_not_on_free(oldn, old_head, idx, fuel);
    lemma_chain_budget(oldn, old_head, fuel, Set::<int>::empty());
    lemma_cm_free_has_not_fewer(oldn, old_head, idx, n, fuel);
    lemma_chain_add_seen(oldn, old_head, n, Set::<int>::empty(), idx);
    let seen = Set::<int>::empty().insert(idx);
    assert forall|j: int| 0 <= j < oldn.len() && j != idx implies
        oldn[j].next_free == newn[j].next_free && oldn[j].present == newn[j].present
        && oldn[j].retired == newn[j].retired && oldn[j].state == newn[j].state by {};
    lemma_cm_free_chain_transfer_fuel(oldn, newn, old_head, idx, n, seen);
    assert(cm_free_chain_ok(newn, old_head, n, seen));
    assert(!newn[idx].present && !newn[idx].retired && newn[idx].state == 0u8);
    assert(newn[idx].next_free == old_head);
    assert(idx < 0xFFFF_FFFEint);
    assert((idx as u32) as int == idx);
    assert(fuel == n + 1);
    assert(cm_free_chain_ok(newn, idx as u32, fuel, Set::<int>::empty())) by {
        assert(cm_free_chain_ok(newn, newn[idx].next_free, fuel - 1, Set::<int>::empty().insert(idx)));
    };
    assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).present implies
        newn[t].next_free == 0xFFFF_FFFFu32 && !newn[t].retired by {
        assert(t != idx);
    };
    assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).retired implies
        !newn[t].present && newn[t].state == 0u8 && newn[t].next_free == 0xFFFF_FFFFu32 by {
        assert(t != idx);
    };
    assert forall|t: int|
        0 <= t < newn.len() && !newn[t].present && !newn[t].retired && newn[t].state == 0u8 implies
        cm_free_has(newn, idx as u32, t, fuel) by {
        if t == idx {
            assert(fuel > 0);
            assert(idx < 0xFFFF_FFFEint);
            assert(idx as u32 != 0xFFFF_FFFFu32);
            assert((idx as u32) as int == t);
            assert(cm_free_has(newn, idx as u32, t, fuel));
        } else {
            assert(t != (idx as u32) as int);
            assert(cm_free_has(oldn, old_head, t, fuel));
            lemma_has_budget(oldn, old_head, t, fuel, Set::<int>::empty());
            lemma_cm_free_has_transfer(oldn, newn, old_head, t, idx, n);
            assert(cm_free_has(newn, old_head, t, n));
            lemma_cm_free_has_tail(newn, idx as u32, t, fuel);
            assert(cm_free_has(newn, idx as u32, t, fuel));
        }
    };
}

#[verifier::rlimit(40)]
proof fn lemma_cascade_free(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    pre_up: int,
    pre_i: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        pre_n.len() <= 0xFFFF_FFFEint,
        cm_close_ok(pre_n, pre_s, pre_h, pre_up),
        cm_cascade_fuel(pre_n, pre_up, pre_i),
        cm_pending_empty(pre_n, pre_up),
        slots == pre_s,
        ci == pre_i + 1,
        nodes.len() == pre_n.len(),
        pre_n[pre_up].gen < 0xFFFF_FFFEu32 ==> nodes[pre_up] == cm_cleared_node((pre_n[pre_up].gen + 1) as u32, false, pre_h) && head == pre_up as u32,
        pre_n[pre_up].gen >= 0xFFFF_FFFEu32 ==> nodes[pre_up] == cm_cleared_node(pre_n[pre_up].gen, true, 0xFFFF_FFFFu32) && head == pre_h,
        up == pre_n[pre_up].parent as int,
        pre_n[pre_up].parent as int != pre_up,
        ({
            let p = pre_n[pre_up].parent as int;
            &&& (pre_n[pre_up].parent == 0xFFFF_FFFFu32 ==> forall|j: int| 0 <= j < pre_n.len() && j != pre_up ==> nodes[j] == pre_n[j])
            &&& (pre_n[pre_up].parent != 0xFFFF_FFFFu32 ==> {
                &&& 0 <= p < pre_n.len()
                &&& pre_n[p].children > 0
                &&& nodes[p].children == (pre_n[p].children - 1) as u32
                &&& nodes[p].present == pre_n[p].present
                &&& nodes[p].state == pre_n[p].state
                &&& nodes[p].slot_refs == pre_n[p].slot_refs
                &&& nodes[p].parent == pre_n[p].parent
                &&& nodes[p].depth == pre_n[p].depth
                &&& nodes[p].rights == pre_n[p].rights
                &&& nodes[p].gen == pre_n[p].gen
                &&& nodes[p].retired == pre_n[p].retired
                &&& nodes[p].next_free == pre_n[p].next_free
                &&& nodes[p].koid == pre_n[p].koid
                &&& nodes[p].object == pre_n[p].object
                &&& nodes[p].otype == pre_n[p].otype
                &&& nodes[p].owner == pre_n[p].owner
                &&& forall|j: int| 0 <= j < pre_n.len() && j != pre_up && j != p ==> nodes[j] == pre_n[j]
            })
        }),
    ensures
        cm_close_ok(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
{
    let p = pre_n[pre_up].parent as int;
    assert(0 <= pre_up < 0xFFFF_FFFEint);
    let old_id = cm_id(pre_up, pre_n[pre_up].gen);
    assert(old_id != 0);
    assert(cm_refs(pre_s, old_id, pre_s.len() as int) == 0);
    assert(slots == pre_s);
    lemma_depth_bounded(pre_n, pre_up, Set::<int>::empty());
    assert(cm_child_count(pre_n, pre_up, pre_n.len() as int) == 0);
    assert(cm_i1(nodes)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32 implies
            nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
            && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0 by {
            assert(i != pre_up);
            if nodes[i].parent as int == pre_up {
                lemma_child_count_hits(pre_n, pre_up, i, pre_n.len() as int);
                assert(false);
            }
        };
    };
    assert(cm_i2(nodes));
    assert(cm_shadow(nodes, slots));
    assert(cm_counts_ok(nodes, slots)) by {
        assert forall|q: int| 0 <= q < nodes.len() && (#[trigger] nodes[q]).present implies
            nodes[q].children as int == cm_child_count(nodes, q, nodes.len() as int) by {
            assert forall|j: int| 0 <= j < pre_n.len() && j != pre_up implies
                pre_n[j].present == nodes[j].present && pre_n[j].parent == nodes[j].parent by {
                if p != 0xFFFF_FFFFu32 as int && j == p {
                    assert(nodes[j].present == pre_n[j].present);
                    assert(nodes[j].parent == pre_n[j].parent);
                }
            };
            lemma_child_count_clear(pre_n, nodes, q, pre_n.len() as int, pre_up, p);
            if q == p {
                assert(pre_n[q].children > 0);
                assert(nodes[q].children as int == pre_n[q].children as int - 1);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            } else {
                assert(nodes[q].children == pre_n[q].children);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            }
        };
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) by {
            assert(i != pre_up);
            assert(nodes[i].gen == pre_n[i].gen);
            assert(nodes[i].slot_refs == pre_n[i].slot_refs);
            assert(slots == pre_s);
            assert(pre_n[i].slot_refs as int == cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int));
        };
        assert(nodes.len() <= 0xFFFF_FFFEusize);
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            lemma_child_count_clear(pre_n, nodes, i, pre_n.len() as int, pre_up, p);
            if i == pre_up {
                assert(pre_n[i].children == 0);
                assert(cm_child_count(pre_n, i, pre_n.len() as int) == 0);
                if nodes[i].gen == pre_n[i].gen {
                    assert(cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int) == 0);
                    assert(slots == pre_s);
                } else {
                    assert(cm_id(i, nodes[i].gen) != 0);
                    lemma_cm_refs_unreferenced_id(pre_n, slots, cm_id(i, nodes[i].gen), slots.len() as int);
                }
            } else {
                assert(!pre_n[i].present);
                assert(nodes[i].gen == pre_n[i].gen);
                assert(cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int) == 0);
            }
        };
    };
    assert forall|j: int| 0 <= j < pre_n.len() && j != pre_up implies
        pre_n[j].next_free == nodes[j].next_free && pre_n[j].present == nodes[j].present
        && pre_n[j].retired == nodes[j].retired && pre_n[j].state == nodes[j].state by {
        if p != 0xFFFF_FFFFu32 as int && j == p {
            assert(nodes[j].next_free == pre_n[j].next_free);
            assert(nodes[j].present == pre_n[j].present);
            assert(nodes[j].retired == pre_n[j].retired);
            assert(nodes[j].state == pre_n[j].state);
        }
    };
    if pre_n[pre_up].gen >= 0xFFFF_FFFEu32 {
        assert(head == pre_h);
        assert(nodes[pre_up].retired && !nodes[pre_up].present && nodes[pre_up].state == 0u8);
        assert(nodes[pre_up].next_free == 0xFFFF_FFFFu32);
        lemma_free_ok_retire(pre_n, nodes, head, pre_up);
    } else {
        assert(head == pre_up as u32);
        assert(!nodes[pre_up].retired && !nodes[pre_up].present && nodes[pre_up].state == 0u8);
        assert(nodes[pre_up].next_free == pre_h);
        lemma_free_ok_push(pre_n, nodes, pre_h, pre_up);
    }
    assert(cm_free_ok(nodes, head));
    assert(cm_states_except(nodes, up));
    reveal(cm_close_ok_revoked);
    assert(cm_close_ok(nodes, slots, head, up));
    assert(cm_close_ok_revoked(nodes, slots, head, up));
    assert(cm_cascade_fuel(nodes, up, ci));
}

proof fn lemma_cascade_free_revoked(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    pre_up: int,
    pre_i: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        pre_n.len() <= 0xFFFF_FFFEint,
        cm_close_ok_revoked(pre_n, pre_s, pre_h, pre_up),
        cm_cascade_fuel(pre_n, pre_up, pre_i),
        cm_pending_empty(pre_n, pre_up),
        slots == pre_s,
        ci == pre_i + 1,
        nodes.len() == pre_n.len(),
        pre_n[pre_up].gen < 0xFFFF_FFFEu32 ==> nodes[pre_up] == cm_cleared_node((pre_n[pre_up].gen + 1) as u32, false, pre_h) && head == pre_up as u32,
        pre_n[pre_up].gen >= 0xFFFF_FFFEu32 ==> nodes[pre_up] == cm_cleared_node(pre_n[pre_up].gen, true, 0xFFFF_FFFFu32) && head == pre_h,
        up == pre_n[pre_up].parent as int,
        pre_n[pre_up].parent as int != pre_up,
        ({
            let p = pre_n[pre_up].parent as int;
            &&& (pre_n[pre_up].parent == 0xFFFF_FFFFu32 ==> forall|j: int| 0 <= j < pre_n.len() && j != pre_up ==> nodes[j] == pre_n[j])
            &&& (pre_n[pre_up].parent != 0xFFFF_FFFFu32 ==> {
                &&& 0 <= p < pre_n.len()
                &&& pre_n[p].children > 0
                &&& nodes[p].children == (pre_n[p].children - 1) as u32
                &&& nodes[p].present == pre_n[p].present
                &&& nodes[p].state == pre_n[p].state
                &&& nodes[p].slot_refs == pre_n[p].slot_refs
                &&& nodes[p].parent == pre_n[p].parent
                &&& nodes[p].depth == pre_n[p].depth
                &&& nodes[p].rights == pre_n[p].rights
                &&& nodes[p].gen == pre_n[p].gen
                &&& nodes[p].retired == pre_n[p].retired
                &&& nodes[p].next_free == pre_n[p].next_free
                &&& nodes[p].koid == pre_n[p].koid
                &&& nodes[p].object == pre_n[p].object
                &&& nodes[p].otype == pre_n[p].otype
                &&& nodes[p].owner == pre_n[p].owner
                &&& forall|j: int| 0 <= j < pre_n.len() && j != pre_up && j != p ==> nodes[j] == pre_n[j]
            })
        }),
    ensures
        cm_close_ok_revoked(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
{
    reveal(cm_close_ok_revoked);
    let p = pre_n[pre_up].parent as int;
    assert(0 <= pre_up < 0xFFFF_FFFEint);
    let old_id = cm_id(pre_up, pre_n[pre_up].gen);
    assert(old_id != 0);
    assert(cm_refs(pre_s, old_id, pre_s.len() as int) == 0);
    assert(slots == pre_s);
    lemma_depth_bounded(pre_n, pre_up, Set::<int>::empty());
    assert(cm_child_count(pre_n, pre_up, pre_n.len() as int) == 0);
    assert(cm_i1(nodes)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32 implies
            nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
            && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0 by {
            assert(i != pre_up);
            if nodes[i].parent as int == pre_up {
                lemma_child_count_hits(pre_n, pre_up, i, pre_n.len() as int);
                assert(false);
            }
        };
    };
    assert(cm_i2(nodes));
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(slots == pre_s);
            assert(cm_held(pre_n[j]));
            if j == pre_up {
                assert(pre_n[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64);
                assert(slots[s].cap as int == (j + 1) * 0x1_0000_0000int + pre_n[j].gen as int) by {
                    let tag = slots[s].cap / 0x1_0000_0000u64;
                    let g = slots[s].cap % 0x1_0000_0000u64;
                    assert(slots[s].cap as int == tag as int * 0x1_0000_0000int + g as int);
                };
                assert(slots[s].cap == old_id);
                assert(pre_s[s].cap == old_id);
                lemma_cm_refs_lower(pre_s, old_id, pre_s.len() as int, s + 1);
                assert(cm_refs(pre_s, old_id, s + 1) == cm_refs(pre_s, old_id, s) + 1);
                lemma_cm_refs_nonneg(pre_s, old_id, s);
                assert(false);
            }
            assert(j != pre_up);
            assert(nodes[j].present == pre_n[j].present);
            assert(nodes[j].state == pre_n[j].state);
            assert(nodes[j].gen == pre_n[j].gen);
            assert(nodes[j].koid == pre_n[j].koid);
            assert(nodes[j].object == pre_n[j].object);
            assert(nodes[j].otype == pre_n[j].otype);
            assert(nodes[j].rights == pre_n[j].rights);
            assert(nodes[j].owner == pre_n[j].owner);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            assert(slots == pre_s);
        };
    };
    assert(cm_counts_ok(nodes, slots)) by {
        assert forall|q: int| 0 <= q < nodes.len() && (#[trigger] nodes[q]).present implies
            nodes[q].children as int == cm_child_count(nodes, q, nodes.len() as int) by {
            assert forall|j: int| 0 <= j < pre_n.len() && j != pre_up implies
                pre_n[j].present == nodes[j].present && pre_n[j].parent == nodes[j].parent by {
                if p != 0xFFFF_FFFFu32 as int && j == p {
                    assert(nodes[j].present == pre_n[j].present);
                    assert(nodes[j].parent == pre_n[j].parent);
                }
            };
            lemma_child_count_clear(pre_n, nodes, q, pre_n.len() as int, pre_up, p);
            if q == p {
                assert(pre_n[q].children > 0);
                assert(nodes[q].children as int == pre_n[q].children as int - 1);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            } else {
                assert(nodes[q].children == pre_n[q].children);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            }
        };
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) by {
            assert(i != pre_up);
            assert(nodes[i].gen == pre_n[i].gen);
            assert(nodes[i].slot_refs == pre_n[i].slot_refs);
            assert(slots == pre_s);
            assert(pre_n[i].slot_refs as int == cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int));
        };
        assert(nodes.len() <= 0xFFFF_FFFEusize);
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            lemma_child_count_clear(pre_n, nodes, i, pre_n.len() as int, pre_up, p);
            if i == pre_up {
                assert(pre_n[i].children == 0);
                assert(cm_child_count(pre_n, i, pre_n.len() as int) == 0);
                if nodes[i].gen == pre_n[i].gen {
                    assert(cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int) == 0);
                    assert(slots == pre_s);
                } else {
                    assert(cm_id(i, nodes[i].gen) != 0);
                    lemma_cm_refs_unreferenced_id_revoked(pre_n, slots, cm_id(i, nodes[i].gen), slots.len() as int);
                }
            } else {
                assert(!pre_n[i].present);
                assert(nodes[i].gen == pre_n[i].gen);
                assert(cm_refs(pre_s, cm_id(i, pre_n[i].gen), pre_s.len() as int) == 0);
            }
        };
    };
    assert forall|j: int| 0 <= j < pre_n.len() && j != pre_up implies
        pre_n[j].next_free == nodes[j].next_free && pre_n[j].present == nodes[j].present
        && pre_n[j].retired == nodes[j].retired && pre_n[j].state == nodes[j].state by {
        if p != 0xFFFF_FFFFu32 as int && j == p {
            assert(nodes[j].next_free == pre_n[j].next_free);
            assert(nodes[j].present == pre_n[j].present);
            assert(nodes[j].retired == pre_n[j].retired);
            assert(nodes[j].state == pre_n[j].state);
        }
    };
    if pre_n[pre_up].gen >= 0xFFFF_FFFEu32 {
        assert(head == pre_h);
        assert(nodes[pre_up].retired && !nodes[pre_up].present && nodes[pre_up].state == 0u8);
        assert(nodes[pre_up].next_free == 0xFFFF_FFFFu32);
        lemma_free_ok_retire(pre_n, nodes, head, pre_up);
    } else {
        assert(head == pre_up as u32);
        assert(!nodes[pre_up].retired && !nodes[pre_up].present && nodes[pre_up].state == 0u8);
        assert(nodes[pre_up].next_free == pre_h);
        lemma_free_ok_push(pre_n, nodes, pre_h, pre_up);
    }
    assert(cm_free_ok(nodes, head));
    assert(cm_states_except(nodes, up));
    assert(cm_close_ok_revoked(nodes, slots, head, up));
    assert(cm_cascade_fuel(nodes, up, ci));
}

proof fn lemma_close_ok_revoked_is_inv(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
)
    requires
        nodes.len() <= 0xFFFF_FFFEint,
        cm_close_ok_revoked(nodes, slots, head, 0xFFFF_FFFFu32 as int),
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    reveal(cm_close_ok_revoked);
    assert(0xFFFF_FFFFu32 as int >= nodes.len());
    assert(!cm_pending_empty(nodes, 0xFFFF_FFFFu32 as int));
    assert(cm_i3(nodes, slots)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies {
            &&& nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8
            &&& nodes[i].state == 1u8 ==> nodes[i].slot_refs > 0
            &&& nodes[i].state == 3u8 ==> (nodes[i].slot_refs == 0 && nodes[i].children > 0)
            &&& nodes[i].state == 2u8 ==> (nodes[i].slot_refs > 0 || nodes[i].children > 0)
            &&& nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            &&& nodes[i].children as int == cm_child_count(nodes, i, nodes.len() as int)
        } by {
            assert(cm_state_ok_node(nodes[i]));
        };
    };
}

proof fn lemma_cascade_exit_revoked(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        nodes.len() <= 0xFFFF_FFFEint,
        cm_close_ok_revoked(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
        ci >= nodes.len() || up == 0xFFFF_FFFFu32 as int,
    ensures
        up == 0xFFFF_FFFFu32 as int,
        cm_inv_revoked(nodes, slots, head),
{
    if up != 0xFFFF_FFFFu32 as int {
        assert(ci >= nodes.len());
        assert(ci + nodes[up].depth as int + 1 <= nodes.len());
        assert(false);
    }
    lemma_close_ok_revoked_is_inv(nodes, slots, head);
}

proof fn lemma_cascade_stop_revoked(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    pre_up: int,
    pre_i: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        cm_close_ok_revoked(pre_n, pre_s, pre_h, pre_up),
        cm_cascade_fuel(pre_n, pre_up, pre_i),
        pre_up != 0xFFFF_FFFFu32 as int,
        nodes == pre_n,
        slots == pre_s,
        head == pre_h,
        up == 0xFFFF_FFFFu32 as int,
        ci == pre_i + 1,
        !cm_pending_empty(pre_n, pre_up),
    ensures
        cm_close_ok_revoked(nodes, slots, head, up),
        cm_cascade_fuel(nodes, up, ci),
{
    reveal(cm_close_ok_revoked);
    assert(forall|i: int| 0 <= i < pre_n.len() && (#[trigger] pre_n[i]).present ==> cm_state_ok_node(pre_n[i]));
    assert(cm_close_ok_revoked(nodes, slots, head, up));
    assert(pre_i + 1 <= nodes.len()) by {
        assert(0 <= pre_up < pre_n.len());
        assert(pre_n[pre_up].present);
        assert(pre_i + pre_n[pre_up].depth as int + 1 <= pre_n.len());
    };
    assert(cm_cascade_fuel(nodes, up, ci));
}

#[verifier::rlimit(40)]
fn verified_cap_model_close(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: &mut u32,
    slot: usize,
) -> (ok: bool)
    requires
        cm_inv(old(nodes)@, old(slots)@, *old(free_head)),
        old(nodes).len() <= 0xFFFF_FFFEusize,
    ensures
        !ok ==> nodes@ == old(nodes)@ && slots@ == old(slots)@ && *free_head == *old(free_head),
        ok ==> slots@.len() + 1 == old(slots)@.len(),
        ok ==> nodes@.len() == old(nodes)@.len(),
        ok ==> cm_inv(nodes@, slots@, *free_head),
{
    let ghost n_start = nodes@;
    let ghost s_start = slots@;
    let ghost h_start: u32 = *free_head;
    let ghost mut slots_pre: Seq<CapShadowSlot> = Seq::empty();
    let ok = smros_cap_model_close_body!(
        verus_exec_expr, nodes, slots, free_head, slot, k, ci, up,
        [
            proof { slots_pre = slots@; }
            let ghost n0 = nodes@;
            let ghost s0 = slots@;
            let ghost head0: u32 = *free_head;
            proof { assert(n0.len() <= 0xFFFF_FFFEusize); }
        ],
        [
            invariant
                ci <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_close_ok(nodes@, slots@, *free_head, up as int),
                cm_cascade_fuel(nodes@, up as int, ci as int),
            decreases nodes.len() - ci,
        ],
        [
            let ghost pre_n = nodes@;
            let ghost pre_s = slots@;
            let ghost pre_h: u32 = *free_head;
            let ghost pre_up: int = up as int;
            let ghost pre_i: int = ci as int;
        ],
        [
            proof {
                if pre_up < 0 || pre_up >= pre_n.len()
                    || !pre_n[pre_up].present
                    || !(pre_n[pre_up].state == 2u8 || pre_n[pre_up].state == 3u8)
                    || pre_n[pre_up].slot_refs != 0
                    || pre_n[pre_up].children != 0
                {
                    assert(nodes@ == pre_n);
                    assert(slots@ == pre_s);
                    assert(*free_head == pre_h);
                    assert(up == 0xFFFF_FFFFu32);
                    lemma_cascade_stop(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                } else {
                    let p = pre_n[pre_up].parent;
                    assert(p as int != pre_up);
                    assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < pre_n.len() && j != pre_up ==> nodes@[j] == pre_n[j]));
                    if p != 0xFFFF_FFFFu32 {
                        assert(pre_n[pre_up].present);
                        assert(pre_n[pre_up].parent == p);
                        assert(0 <= (p as int) < pre_n.len());
                        lemma_child_count_hits(pre_n, p as int, pre_up, pre_n.len() as int);
                        assert(pre_n[p as int].children as int == cm_child_count(pre_n, p as int, pre_n.len() as int));
                        assert(pre_n[p as int].children > 0);
                        assert(nodes@[p as int].children == (pre_n[p as int].children - 1) as u32);
                        assert(nodes@[p as int].present == pre_n[p as int].present);
                        assert(nodes@[p as int].state == pre_n[p as int].state);
                        assert(nodes@[p as int].slot_refs == pre_n[p as int].slot_refs);
                        assert(nodes@[p as int].parent == pre_n[p as int].parent);
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(nodes@[p as int].rights == pre_n[p as int].rights);
                        assert(nodes@[p as int].gen == pre_n[p as int].gen);
                        assert(nodes@[p as int].retired == pre_n[p as int].retired);
                        assert(nodes@[p as int].next_free == pre_n[p as int].next_free);
                        assert(nodes@[p as int].koid == pre_n[p as int].koid);
                        assert(nodes@[p as int].object == pre_n[p as int].object);
                        assert(nodes@[p as int].otype == pre_n[p as int].otype);
                        assert(nodes@[p as int].owner == pre_n[p as int].owner);
                        assert(forall|j: int| 0 <= j < pre_n.len() && j != pre_up && j != p as int ==> nodes@[j] == pre_n[j]);
                    }
                    assert(pre_n.len() <= 0xFFFF_FFFEusize);
                    lemma_cascade_free(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                }
            }
        ],
        [
            proof {
                let si = slot as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                assert(n0[ki].present && n0[ki].state == 1u8 && n0[ki].slot_refs == 1 && n0[ki].children == 0);
                assert(nodes@.len() == n0.len());
                assert(!nodes@[ki].present && nodes@[ki].state == 0);
                assert(nodes@[ki].slot_refs == 0 && nodes@[ki].children == 0);
                assert(n0[ki].parent as int != ki);
                assert(n0[ki].gen < 0xFFFF_FFFEu32 ==> nodes@[ki].gen == (n0[ki].gen + 1) as u32 && !nodes@[ki].retired && *free_head == ki as u32);
                assert(n0[ki].gen >= 0xFFFF_FFFEu32 ==> nodes@[ki].retired && *free_head == head0 && nodes@[ki].gen == n0[ki].gen);
                let p = n0[ki].parent;
                assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki ==> nodes@[j] == n0[j]));
                if p != 0xFFFF_FFFFu32 {
                    lemma_child_count_hits(n0, p as int, ki, n0.len() as int);
                    assert(n0[p as int].children as int == cm_child_count(n0, p as int, n0.len() as int));
                    assert(n0[p as int].children > 0);
                    assert(0 <= (p as int) && (p as int) < n0.len());
                    assert(nodes@[p as int].present == n0[p as int].present);
                    assert(nodes@[p as int].state == n0[p as int].state);
                    assert(nodes@[p as int].slot_refs == n0[p as int].slot_refs);
                    assert(nodes@[p as int].next_free == n0[p as int].next_free);
                    assert(nodes@[p as int].retired == n0[p as int].retired);
                    assert(nodes@[p as int].parent == n0[p as int].parent);
                    assert(nodes@[p as int].depth == n0[p as int].depth);
                    assert(nodes@[p as int].rights == n0[p as int].rights);
                    assert(nodes@[p as int].gen == n0[p as int].gen);
                    assert(nodes@[p as int].koid == n0[p as int].koid);
                    assert(nodes@[p as int].object == n0[p as int].object);
                    assert(nodes@[p as int].otype == n0[p as int].otype);
                    assert(nodes@[p as int].owner == n0[p as int].owner);
                }
                assert(p != 0xFFFF_FFFFu32 ==> nodes@[p as int].children == (n0[p as int].children - 1) as u32);
                assert(p != 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki && j != p as int ==> nodes@[j] == n0[j]));
                lemma_close_free_leaf(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
            }
        ],
        [
            proof {
                let si = slot as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                if n0[ki].slot_refs > 1 {
                    lemma_close_decrement(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                } else {
                    lemma_close_zombie(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                }
            }
        ],
        [
            proof {
                assert(nodes@.len() <= 0xFFFF_FFFEusize);
                lemma_cascade_exit(nodes@, slots@, *free_head, up as int, ci as int);
            }
        ],
        [
            proof {
                let si = slot as int;
                assert(swapped_out(s0, slots@, si));
                if s0[si].cap == 0 {
                    assert(nodes@ == n0);
                    assert(*free_head == head0);
                    lemma_close_none(n0, s0, head0, nodes@, slots@, *free_head, si);
                }
                assert(cm_inv(nodes@, slots@, *free_head));
            }
        ],
        [],
        [],
        [],
        []
    );
    proof {
        if ok {
            assert(slots@.len() + 1 == s_start.len());
            assert(cm_inv(nodes@, slots@, *free_head));
        } else {
            assert(nodes@ == n_start);
            assert(slots@ == s_start);
            assert(*free_head == h_start);
        }
    }
    ok
}

proof fn lemma_close_zombie_revoked(
    n0: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    head0: u32,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    si: int,
    k: int,
)
    requires
        cm_inv_revoked(n0, s0, head0),
        n0.len() <= 0xFFFF_FFFEint,
        0 <= si < s0.len(),
        0 <= k < n0.len(),
        swapped_out(s0, slots, si),
        head == head0,
        s0[si].cap == cm_id(k, n0[k].gen),
        n0[k].present,
        n0[k].state == 1u8,
        n0[k].slot_refs == 1,
        n0[k].children > 0,
        nodes.len() == n0.len(),
        forall|j: int| 0 <= j < n0.len() && j != k ==> nodes[j] == n0[j],
        nodes[k].slot_refs == 0,
        nodes[k].state == 3u8,
        nodes[k].present == n0[k].present,
        nodes[k].gen == n0[k].gen,
        nodes[k].retired == n0[k].retired,
        nodes[k].koid == n0[k].koid,
        nodes[k].object == n0[k].object,
        nodes[k].otype == n0[k].otype,
        nodes[k].rights == n0[k].rights,
        nodes[k].owner == n0[k].owner,
        nodes[k].parent == n0[k].parent,
        nodes[k].children == n0[k].children,
        nodes[k].depth == n0[k].depth,
        nodes[k].next_free == n0[k].next_free,
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    let id = cm_id(k, n0[k].gen);
    lemma_cm_unique_ref(s0, id, si);
    lemma_cm_refs_swapped(s0, si, id);
    assert(cm_refs(slots, id, slots.len() as int) == 0);
    assert forall|i: int| 0 <= i < nodes.len() && i != k implies
        cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int) by {
        let oid = cm_id(i, n0[i].gen);
        lemma_cm_refs_swapped(s0, si, oid);
        if s0[si].cap == oid {
            lemma_cm_id_injective(k, n0[k].gen, i, n0[i].gen);
        }
    };
    assert forall|p: int| 0 <= p < nodes.len() implies
        cm_child_count(nodes, p, nodes.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
        lemma_cm_child_count_same(nodes, n0, p, n0.len() as int);
    };
    assert(cm_i1(nodes));
    assert(cm_i2(nodes));
    assert(cm_i3(nodes, slots)) by {
        assert(nodes[k].state == 3u8 && nodes[k].slot_refs == 0 && nodes[k].children > 0);
    };
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let src = if s == si { s0.len() as int - 1 } else { s };
            assert(slots[s] == s0[src]);
            assert(src != si);
            assert(s0[src].cap != id);
        };
        assert forall|a: int, b: int| 0 <= a < b < slots.len() implies
            !((#[trigger] slots[a]).pid == (#[trigger] slots[b]).pid && slots[a].handle == slots[b].handle) by {
            let sa = if a == si { s0.len() as int - 1 } else { a };
            let sb = if b == si { s0.len() as int - 1 } else { b };
            assert(slots[a] == s0[sa] && slots[b] == s0[sb] && sa != sb);
        };
    };
    lemma_present_not_on_free(n0, head0, k, (n0.len() as int) + 1);
    lemma_cm_free_chain_transfer_fuel(n0, nodes, head0, k, (n0.len() as int) + 1, Set::<int>::empty());
    assert(cm_free_ok(nodes, head)) by {
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).present implies
            nodes[t].next_free == 0xFFFF_FFFFu32 && !nodes[t].retired by {
            if t != k {
                assert(nodes[t] == n0[t]);
            }
        };
        assert forall|t: int| 0 <= t < nodes.len() && (#[trigger] nodes[t]).retired implies
            !nodes[t].present && nodes[t].state == 0u8 && nodes[t].next_free == 0xFFFF_FFFFu32 by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
        };
        assert forall|t: int|
            0 <= t < nodes.len() && !nodes[t].present && !nodes[t].retired && nodes[t].state == 0u8 implies
            cm_free_has(nodes, head, t, (nodes.len() as int) + 1) by {
            assert(t != k);
            assert(nodes[t] == n0[t]);
            lemma_cm_free_has_transfer(n0, nodes, head, t, k, (n0.len() as int) + 1);
        };
    };
}


fn verified_cap_model_close_revoked(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: &mut u32,
    slot: usize,
) -> (ok: bool)
    requires
        cm_inv_revoked(old(nodes)@, old(slots)@, *old(free_head)),
        old(nodes).len() <= 0xFFFF_FFFEusize,
    ensures
        !ok ==> nodes@ == old(nodes)@ && slots@ == old(slots)@ && *free_head == *old(free_head),
        ok ==> slots@.len() + 1 == old(slots)@.len(),
        ok ==> nodes@.len() == old(nodes)@.len(),
        ok ==> cm_inv_revoked(nodes@, slots@, *free_head),
        ok ==> (
            forall|s: int| 0 <= s < slots@.len() && (#[trigger] slots@[s]).cap != 0 ==> {
                let k = (slots@[s].cap / 0x1_0000_0000u64) - 1;
                nodes@[k].state == 1u8
            }
        ) ==> cm_inv(nodes@, slots@, *free_head),
{
    let ghost n_start = nodes@;
    let ghost s_start = slots@;
    let ghost h_start: u32 = *free_head;
    let ghost mut slots_pre: Seq<CapShadowSlot> = Seq::empty();
    let ok = smros_cap_model_close_body!(
        verus_exec_expr, nodes, slots, free_head, slot, k, ci, up,
        [
            proof { slots_pre = slots@; }
            let ghost n0 = nodes@;
            let ghost s0 = slots@;
            let ghost head0: u32 = *free_head;
            proof {
                assert(n0.len() <= 0xFFFF_FFFEusize);
                reveal(cm_close_ok_revoked);
                assert(cm_close_ok_revoked(n0, s0, head0, 0xFFFF_FFFFu32 as int));
            }
        ],
        [
            invariant
                ci <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_close_ok_revoked(nodes@, slots@, *free_head, up as int),
                cm_cascade_fuel(nodes@, up as int, ci as int),
            decreases nodes.len() - ci,
        ],
        [
            let ghost pre_n = nodes@;
            let ghost pre_s = slots@;
            let ghost pre_h: u32 = *free_head;
            let ghost pre_up: int = up as int;
            let ghost pre_i: int = ci as int;
        ],
        [
            proof {
                if pre_up < 0 || pre_up >= pre_n.len()
                    || !pre_n[pre_up].present
                    || !(pre_n[pre_up].state == 2u8 || pre_n[pre_up].state == 3u8)
                    || pre_n[pre_up].slot_refs != 0
                    || pre_n[pre_up].children != 0
                {
                    assert(nodes@ == pre_n);
                    assert(slots@ == pre_s);
                    assert(*free_head == pre_h);
                    assert(up == 0xFFFF_FFFFu32);
                    lemma_cascade_stop_revoked(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                } else {
                    let p = pre_n[pre_up].parent;
                    assert(p as int != pre_up);
                    assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < pre_n.len() && j != pre_up ==> nodes@[j] == pre_n[j]));
                    if p != 0xFFFF_FFFFu32 {
                        assert(pre_n[pre_up].present);
                        assert(pre_n[pre_up].parent == p);
                        assert(0 <= (p as int) < pre_n.len());
                        lemma_child_count_hits(pre_n, p as int, pre_up, pre_n.len() as int);
                        assert(pre_n[p as int].children as int == cm_child_count(pre_n, p as int, pre_n.len() as int));
                        assert(pre_n[p as int].children > 0);
                        assert(nodes@[p as int].children == (pre_n[p as int].children - 1) as u32);
                        assert(nodes@[p as int].present == pre_n[p as int].present);
                        assert(nodes@[p as int].state == pre_n[p as int].state);
                        assert(nodes@[p as int].slot_refs == pre_n[p as int].slot_refs);
                        assert(nodes@[p as int].parent == pre_n[p as int].parent);
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(nodes@[p as int].rights == pre_n[p as int].rights);
                        assert(nodes@[p as int].gen == pre_n[p as int].gen);
                        assert(nodes@[p as int].retired == pre_n[p as int].retired);
                        assert(nodes@[p as int].next_free == pre_n[p as int].next_free);
                        assert(nodes@[p as int].koid == pre_n[p as int].koid);
                        assert(nodes@[p as int].object == pre_n[p as int].object);
                        assert(nodes@[p as int].otype == pre_n[p as int].otype);
                        assert(nodes@[p as int].owner == pre_n[p as int].owner);
                        assert(forall|j: int| 0 <= j < pre_n.len() && j != pre_up && j != p as int ==> nodes@[j] == pre_n[j]);
                    }
                    assert(pre_n.len() <= 0xFFFF_FFFEusize);
                    lemma_cascade_free_revoked(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                }
            }
        ],
        [
            proof {
                let si = slot as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                assert(n0[ki].present && (n0[ki].state == 1u8 || n0[ki].state == 2u8) && n0[ki].slot_refs == 1 && n0[ki].children == 0);
                assert(nodes@.len() == n0.len());
                assert(!nodes@[ki].present && nodes@[ki].state == 0);
                assert(nodes@[ki].slot_refs == 0 && nodes@[ki].children == 0);
                assert(n0[ki].parent as int != ki);
                assert(n0[ki].gen < 0xFFFF_FFFEu32 ==> nodes@[ki].gen == (n0[ki].gen + 1) as u32 && !nodes@[ki].retired && *free_head == ki as u32);
                assert(n0[ki].gen >= 0xFFFF_FFFEu32 ==> nodes@[ki].retired && *free_head == head0 && nodes@[ki].gen == n0[ki].gen);
                let p = n0[ki].parent;
                assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki ==> nodes@[j] == n0[j]));
                if p != 0xFFFF_FFFFu32 {
                    lemma_child_count_hits(n0, p as int, ki, n0.len() as int);
                    assert(n0[p as int].children as int == cm_child_count(n0, p as int, n0.len() as int));
                    assert(n0[p as int].children > 0);
                    assert(0 <= (p as int) && (p as int) < n0.len());
                    assert(nodes@[p as int].present == n0[p as int].present);
                    assert(nodes@[p as int].state == n0[p as int].state);
                    assert(nodes@[p as int].slot_refs == n0[p as int].slot_refs);
                    assert(nodes@[p as int].next_free == n0[p as int].next_free);
                    assert(nodes@[p as int].retired == n0[p as int].retired);
                    assert(nodes@[p as int].parent == n0[p as int].parent);
                    assert(nodes@[p as int].depth == n0[p as int].depth);
                    assert(nodes@[p as int].rights == n0[p as int].rights);
                    assert(nodes@[p as int].gen == n0[p as int].gen);
                    assert(nodes@[p as int].koid == n0[p as int].koid);
                    assert(nodes@[p as int].object == n0[p as int].object);
                    assert(nodes@[p as int].otype == n0[p as int].otype);
                    assert(nodes@[p as int].owner == n0[p as int].owner);
                }
                assert(p != 0xFFFF_FFFFu32 ==> nodes@[p as int].children == (n0[p as int].children - 1) as u32);
                assert(p != 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki && j != p as int ==> nodes@[j] == n0[j]));
                lemma_close_free_leaf_revoked(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
            }
        ],
        [
            proof {
                let si = slot as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                if n0[ki].slot_refs > 1 {
                    lemma_close_decrement_revoked(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                    reveal(cm_close_ok_revoked);
                    assert(cm_inv_revoked(nodes@, slots@, *free_head));
                    assert(cm_close_ok_revoked(nodes@, slots@, *free_head, 0xFFFF_FFFFu32 as int));
                } else if n0[ki].state == 2u8 {
                    lemma_close_hold_revoked(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                    reveal(cm_close_ok_revoked);
                    assert(cm_close_ok_revoked(nodes@, slots@, *free_head, 0xFFFF_FFFFu32 as int));
                } else {
                    lemma_close_zombie_revoked(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                    reveal(cm_close_ok_revoked);
                    assert(cm_close_ok_revoked(nodes@, slots@, *free_head, 0xFFFF_FFFFu32 as int));
                }
            }
        ],
        [
            proof {
                assert(nodes@.len() <= 0xFFFF_FFFEusize);
                lemma_cascade_exit_revoked(nodes@, slots@, *free_head, up as int, ci as int);
            }
        ],
        [
            proof {
                let si = slot as int;
                assert(swapped_out(s0, slots@, si));
                if s0[si].cap == 0 {
                    assert(nodes@ == n0);
                    assert(*free_head == head0);
                    lemma_close_none_revoked(n0, s0, head0, nodes@, slots@, *free_head, si);
                }
                assert(cm_inv_revoked(nodes@, slots@, *free_head));
            }
        ],
        [],
        [],
        [],
        []
    );
    proof {
        if ok {
            assert(slots@.len() + 1 == s_start.len());
            assert(cm_inv_revoked(nodes@, slots@, *free_head));
            if forall|s: int| 0 <= s < slots@.len() && (#[trigger] slots@[s]).cap != 0 ==> {
                let k = (slots@[s].cap / 0x1_0000_0000u64) - 1;
                nodes@[k].state == 1u8
            } {
                lemma_revoked_restore(nodes@, slots@, *free_head);
            }
        } else {
            assert(nodes@ == n_start);
            assert(slots@ == s_start);
            assert(*free_head == h_start);
        }
    }
    ok
}

#[verifier::rlimit(60)]
fn verified_cap_model_release_pid(
    nodes: &mut Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: &mut u32,
    pid: u32,
) -> (closed: usize)
    requires
        cm_inv(old(nodes)@, old(slots)@, *old(free_head)),
        old(nodes).len() <= 0xFFFF_FFFEusize,
        forall|s: int| 0 <= s < old(slots)@.len() && (#[trigger] old(slots)@[s]).pid == pid ==>
            old(slots)@[s].cap == 0
            || (old(slots)@[s].cap / 0x1_0000_0000u64 >= 1
                && old(slots)@[s].cap / 0x1_0000_0000u64 <= old(nodes)@.len()),
    ensures
        cm_inv(nodes@, slots@, *free_head),
        nodes@.len() == old(nodes)@.len(),
        cm_parent_prefix(slots@, pid, slots@.len() as int) + closed as int
            == cm_parent_prefix(old(slots)@, pid, old(slots)@.len() as int),
        forall|s: int| 0 <= s < slots@.len() ==> (#[trigger] slots@[s]).pid != pid,
        closed as int == cm_parent_prefix(old(slots)@, pid, old(slots)@.len() as int),
{
    let ghost s_init = slots@;
    let ghost n_init = nodes@;
    let ghost mut slots_pre: Seq<CapShadowSlot> = Seq::empty();
    let closed = smros_cap_model_release_pid_body!(
        verus_exec_expr, nodes, slots, free_head, pid, g, bound, closed, found, smros_release_stop,
        [
            invariant
                g <= bound,
                bound == s_init.len(),
                !smros_release_stop ==> closed as int == g as int,
                smros_release_stop ==> cm_parent_prefix(slots@, pid, slots@.len() as int) == 0,
                nodes@.len() == n_init.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_inv(nodes@, slots@, *free_head),
                cm_parent_prefix(slots@, pid, slots@.len() as int) + closed as int
                    == cm_parent_prefix(s_init, pid, s_init.len() as int),
            decreases bound - g,
        ],
        [
            let ghost closed_before: int = closed as int;
            let ghost g_before: int = g as int;
            let ghost slots_at_iter = slots@;
            let ghost nodes_at_iter = nodes@;
            let ghost head_at_iter: u32 = *free_head;
            proof {
                assert(!smros_release_stop);
                assert(g < bound);
                assert(closed_before == g_before);
                assert(closed != usize::MAX);
                assert(cm_inv(nodes@, slots@, *free_head));
            }
        ],
        j,
        [
            invariant
                j <= slots.len(),
                slots@ == slots_at_iter,
                nodes@ == nodes_at_iter,
                *free_head == head_at_iter,
                match found {
                    None => forall|t: int| 0 <= t < j as int ==> (#[trigger] slots@[t]).pid != pid,
                    Some(idx0) => idx0 < j && slots@[idx0 as int].pid == pid,
                },
            decreases slots.len() - j,
        ],
        ci, k, up, idx,
        [
            proof { slots_pre = slots@; }
            let ghost n0 = nodes@;
            let ghost s0 = slots@;
            let ghost head0: u32 = *free_head;
            proof {
                assert(n0.len() <= 0xFFFF_FFFEusize);
                assert(idx < slots.len());
                assert(slots_pre == slots_at_iter);
                assert(cm_inv(nodes@, slots@, *free_head));
            }
        ],
        [
            invariant
                ci <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_close_ok(nodes@, slots@, *free_head, up as int),
                cm_cascade_fuel(nodes@, up as int, ci as int),
            decreases nodes.len() - ci,
        ],
        [
            let ghost pre_n = nodes@;
            let ghost pre_s = slots@;
            let ghost pre_h: u32 = *free_head;
            let ghost pre_up: int = up as int;
            let ghost pre_i: int = ci as int;
        ],
        [
            proof {
                if pre_up < 0 || pre_up >= pre_n.len()
                    || !pre_n[pre_up].present
                    || !(pre_n[pre_up].state == 2u8 || pre_n[pre_up].state == 3u8)
                    || pre_n[pre_up].slot_refs != 0
                    || pre_n[pre_up].children != 0
                {
                    assert(nodes@ == pre_n);
                    assert(slots@ == pre_s);
                    assert(*free_head == pre_h);
                    assert(up == 0xFFFF_FFFFu32);
                    lemma_cascade_stop(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                } else {
                    let p = pre_n[pre_up].parent;
                    assert(p as int != pre_up);
                    assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < pre_n.len() && j != pre_up ==> nodes@[j] == pre_n[j]));
                    if p != 0xFFFF_FFFFu32 {
                        assert(pre_n[pre_up].present);
                        assert(pre_n[pre_up].parent == p);
                        assert(0 <= (p as int) < pre_n.len());
                        lemma_child_count_hits(pre_n, p as int, pre_up, pre_n.len() as int);
                        assert(pre_n[p as int].children as int == cm_child_count(pre_n, p as int, pre_n.len() as int));
                        assert(pre_n[p as int].children > 0);
                        assert(nodes@[p as int].children == (pre_n[p as int].children - 1) as u32);
                        assert(nodes@[p as int].present == pre_n[p as int].present);
                        assert(nodes@[p as int].state == pre_n[p as int].state);
                        assert(nodes@[p as int].slot_refs == pre_n[p as int].slot_refs);
                        assert(nodes@[p as int].parent == pre_n[p as int].parent);
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(nodes@[p as int].rights == pre_n[p as int].rights);
                        assert(nodes@[p as int].gen == pre_n[p as int].gen);
                        assert(nodes@[p as int].retired == pre_n[p as int].retired);
                        assert(nodes@[p as int].next_free == pre_n[p as int].next_free);
                        assert(nodes@[p as int].koid == pre_n[p as int].koid);
                        assert(nodes@[p as int].object == pre_n[p as int].object);
                        assert(nodes@[p as int].otype == pre_n[p as int].otype);
                        assert(nodes@[p as int].owner == pre_n[p as int].owner);
                        assert(forall|j: int| 0 <= j < pre_n.len() && j != pre_up && j != p as int ==> nodes@[j] == pre_n[j]);
                    }
                    assert(pre_n.len() <= 0xFFFF_FFFEusize);
                    lemma_cascade_free(
                        pre_n, pre_s, pre_h, pre_up, pre_i, nodes@, slots@, *free_head, up as int, ci as int,
                    );
                }
            }
        ],
        [
            proof {
                let si = idx as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                assert(n0[ki].present && n0[ki].state == 1u8 && n0[ki].slot_refs == 1 && n0[ki].children == 0);
                assert(nodes@.len() == n0.len());
                assert(!nodes@[ki].present && nodes@[ki].state == 0);
                assert(nodes@[ki].slot_refs == 0 && nodes@[ki].children == 0);
                assert(n0[ki].parent as int != ki);
                assert(n0[ki].gen < 0xFFFF_FFFEu32 ==> nodes@[ki].gen == (n0[ki].gen + 1) as u32 && !nodes@[ki].retired && *free_head == ki as u32);
                assert(n0[ki].gen >= 0xFFFF_FFFEu32 ==> nodes@[ki].retired && *free_head == head0 && nodes@[ki].gen == n0[ki].gen);
                let p = n0[ki].parent;
                assert(p == 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki ==> nodes@[j] == n0[j]));
                if p != 0xFFFF_FFFFu32 {
                    lemma_child_count_hits(n0, p as int, ki, n0.len() as int);
                    assert(n0[p as int].children as int == cm_child_count(n0, p as int, n0.len() as int));
                    assert(n0[p as int].children > 0);
                    assert(0 <= (p as int) && (p as int) < n0.len());
                    assert(nodes@[p as int].present == n0[p as int].present);
                    assert(nodes@[p as int].state == n0[p as int].state);
                    assert(nodes@[p as int].slot_refs == n0[p as int].slot_refs);
                    assert(nodes@[p as int].next_free == n0[p as int].next_free);
                    assert(nodes@[p as int].retired == n0[p as int].retired);
                    assert(nodes@[p as int].parent == n0[p as int].parent);
                    assert(nodes@[p as int].depth == n0[p as int].depth);
                    assert(nodes@[p as int].rights == n0[p as int].rights);
                    assert(nodes@[p as int].gen == n0[p as int].gen);
                    assert(nodes@[p as int].koid == n0[p as int].koid);
                    assert(nodes@[p as int].object == n0[p as int].object);
                    assert(nodes@[p as int].otype == n0[p as int].otype);
                    assert(nodes@[p as int].owner == n0[p as int].owner);
                }
                assert(p != 0xFFFF_FFFFu32 ==> nodes@[p as int].children == (n0[p as int].children - 1) as u32);
                assert(p != 0xFFFF_FFFFu32 ==> (forall|j: int| 0 <= j < n0.len() && j != ki && j != p as int ==> nodes@[j] == n0[j]));
                lemma_close_free_leaf(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
            }
        ],
        [
            proof {
                let si = idx as int;
                let ki = k as int;
                assert(swapped_out(s0, slots@, si));
                assert(s0[si].cap == cm_id(ki, n0[ki].gen));
                if n0[ki].slot_refs > 1 {
                    lemma_close_decrement(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                } else {
                    lemma_close_zombie(n0, s0, head0, nodes@, slots@, *free_head, si, ki);
                }
            }
        ],
        [
            proof {
                assert(nodes@.len() <= 0xFFFF_FFFEusize);
                lemma_cascade_exit(nodes@, slots@, *free_head, up as int, ci as int);
            }
        ],
        [
            proof {
                let si = idx as int;
                assert(swapped_out(s0, slots@, si));
                if s0[si].cap == 0 {
                    assert(nodes@ == n0);
                    assert(*free_head == head0);
                    lemma_close_none(n0, s0, head0, nodes@, slots@, *free_head, si);
                }
                assert(cm_inv(nodes@, slots@, *free_head));
            }
        ],
        [
            proof {
                lemma_prefix_swapped(slots_pre, idx as int, pid);
                assert(slots_pre[idx as int].pid == pid);
                assert(swapped_out(slots_pre, slots@, idx as int));
                assert(slots_pre == slots_at_iter);
                assert(closed as int == closed_before + 1);
                assert(g as int == g_before + 1);
                assert(closed as int == g as int);
                let old_prefix = cm_parent_prefix(slots_pre, pid, slots_pre.len() as int);
                let new_prefix = cm_parent_prefix(slots@, pid, slots@.len() as int);
                assert(new_prefix == old_prefix - 1);
                assert(old_prefix + closed_before == cm_parent_prefix(s_init, pid, s_init.len() as int));
                assert(new_prefix + closed as int == old_prefix + closed_before);
                assert(!smros_release_stop);
            }
        ],
        [
            proof { assert(false); }
        ],
        [
            proof {
                assert(j == slots.len());
                assert(forall|t: int| 0 <= t < slots@.len() ==> (#[trigger] slots@[t]).pid != pid);
                lemma_prefix_zero(slots@, pid, slots@.len() as int);
                assert(cm_parent_prefix(slots@, pid, slots@.len() as int) == 0);
            }
        ],
        [
            proof {
                assert(idx < slots.len());
                assert(false);
            }
        ],
        [
            proof {
                let si = idx as int;
                assert(0 <= si < slots@.len());
                assert(slots@[si].cap != 0);
                assert(nodes@.len() <= 0xFFFF_FFFEint);
                lemma_close_slot_wellformed(nodes@, slots@, *free_head, si);
                let stag = slots@[si].cap / 0x1_0000_0000u64;
                assert(stag >= 1);
                assert((stag as int) <= nodes@.len());
                assert(stag <= nodes.len() as u64);
                assert(false);
            }
        ],
        [
            proof {
                let si = idx as int;
                assert(nodes@.len() <= 0xFFFF_FFFEint);
                lemma_close_slot_wellformed(nodes@, slots@, *free_head, si);
                let stag = slots@[si].cap / 0x1_0000_0000u64;
                assert(stag >= 1);
                assert((stag as int) - 1 < nodes@.len());
                assert(k < nodes.len());
                assert(false);
            }
        ],
        [
            proof {
                let si = idx as int;
                let ki = k as int;
                assert(nodes@.len() <= 0xFFFF_FFFEint);
                lemma_close_slot_wellformed(nodes@, slots@, *free_head, si);
                assert(nodes@[ki].present);
                assert(nodes@[ki].gen as u64 == slots@[si].cap % 0x1_0000_0000u64);
                assert(nodes@[ki].slot_refs > 0);
                assert(false);
            }
        ],
        [
            proof {
                assert(g >= bound || smros_release_stop);
                let prefix = cm_parent_prefix(slots@, pid, slots@.len() as int);
                let orig = cm_parent_prefix(s_init, pid, s_init.len() as int);
                assert(prefix + closed as int == orig);
                if smros_release_stop {
                    assert(prefix == 0);
                    assert(closed as int == orig);
                } else {
                    assert(g >= bound);
                    assert(closed as int == g as int);
                    assert(g <= bound);
                    assert(g == bound);
                    assert(bound as int == s_init.len() as int);
                    assert(closed as int == s_init.len() as int);
                    lemma_prefix_at_most(s_init, pid, s_init.len() as int);
                    lemma_prefix_nonneg(slots@, pid, slots@.len() as int);
                    assert(orig <= s_init.len() as int);
                    assert(prefix + s_init.len() as int == orig);
                    assert(prefix == 0);
                    assert(closed as int == orig);
                }
                lemma_prefix_zero_means_none(slots@, pid, slots@.len() as int);
                assert(forall|t: int| 0 <= t < slots@.len() ==> (#[trigger] slots@[t]).pid != pid);
                assert(closed as int == orig);
                assert(cm_inv(nodes@, slots@, *free_head));
            }
        ]
    );
    proof {
        let orig = cm_parent_prefix(s_init, pid, s_init.len() as int);
        assert(cm_parent_prefix(slots@, pid, slots@.len() as int) + closed as int == orig);
        assert(cm_inv(nodes@, slots@, *free_head));
        assert(forall|s: int| 0 <= s < slots@.len() ==> (#[trigger] slots@[s]).pid != pid);
        assert(closed as int == orig);
        let _ = n_init;
    }
    closed
}

// α(nodes, handle rows) is the shadow the model operations see.
// Rows are the real (pid, handle, cap) image of every process handle table.

pub open spec fn alpha_slot(nodes: Seq<CapModelNode>, row: CapHandleRow) -> CapShadowSlot {
    let cap = row.cap;
    let tag = cap / 0x1_0000_0000u64;
    let in_node = cap != 0 && tag >= 1 && tag <= nodes.len() as u64;
    let k = if in_node { (tag - 1) as int } else { 0 };
    CapShadowSlot {
        pid: row.pid,
        handle: row.handle,
        cap: cap,
        koid: if in_node { nodes[k].koid } else { row.koid },
        object: if in_node { nodes[k].object } else { row.object },
        otype: if in_node { nodes[k].otype } else { row.otype },
        rights: if in_node { nodes[k].rights } else { row.rights },
    }
}

pub open spec fn alpha_prefix(nodes: Seq<CapModelNode>, rows: Seq<CapHandleRow>, hi: int) -> Seq<CapShadowSlot>
    decreases hi
{
    if hi <= 0 {
        Seq::empty()
    } else {
        alpha_prefix(nodes, rows, hi - 1).push(alpha_slot(nodes, rows[hi - 1]))
    }
}

pub open spec fn alpha_slots(nodes: Seq<CapModelNode>, rows: Seq<CapHandleRow>) -> Seq<CapShadowSlot> {
    alpha_prefix(nodes, rows, rows.len() as int)
}

pub open spec fn same_inv_fields(a: CapModelNode, b: CapModelNode) -> bool {
    &&& a.present == b.present
    &&& a.gen == b.gen
    &&& a.retired == b.retired
    &&& a.state == b.state
    &&& a.koid == b.koid
    &&& a.object == b.object
    &&& a.otype == b.otype
    &&& a.rights == b.rights
    &&& a.owner == b.owner
    &&& a.parent == b.parent
    &&& a.children == b.children
    &&& a.slot_refs == b.slot_refs
    &&& a.depth == b.depth
    &&& a.next_free == b.next_free
}

pub open spec fn row_of_slot(slot: CapShadowSlot) -> CapHandleRow {
    CapHandleRow {
        pid: slot.pid,
        handle: slot.handle,
        cap: slot.cap,
        koid: slot.koid,
        object: slot.object,
        otype: slot.otype,
        rights: slot.rights,
    }
}

pub open spec fn rows_of_slots(slots: Seq<CapShadowSlot>) -> Seq<CapHandleRow> {
    Seq::new(slots.len(), |t: int| row_of_slot(slots[t]))
}

proof fn lemma_alpha_slot_of_row(nodes: Seq<CapModelNode>, slot: CapShadowSlot)
    requires
        slot.cap == 0
            || ({
                let tag = slot.cap / 0x1_0000_0000u64;
                let k = tag - 1;
                tag >= 1 && k < nodes.len() && nodes[k as int].koid == slot.koid
                    && nodes[k as int].object == slot.object && nodes[k as int].otype == slot.otype
                    && nodes[k as int].rights == slot.rights
            }),
    ensures
        alpha_slot(nodes, row_of_slot(slot)) == slot,
{
    let row = row_of_slot(slot);
    assert(row.pid == slot.pid && row.handle == slot.handle && row.cap == slot.cap);
    assert(row.koid == slot.koid && row.object == slot.object && row.otype == slot.otype && row.rights == slot.rights);
    let built = alpha_slot(nodes, row);
    if slot.cap == 0 {
        assert(built == slot);
    } else {
        let tag = slot.cap / 0x1_0000_0000u64;
        let k = (tag - 1) as int;
        assert(nodes[k].koid == slot.koid);
        assert(built.koid == nodes[k].koid);
        assert(built == slot);
    }
}

proof fn lemma_alpha_prefix_of_rows(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    hi: int,
)
    requires
        0 <= hi <= slots.len(),
        forall|s: int| 0 <= s < hi ==> {
            let slot = #[trigger] slots[s];
            slot.cap == 0
                || ({
                    let tag = slot.cap / 0x1_0000_0000u64;
                    let k = tag - 1;
                    tag >= 1 && k < nodes.len() && nodes[k as int].koid == slot.koid
                        && nodes[k as int].object == slot.object && nodes[k as int].otype == slot.otype
                        && nodes[k as int].rights == slot.rights
                })
        },
    ensures
        alpha_prefix(nodes, rows_of_slots(slots), hi) == slots.subrange(0, hi),
    decreases hi,
{
    if hi > 0 {
        lemma_alpha_prefix_of_rows(nodes, slots, hi - 1);
        lemma_alpha_slot_of_row(nodes, slots[hi - 1]);
        assert(rows_of_slots(slots)[hi - 1] == row_of_slot(slots[hi - 1]));
    }
}

proof fn lemma_same_inv_fields_preserve_alpha_slot(a: Seq<CapModelNode>, b: Seq<CapModelNode>, row: CapHandleRow)
    requires
        a.len() == b.len(),
        forall|i: int| 0 <= i < a.len() ==> same_inv_fields(#[trigger] a[i], b[i]),
    ensures
        alpha_slot(a, row) == alpha_slot(b, row),
{
    let tag = row.cap / 0x1_0000_0000u64;
    if row.cap != 0 && tag >= 1 && tag <= a.len() as u64 {
        let k = (tag - 1) as int;
        assert(same_inv_fields(a[k], b[k]));
    }
}

proof fn lemma_same_inv_fields_preserve_alpha_prefix(
    a: Seq<CapModelNode>,
    b: Seq<CapModelNode>,
    rows: Seq<CapHandleRow>,
    hi: int,
)
    requires
        a.len() == b.len(),
        forall|i: int| 0 <= i < a.len() ==> same_inv_fields(#[trigger] a[i], b[i]),
        0 <= hi <= rows.len(),
    ensures
        alpha_prefix(a, rows, hi) == alpha_prefix(b, rows, hi),
    decreases hi,
{
    if hi > 0 {
        lemma_same_inv_fields_preserve_alpha_prefix(a, b, rows, hi - 1);
        lemma_same_inv_fields_preserve_alpha_slot(a, b, rows[hi - 1]);
    }
}

proof fn lemma_same_inv_fields_preserve_alpha(
    a: Seq<CapModelNode>,
    b: Seq<CapModelNode>,
    rows: Seq<CapHandleRow>,
)
    requires
        a.len() == b.len(),
        forall|i: int| 0 <= i < a.len() ==> same_inv_fields(#[trigger] a[i], b[i]),
    ensures
        alpha_slots(a, rows) == alpha_slots(b, rows),
{
    lemma_same_inv_fields_preserve_alpha_prefix(a, b, rows, rows.len() as int);
}

proof fn lemma_alpha_prefix_pid_handle(
    nodes: Seq<CapModelNode>,
    rows: Seq<CapHandleRow>,
    hi: int,
)
    requires
        0 <= hi <= rows.len(),
    ensures
        alpha_prefix(nodes, rows, hi).len() == hi,
        forall|s: int| 0 <= s < hi ==> {
            &&& (#[trigger] alpha_prefix(nodes, rows, hi)[s]).pid == rows[s].pid
            &&& alpha_prefix(nodes, rows, hi)[s].handle == rows[s].handle
        },
    decreases hi,
{
    if hi > 0 {
        lemma_alpha_prefix_pid_handle(nodes, rows, hi - 1);
    }
}

proof fn lemma_alpha_after_writeback(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>)
    requires
        cm_shadow(nodes, slots),
    ensures
        alpha_slots(nodes, rows_of_slots(slots)) == slots,
{
    assert forall|s: int| 0 <= s < slots.len() implies {
        let slot = #[trigger] slots[s];
        slot.cap == 0
            || ({
                let tag = slot.cap / 0x1_0000_0000u64;
                let k = tag - 1;
                tag >= 1 && k < nodes.len() && nodes[k as int].koid == slot.koid
                    && nodes[k as int].object == slot.object && nodes[k as int].otype == slot.otype
                    && nodes[k as int].rights == slot.rights
            })
    } by {
        if slots[s].cap != 0 {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(nodes[k as int]));
        }
    };
    lemma_alpha_prefix_of_rows(nodes, slots, slots.len() as int);
}

fn finish_arena_op(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    slots: &Vec<CapShadowSlot>,
    free_head: u32,
    Ghost(nodes1): Ghost<Seq<CapModelNode>>,
    Ghost(slots1): Ghost<Seq<CapShadowSlot>>,
) -> (ok: bool)
    requires
        old(nodes)@ == nodes1,
        slots@ == slots1,
        cm_inv(nodes1, slots1, free_head),
        nodes1.len() <= 0xFFFF_FFFEint,
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), free_head),
        ok ==> alpha_slots(nodes@, rows@) == slots1,
        !ok ==> nodes@ == nodes1,
{
    let ghost nodes1 = nodes1;
    let ghost slots1 = slots1;
    let wrote = verified_cap_alpha_writeback_exec(rows, slots);
    if !wrote {
        proof {
            assert(nodes@ == nodes1);
        }
        return false;
    }
    proof {
        assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
        assert(rows@.len() == slots@.len());
        assert(rows@ =~= rows_of_slots(slots@));
        lemma_alpha_after_writeback(nodes@, slots@);
        assert(alpha_slots(nodes@, rows@) == slots@);
        assert(nodes@.len() == nodes1.len());
        assert(nodes1.len() <= 0xFFFF_FFFEint);
        assert(nodes@.len() <= 0xFFFF_FFFEint);
    }
    let ghost rows_wb = rows@;
    verified_cap_rebuild_links_preserves_inv(nodes, slots, free_head);
    proof {
        assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], nodes1[t]));
        lemma_same_inv_fields_preserve_alpha(nodes1, nodes@, rows_wb);
        assert(rows@ == rows_wb);
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert(cm_inv(nodes@, slots@, free_head));
        assert(slots@ == slots1);
        assert(cm_inv(nodes@, alpha_slots(nodes@, rows@), free_head));
    }
    true
}

fn copy_cap_nodes(nodes: &Vec<CapModelNode>) -> (saved: Vec<CapModelNode>)
    ensures
        saved@ == nodes@,
{
    let mut saved: Vec<CapModelNode> = Vec::new();
    let mut index: usize = 0;
    while index < nodes.len()
        invariant
            index <= nodes.len(),
            saved@.len() == index as int,
            forall|t: int| 0 <= t < index as int ==> #[trigger] saved@[t] == nodes@[t],
        decreases nodes.len() - index,
    {
        saved.push(nodes[index]);
        index = index + 1;
    }
    saved
}

fn restore_cap_nodes(nodes: &mut Vec<CapModelNode>, saved: &Vec<CapModelNode>)
    ensures
        nodes@ == saved@,
{
    nodes.clear();
    let mut index: usize = 0;
    while index < saved.len()
        invariant
            index <= saved.len(),
            nodes@.len() == index as int,
            forall|t: int| 0 <= t < index as int ==> #[trigger] nodes@[t] == saved@[t],
        decreases saved.len() - index,
    {
        nodes.push(saved[index]);
        index = index + 1;
    }
}

fn verified_cap_arena_op_mint(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    limit: usize,
    pid: u32,
    handle: u32,
    koid: u64,
    object: u32,
    otype: u8,
    rights: u32,
) -> (ok: bool)
    requires
        old(nodes).len() < 0xFFFF_FFFEusize,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
        forall|s: int| 0 <= s < old(rows)@.len() ==> (#[trigger] old(rows)@[s]).pid != pid
            || old(rows)@[s].handle != handle,
    ensures
        // Project, model, and writeback failure all leave nodes, rows, and
        // free_head unchanged. Writeback reserves before truncate, and a
        // failed writeback restores the pre-model node snapshot.
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        ok ==> alpha_slots(nodes@, rows@).len() == old(rows)@.len() + 1,
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost rows0 = rows@;
    let ghost nodes0 = nodes@;
    let ghost head0: u32 = *free_head;
    let ghost nnodes = nodes@;
    let ghost nrows = rows@;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let admitted = smros_cap_arena_project_then!(
        verus_exec_expr, nodes, rows, slots, i, failed, [
            invariant
                i <= rows.len(),
                nodes@ == nnodes,
                rows@ == nrows,
                !failed ==> slots@ == alpha_prefix(nodes@, rows@, i as int),
            decreases (rows.len() - i) * 2 + (if failed { 0int } else { 1int }),
        ], [
            let ghost slots_before = slots@;
            let ghost i_before: int = i as int;
            proof {
                assert(!failed);
                assert(slots_before == alpha_prefix(nodes@, rows@, i_before));
            }
        ], [
            proof {
                assert(i as int == i_before + 1);
                assert(0 <= i_before < rows@.len());
                assert(slots@.drop_last() == slots_before);
                assert(slots@ == slots_before.push(slots@.last()));
                assert(slots@.last() == alpha_slot(nodes@, rows@[i_before]));
                assert(alpha_prefix(nodes@, rows@, i as int)
                    == alpha_prefix(nodes@, rows@, i_before).push(alpha_slot(nodes@, rows@[i_before])));
                assert(slots@ == alpha_prefix(nodes@, rows@, i as int));
            }
        ], [
            proof {
                assert(i as int >= rows@.len() || failed);
                if !failed {
                    assert(i as int <= rows@.len());
                    assert(i as int == rows@.len());
                    assert(slots@ == alpha_prefix(nodes@, rows@, rows@.len() as int));
                    assert(slots@ == alpha_slots(nodes@, rows@));
                }
            }
        ], [{
            proof {
                assert(slots@ == alpha_slots(nodes@, rows@));
                assert(cm_inv(nodes@, slots@, *free_head));
                lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
                assert forall|s: int| 0 <= s < slots@.len() implies (#[trigger] slots@[s]).pid != pid
                    || slots@[s].handle != handle by {
                    assert(slots@[s].pid == rows@[s].pid);
                    assert(slots@[s].handle == rows@[s].handle);
                };
            }
            verified_cap_model_mint(
                nodes, &mut slots, free_head, limit, pid, handle, koid, object, otype, rights,
            )
        }]
    );
    if !admitted {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    proof {
        assert(nodes1.len() == nodes0.len() || nodes1.len() == nodes0.len() + 1);
        assert(nodes0.len() < 0xFFFF_FFFEusize);
        assert(nodes1.len() <= 0xFFFF_FFFEint);
    }
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == saved@);
            assert(saved@ == nodes0);
            assert(*free_head == head0);
            assert(rows@ == rows0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert(slots1.len() == rows0.len() + 1);
        assert(alpha_slots(nodes@, rows@).len() == slots1.len());
    }
    true
}

fn verified_cap_arena_op_derive(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    limit: usize,
    parent_slot: usize,
    pid: u32,
    handle: u32,
    rights: u32,
) -> (ok: bool)
    requires
        old(nodes).len() < 0xFFFF_FFFEusize,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
        parent_slot < old(rows)@.len(),
        forall|s: int| 0 <= s < old(rows)@.len() ==> (#[trigger] old(rows)@[s]).pid != pid
            || old(rows)@[s].handle != handle,
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        ok ==> alpha_slots(nodes@, rows@).len() == old(rows)@.len() + 1,
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost rows0 = rows@;
    let ghost nodes0 = nodes@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
        assert(parent_slot < slots@.len());
        assert forall|s: int| 0 <= s < slots@.len() implies (#[trigger] slots@[s]).pid != pid
            || slots@[s].handle != handle by {
            assert(slots@[s].pid == rows@[s].pid && slots@[s].handle == rows@[s].handle);
        };
    }
    let admitted = verified_cap_model_derive(
        nodes, &mut slots, free_head, limit, parent_slot, pid, handle, rights,
    );
    if !admitted {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    proof {
        assert(nodes1.len() == nodes0.len() || nodes1.len() == nodes0.len() + 1);
        assert(nodes1.len() <= 0xFFFF_FFFEint);
    }
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
                assert(rows@ == rows0);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert(slots1.len() == rows0.len() + 1);
    }
    true
}

fn verified_cap_arena_op_transfer(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    slot: usize,
    src: u32,
    dest: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
        slot < old(rows)@.len(),
        forall|s: int| 0 <= s < old(rows)@.len() && s != slot as int ==>
            (#[trigger] old(rows)@[s]).pid != dest || old(rows)@[s].handle != old(rows)@[slot as int].handle,
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        ok ==> alpha_slots(nodes@, rows@)[slot as int].pid == dest,
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost rows0 = rows@;
    let ghost nodes0 = nodes@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
        assert(slot < slots@.len());
        assert forall|s: int| 0 <= s < slots@.len() && s != slot as int implies
            (#[trigger] slots@[s]).pid != dest || slots@[s].handle != slots@[slot as int].handle by {
            assert(slots@[s].pid == rows@[s].pid && slots@[s].handle == rows@[s].handle);
            assert(slots@[slot as int].handle == rows@[slot as int].handle);
        };
    }
    let admitted = verified_cap_model_transfer(nodes, &mut slots, *free_head, slot, src, dest);
    if !admitted {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert(slots1[slot as int].pid == dest);
    }
    true
}

fn verified_cap_arena_op_fork(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    parent_pid: u32,
    child_pid: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost rows0 = rows@;
    let ghost nodes0 = nodes@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        assert(cm_inv(nodes@, slots@, *free_head));
        assert(nodes@.len() <= 0xFFFF_FFFEint);
    }
    let admitted = verified_cap_model_fork_global(nodes, &mut slots, *free_head, parent_pid, child_pid);
    if !admitted {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
    }
    true
}

fn verified_cap_arena_op_close(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    slot: usize,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost nodes0 = nodes@;
    let ghost rows0 = rows@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        assert(nodes@.len() <= 0xFFFF_FFFEusize);
    }
    let admitted = verified_cap_model_close(nodes, &mut slots, free_head, slot);
    if !admitted {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    proof {
        assert(nodes1.len() == nodes0.len());
        assert(nodes0.len() <= 0xFFFF_FFFEint);
    }
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
                assert(rows@ == rows0);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    true
}

fn verified_cap_arena_op_release(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    pid: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        ok ==> forall|s: int| 0 <= s < alpha_slots(nodes@, rows@).len() ==>
            (#[trigger] alpha_slots(nodes@, rows@)[s]).pid != pid,
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost nodes0 = nodes@;
    let ghost rows0 = rows@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
        assert forall|s: int| 0 <= s < slots@.len() && (#[trigger] slots@[s]).pid == pid implies
            slots@[s].cap == 0
            || (slots@[s].cap / 0x1_0000_0000u64 >= 1
                && slots@[s].cap / 0x1_0000_0000u64 <= nodes@.len()) by {
            assert(cm_i3(nodes@, slots@));
        };
    }
    let _closed = verified_cap_model_release_pid(nodes, &mut slots, free_head, pid);
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    proof {
        assert(nodes1.len() == nodes0.len());
        assert(nodes0.len() <= 0xFFFF_FFFEint);
    }
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert forall|s: int| 0 <= s < slots1.len() implies (#[trigger] slots1[s]).pid != pid by {};
    }
    true
}

// `recompute_used` writes only `CapArena::used`. `cm_inv` does not read it.
// `revoke` marks nodes revoked while handle rows still name them, so
// `cm_shadow` is false until close. `free_node`, `cascade`, and
// `reclaim_revoked` are the arena form of the proved close free and ancestor
// walk. Their sibling edits touch only link fields, which `same_inv_fields`
// and `cm_inv` ignore.

proof fn lemma_same_inv_fields_preserve_cm_inv(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
)
    requires
        cm_inv(oldn, slots, head),
        oldn.len() == newn.len(),
        forall|i: int| 0 <= i < oldn.len() ==> same_inv_fields(#[trigger] newn[i], oldn[i]),
    ensures
        cm_inv(newn, slots, head),
{
    assert forall|i: int| 0 <= i < oldn.len() implies
        newn[i].present == oldn[i].present && newn[i].parent == oldn[i].parent
        && newn[i].rights == oldn[i].rights && newn[i].depth == oldn[i].depth
        && newn[i].state == oldn[i].state && newn[i].gen == oldn[i].gen
        && newn[i].slot_refs == oldn[i].slot_refs && newn[i].children == oldn[i].children
        && newn[i].next_free == oldn[i].next_free && newn[i].retired == oldn[i].retired
        && newn[i].koid == oldn[i].koid && newn[i].object == oldn[i].object
        && newn[i].otype == oldn[i].otype && newn[i].owner == oldn[i].owner by {
        assert(same_inv_fields(newn[i], oldn[i]));
    };
    assert(cm_i1(newn)) by {
        assert forall|i: int| 0 <= i < newn.len() && (#[trigger] newn[i]).present && newn[i].parent != 0xFFFF_FFFFu32 implies
            newn[i].parent < newn.len() && newn[newn[i].parent as int].present
            && (newn[i].rights & !newn[newn[i].parent as int].rights) == 0 by {
            let p = newn[i].parent as int;
            assert(oldn[i].present && oldn[i].parent != 0xFFFF_FFFFu32);
            assert(oldn[i].parent == newn[i].parent);
            assert(oldn[p].present);
            assert(oldn[p].rights == newn[p].rights);
        };
    };
    assert(cm_i2(newn)) by {
        assert forall|i: int| 0 <= i < newn.len() && (#[trigger] newn[i]).present implies
            if newn[i].parent == 0xFFFF_FFFFu32 {
                newn[i].depth == 0
            } else {
                newn[i].parent < newn.len()
                && newn[newn[i].parent as int].present
                && newn[i].depth as int == newn[newn[i].parent as int].depth as int + 1
            } by {
            if newn[i].parent == 0xFFFF_FFFFu32 {
                assert(oldn[i].depth == 0);
            } else {
                let p = newn[i].parent as int;
                assert(oldn[p].present);
                assert(oldn[p].depth == newn[p].depth);
            }
        };
    };
    assert(cm_shadow(newn, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < newn.len()
            &&& cm_live(newn[k])
            &&& newn[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& newn[k].koid == slots[s].koid
            &&& newn[k].object == slots[s].object
            &&& newn[k].otype == slots[s].otype
            &&& newn[k].rights == slots[s].rights
            &&& newn[k].owner == slots[s].pid
        } by {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(oldn[k]));
            assert(oldn[k].present == newn[k].present);
            assert(oldn[k].state == newn[k].state);
            assert(oldn[k].gen == newn[k].gen);
            assert(oldn[k].koid == newn[k].koid);
            assert(oldn[k].owner == newn[k].owner);
            assert(oldn[k].rights == newn[k].rights);
            assert(oldn[k].object == newn[k].object);
            assert(oldn[k].otype == newn[k].otype);
        };
    };
    assert(cm_i3(newn, slots)) by {
        assert forall|p: int| 0 <= p < newn.len() implies
            cm_child_count(newn, p, newn.len() as int) == cm_child_count(oldn, p, oldn.len() as int) by {
            lemma_cm_child_count_same(newn, oldn, p, oldn.len() as int);
        };
        assert forall|i: int| 0 <= i < newn.len() && (#[trigger] newn[i]).present implies {
            &&& newn[i].state == 1u8 || newn[i].state == 2u8 || newn[i].state == 3u8
            &&& newn[i].state == 1u8 ==> newn[i].slot_refs > 0
            &&& newn[i].state == 3u8 ==> (newn[i].slot_refs == 0 && newn[i].children > 0)
            &&& newn[i].state == 2u8 ==> (newn[i].slot_refs > 0 || newn[i].children > 0)
            &&& newn[i].slot_refs as int == cm_refs(slots, cm_id(i, newn[i].gen), slots.len() as int)
            &&& newn[i].children as int == cm_child_count(newn, i, newn.len() as int)
        } by {
            assert(oldn[i].gen == newn[i].gen);
            assert(oldn[i].slot_refs == newn[i].slot_refs);
            assert(oldn[i].children == newn[i].children);
            assert(oldn[i].state == newn[i].state);
            assert(cm_refs(slots, cm_id(i, oldn[i].gen), slots.len() as int)
                == cm_refs(slots, cm_id(i, newn[i].gen), slots.len() as int));
        };
        assert forall|i: int| 0 <= i < newn.len() && !(#[trigger] newn[i]).present implies
            newn.len() <= 0xFFFF_FFFEusize
            && cm_refs(slots, cm_id(i, newn[i].gen), slots.len() as int) == 0
            && cm_child_count(newn, i, newn.len() as int) == 0 by {
            assert(!oldn[i].present);
            assert(oldn[i].gen == newn[i].gen);
        };
    };
    let fuel = (oldn.len() as int) + 1;
    assert forall|j: int| 0 <= j < oldn.len() implies
        oldn[j].next_free == newn[j].next_free && oldn[j].present == newn[j].present
        && oldn[j].retired == newn[j].retired && oldn[j].state == newn[j].state by {};
    lemma_cm_free_has_not_negative(oldn, head, fuel);
    lemma_cm_free_chain_transfer_fuel(oldn, newn, head, -1, fuel, Set::<int>::empty());
    assert(cm_free_ok(newn, head)) by {
        assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).present implies
            newn[t].next_free == 0xFFFF_FFFFu32 && !newn[t].retired by {
            assert(oldn[t].present);
        };
        assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).retired implies
            !newn[t].present && newn[t].state == 0u8 && newn[t].next_free == 0xFFFF_FFFFu32 by {
            assert(oldn[t].retired);
        };
        assert forall|t: int|
            0 <= t < newn.len() && !newn[t].present && !newn[t].retired && newn[t].state == 0u8 implies
            cm_free_has(newn, head, t, fuel) by {
            assert(!oldn[t].present && !oldn[t].retired && oldn[t].state == 0u8);
            assert(cm_free_has(oldn, head, t, fuel));
            lemma_cm_free_has_transfer(oldn, newn, head, t, -1, fuel);
        };
    };
}

fn set_slot_handle(slots: &mut Vec<CapShadowSlot>, slot: usize, handle: u32)
    requires
        slot < old(slots).len(),
    ensures
        slots@.len() == old(slots)@.len(),
        slots@[slot as int].handle == handle,
        slots@[slot as int].pid == old(slots)@[slot as int].pid,
        slots@[slot as int].cap == old(slots)@[slot as int].cap,
        slots@[slot as int].koid == old(slots)@[slot as int].koid,
        slots@[slot as int].object == old(slots)@[slot as int].object,
        slots@[slot as int].otype == old(slots)@[slot as int].otype,
        slots@[slot as int].rights == old(slots)@[slot as int].rights,
        forall|s: int| 0 <= s < slots@.len() && s != slot as int ==> #[trigger] slots@[s] == old(slots)@[s],
{
    let mut row = slots[slot];
    row.handle = handle;
    let _prev = slots.set(slot, row);
}

fn verified_cap_arena_op_retarget(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    slot: usize,
    new_pid: u32,
    new_handle: u32,
    bridge: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
        slot < old(rows)@.len(),
        forall|s: int| 0 <= s < old(rows)@.len() && s != slot as int ==>
            (#[trigger] old(rows)@[s]).pid != old(rows)@[slot as int].pid
            || old(rows)@[s].handle != bridge,
        forall|s: int| 0 <= s < old(rows)@.len() && s != slot as int ==>
            (#[trigger] old(rows)@[s]).pid != new_pid || old(rows)@[s].handle != bridge,
        forall|s: int| 0 <= s < old(rows)@.len() && s != slot as int ==>
            (#[trigger] old(rows)@[s]).pid != new_pid || old(rows)@[s].handle != new_handle,
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        ok ==> alpha_slots(nodes@, rows@)[slot as int].pid == new_pid,
        ok ==> alpha_slots(nodes@, rows@)[slot as int].handle == new_handle,
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost rows0 = rows@;
    let ghost nodes0 = nodes@;
    let ghost head0: u32 = *free_head;
    let saved = copy_cap_nodes(nodes);
    let saved_head: u32 = *free_head;
    let mut slots: Vec<CapShadowSlot> = Vec::new();
    let projected = verified_cap_alpha_project_exec(nodes, rows, &mut slots);
    if !projected {
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(slots@ == alpha_slots(nodes@, rows@));
        lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
        assert(slot < slots@.len());
        assert forall|s: int| 0 <= s < slots@.len() && s != slot as int implies
            (#[trigger] slots@[s]).pid != slots@[slot as int].pid || slots@[s].handle != bridge by {
            assert(slots@[s].pid == rows@[s].pid && slots@[s].handle == rows@[s].handle);
            assert(slots@[slot as int].pid == rows@[slot as int].pid);
        };
        assert forall|s: int| 0 <= s < slots@.len() && s != slot as int implies
            (#[trigger] slots@[s]).pid != new_pid || slots@[s].handle != bridge by {
            assert(slots@[s].pid == rows@[s].pid && slots@[s].handle == rows@[s].handle);
        };
        assert forall|s: int| 0 <= s < slots@.len() && s != slot as int implies
            (#[trigger] slots@[s]).pid != new_pid || slots@[s].handle != new_handle by {
            assert(slots@[s].pid == rows@[s].pid && slots@[s].handle == rows@[s].handle);
        };
    }
    let old_pid = slots[slot].pid;
    let ghost before_rename = slots@;
    set_slot_handle(&mut slots, slot, bridge);
    proof {
        assert forall|s: int| 0 <= s < before_rename.len() && s != slot as int implies
            before_rename[s].pid != before_rename[slot as int].pid
            || before_rename[s].handle != bridge by {};
        lemma_rename_handle_keeps_shadow(nodes@, before_rename, slots@, slot as int, bridge);
        assert forall|j: int| 0 <= j < slots@.len() implies slots@[j].cap == before_rename[j].cap by {
            if j == slot as int {
                assert(slots@[j].cap == before_rename[j].cap);
            } else {
                assert(slots@[j] == before_rename[j]);
            }
        };
        assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
            nodes@[i].slot_refs as int == cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) by {
            lemma_cm_refs_same(slots@, before_rename, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert forall|i: int| 0 <= i < nodes@.len() && !(#[trigger] nodes@[i]).present implies
            cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) == 0 by {
            lemma_cm_refs_same(slots@, before_rename, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert(cm_i3(nodes@, slots@));
        assert(cm_inv(nodes@, slots@, *free_head));
        assert forall|s: int| 0 <= s < slots@.len() && s != slot as int implies
            (#[trigger] slots@[s]).pid != new_pid || slots@[s].handle != slots@[slot as int].handle by {
            assert(slots@[s].handle != new_handle || slots@[s].pid != new_pid);
        };
    }
    let admitted = verified_cap_model_transfer(nodes, &mut slots, *free_head, slot, old_pid, new_pid);
    if !admitted {
        proof {
            assert(nodes@ == nodes0);
            assert(rows@ == rows0);
            assert(*free_head == head0);
        }
        return false;
    }
    let ghost after_move = slots@;
    set_slot_handle(&mut slots, slot, new_handle);
    proof {
        assert forall|s: int| 0 <= s < after_move.len() && s != slot as int implies
            after_move[s].pid != after_move[slot as int].pid || after_move[s].handle != new_handle by {
            assert(after_move[slot as int].pid == new_pid);
            assert(after_move[s].handle != new_handle || after_move[s].pid != new_pid);
        };
        lemma_rename_handle_keeps_shadow(nodes@, after_move, slots@, slot as int, new_handle);
        assert forall|j: int| 0 <= j < slots@.len() implies slots@[j].cap == after_move[j].cap by {
            if j == slot as int {
                assert(slots@[j].cap == after_move[j].cap);
            } else {
                assert(slots@[j] == after_move[j]);
            }
        };
        assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
            nodes@[i].slot_refs as int == cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) by {
            lemma_cm_refs_same(slots@, after_move, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert forall|i: int| 0 <= i < nodes@.len() && !(#[trigger] nodes@[i]).present implies
            cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) == 0 by {
            lemma_cm_refs_same(slots@, after_move, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert(cm_i3(nodes@, slots@));
        assert(cm_inv(nodes@, slots@, *free_head));
    }
    let ghost nodes1 = nodes@;
    let ghost slots1 = slots@;
    let wrote = smros_cap_arena_writeback_then_rebuild!(
        verus_exec_expr, nodes, rows, slots, p, wb_failed, [
            let ghost rows0_wb = rows@;
        ], [
            let ghost pad_base: int = rows@.len() as int;
            proof {
                if rows0_wb.len() > slots@.len() {
                    assert(rows@.len() == slots@.len());
                } else {
                    assert(rows@.subrange(0, rows@.len() as int) == rows0_wb.subrange(0, rows@.len() as int));
                    assert(rows@.len() == rows0_wb.len());
                    assert(rows@.len() <= slots@.len());
                }
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
            }
        ], [
            invariant
                rows@.len() <= slots@.len(),
                pad_base >= 0,
                p as int == (rows@.len() as int) - pad_base,
                pad_base <= rows@.len() as int,
            decreases slots.len() - rows.len(),
        ], [
            proof {
                assert(rows@.len() <= slots@.len());
                assert(pad_base >= 0);
                assert((p as int) == (rows@.len() as int) - 1 - pad_base);
                assert((rows@.len() as int) - 1 - pad_base < slots@.len());
                assert((p as int) < slots@.len());
                assert(slots@.len() <= usize::MAX as int);
                assert((p as int) < usize::MAX as int);
                assert(p < usize::MAX);
            }
        ], wi, [
            invariant
                wi <= slots.len(),
                rows@.len() == slots@.len(),
                forall|t: int| 0 <= t < wi as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
            decreases slots.len() - wi,
        ], [
            let ghost rows_before = rows@;
            let ghost i_before: int = wi as int;
            proof {
                assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
            }
        ], [
            proof {
                assert(wi as int == i_before + 1);
                assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
                assert forall|t: int| 0 <= t < wi as int implies rows@[t] == row_of_slot(slots@[t]) by {
                    if t < i_before {
                        assert(rows@[t] == rows_before[t]);
                    } else {
                        assert(t == i_before);
                        assert(rows@[t] == row_of_slot(slots@[t]));
                    }
                };
            }
        ], [
            proof {
                assert(wi as int >= slots@.len());
                assert(wi as int <= slots@.len());
                assert(rows@.len() == slots@.len());
                assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
            }
        ], ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < ri as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32,
                forall|t: int| ri as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
                nodes@.len() <= 0xFFFF_FFFEint,
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost ri_before: int = ri as int;
            proof {
                assert forall|t: int| 0 <= t < ri_before implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| ri_before <= t < before.len() implies before[t] == n0[t] by {};
            }
        ], [
            proof {
                assert(ri as int == ri_before + 1);
                assert(before[ri_before] == n0[ri_before]);
                assert(same_inv_fields(nodes@[ri_before], before[ri_before]));
                assert(nodes@[ri_before].first_child == 0xFFFF_FFFFu32);
                assert forall|t: int| 0 <= t < nodes@.len() && t != ri_before implies nodes@[t] == before[t] by {};
                assert forall|t: int| 0 <= t < ri as int implies same_inv_fields(nodes@[t], n0[t])
                    && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                    if t == ri_before {
                        assert(same_inv_fields(nodes@[t], n0[t]));
                        assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                    } else {
                        assert(nodes@[t] == before[t]);
                        assert(same_inv_fields(before[t], n0[t]));
                        assert(before[t].first_child == 0xFFFF_FFFFu32);
                    }
                };
                assert forall|t: int| ri as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                    assert(t != ri_before);
                    assert(nodes@[t] == before[t]);
                    assert(before[t] == n0[t]);
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEint,
                forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
                forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len(),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j_before: int = rj as int;
            let ghost j_u: u32 = rj as u32;
            proof {
                assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
                assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                    || (before[t].first_child as int) < before.len() by {};
                assert(j_before < nodes@.len());
                assert((j_u as int) == j_before);
            }
        ], [
            proof {
                assert((parent as usize) < nodes.len());
                assert(parent as int == parent as usize as int);
                assert(nodes@.len() > parent as int);
                assert(rj < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                let pi = parent as int;
                assert(pi >= 0);
                assert(pi < before.len());
                assert(old_first != 0xFFFF_FFFFu32);
                assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
                assert(nodes@.len() > (old_first as int));
                assert((old_first as usize) < nodes.len());
                assert((rj as u32) < 0xFFFF_FFFEu32);
            }
        ], [
            proof {
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                    assert(nodes@[t].present == before[t].present);
                    assert(nodes@[t].gen == before[t].gen);
                    assert(nodes@[t].retired == before[t].retired);
                    assert(nodes@[t].state == before[t].state);
                    assert(nodes@[t].koid == before[t].koid);
                    assert(nodes@[t].object == before[t].object);
                    assert(nodes@[t].otype == before[t].otype);
                    assert(nodes@[t].rights == before[t].rights);
                    assert(nodes@[t].owner == before[t].owner);
                    assert(nodes@[t].parent == before[t].parent);
                    assert(nodes@[t].children == before[t].children);
                    assert(nodes@[t].slot_refs == before[t].slot_refs);
                    assert(nodes@[t].depth == before[t].depth);
                    assert(nodes@[t].next_free == before[t].next_free);
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                    assert(same_inv_fields(nodes@[t], before[t]));
                    assert(same_inv_fields(before[t], n0[t]));
                };
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {
                    if nodes@[t].first_child == before[t].first_child {
                        assert(before[t].first_child == 0xFFFF_FFFFu32
                            || (before[t].first_child as int) < before.len());
                    } else {
                        assert(t == parent as int);
                        assert(nodes@[t].first_child == j_u);
                        assert((j_u as int) < nodes@.len());
                    }
                };
            }
        ], [
            let ghost n0 = nodes@;
            let ghost slot_view = slots@;
            let ghost rows_wb = rows@;
            proof {
                assert(forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]));
                assert(rows@.len() == slots@.len());
                assert(rows@ =~= rows_of_slots(slots@));
                lemma_alpha_after_writeback(nodes@, slots@);
                assert(alpha_slots(nodes@, rows@) == slots@);
                assert(nodes@ == nodes1);
                assert(slots@ == slots1);
                assert(cm_inv(nodes@, slots@, *free_head));
                assert(n0.len() <= 0xFFFF_FFFEint);
            }
        ], [
            proof {
                assert(slots@ == slot_view);
                assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                    || (nodes@[t].first_child as int) < nodes@.len() by {};
                lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, *free_head);
                assert(forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]));
                lemma_same_inv_fields_preserve_alpha(n0, nodes@, rows_wb);
                assert(rows@ == rows_wb);
                assert(alpha_slots(nodes@, rows@) == slots1);
            }
        ], [
            proof {
                assert(nodes@ == nodes1);
                assert(rows@ == rows0);
            }
        ]
    );
    if !wrote {
        proof {
            assert(rows@ == rows0);
        }
        restore_cap_nodes(nodes, &saved);
        *free_head = saved_head;
        proof {
            assert(nodes@ == nodes0 && rows@ == rows0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(alpha_slots(nodes@, rows@) == slots1);
        assert(slots1[slot as int].pid == new_pid);
        assert(slots1[slot as int].handle == new_handle);
    }
    true
}

proof fn lemma_rename_handle_keeps_shadow(
    nodes: Seq<CapModelNode>,
    before: Seq<CapShadowSlot>,
    after: Seq<CapShadowSlot>,
    slot: int,
    new_handle: u32,
)
    requires
        cm_shadow(nodes, before),
        slot < before.len(),
        after.len() == before.len(),
        after[slot].handle == new_handle,
        after[slot].pid == before[slot].pid,
        after[slot].cap == before[slot].cap,
        after[slot].koid == before[slot].koid,
        after[slot].object == before[slot].object,
        after[slot].otype == before[slot].otype,
        after[slot].rights == before[slot].rights,
        forall|s: int| 0 <= s < after.len() && s != slot ==> #[trigger] after[s] == before[s],
        forall|s: int| 0 <= s < before.len() && s != slot ==>
            before[s].pid != before[slot].pid || before[s].handle != new_handle,
    ensures
        cm_shadow(nodes, after),
{
    assert forall|s: int| 0 <= s < after.len() && (#[trigger] after[s]).cap != 0 implies {
        let k = (after[s].cap / 0x1_0000_0000u64) - 1;
        &&& after[s].cap / 0x1_0000_0000u64 >= 1
        &&& k < nodes.len()
        &&& cm_live(nodes[k])
        &&& nodes[k].gen as u64 == after[s].cap % 0x1_0000_0000u64
        &&& nodes[k].koid == after[s].koid
        &&& nodes[k].object == after[s].object
        &&& nodes[k].otype == after[s].otype
        &&& nodes[k].rights == after[s].rights
        &&& nodes[k].owner == after[s].pid
    } by {
        if s == slot {
            assert(before[s].cap == after[s].cap);
            assert(before[s].pid == after[s].pid);
        } else {
            assert(after[s] == before[s]);
        }
    };
    assert forall|a: int, b: int| 0 <= a < b < after.len() implies
        !((#[trigger] after[a]).pid == (#[trigger] after[b]).pid && after[a].handle == after[b].handle) by {
        if a != slot && b != slot {
            assert(after[a] == before[a] && after[b] == before[b]);
        } else if b == slot {
            assert(after[a] == before[a]);
            assert(after[b].pid == before[b].pid);
            assert(before[a].pid != before[b].pid || before[a].handle != new_handle);
        } else {
            assert(a == slot);
            assert(after[b] == before[b]);
            assert(after[a].pid == before[a].pid);
            assert(before[b].pid != before[a].pid || before[b].handle != new_handle);
        }
    };
}

fn verified_cap_rename_handle(
    nodes: &Vec<CapModelNode>,
    slots: &mut Vec<CapShadowSlot>,
    free_head: u32,
    slot: usize,
    new_handle: u32,
) -> (ok: bool)
    requires
        cm_inv(nodes@, old(slots)@, free_head),
        slot < old(slots).len(),
        forall|s: int| 0 <= s < old(slots)@.len() && s != slot as int ==>
            (#[trigger] old(slots)@[s]).pid != old(slots)@[slot as int].pid
            || old(slots)@[s].handle != new_handle,
    ensures
        ok,
        cm_inv(nodes@, slots@, free_head),
        slots@.len() == old(slots)@.len(),
        slots@[slot as int].handle == new_handle,
        slots@[slot as int].pid == old(slots)@[slot as int].pid,
        forall|s: int| 0 <= s < slots@.len() && s != slot as int ==> #[trigger] slots@[s] == old(slots)@[s],
{
    let ghost before = slots@;
    set_slot_handle(slots, slot, new_handle);
    proof {
        lemma_rename_handle_keeps_shadow(nodes@, before, slots@, slot as int, new_handle);
        assert(cm_i1(nodes@));
        assert(cm_i2(nodes@));
        assert(cm_free_ok(nodes@, free_head));
        assert forall|j: int| 0 <= j < slots@.len() implies slots@[j].cap == before[j].cap by {
            if j == slot as int {
                assert(slots@[j].cap == before[j].cap);
            } else {
                assert(slots@[j] == before[j]);
            }
        };
        assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
            nodes@[i].slot_refs as int == cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) by {
            lemma_cm_refs_same(slots@, before, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert forall|i: int| 0 <= i < nodes@.len() && !(#[trigger] nodes@[i]).present implies
            cm_refs(slots@, cm_id(i, nodes@[i].gen), slots@.len() as int) == 0 by {
            lemma_cm_refs_same(slots@, before, cm_id(i, nodes@[i].gen), slots@.len() as int);
        };
        assert(cm_i3(nodes@, slots@));
        assert(cm_shadow(nodes@, slots@));
    }
    true
}

fn verified_cap_alpha_project_exec(
    nodes: &Vec<CapModelNode>,
    rows: &Vec<CapHandleRow>,
    slots: &mut Vec<CapShadowSlot>,
) -> (ok: bool)
    requires
        old(slots).len() == 0,
    ensures
        ok ==> slots@ == alpha_slots(nodes@, rows@),
{
    let ghost nnodes = nodes@;
    let ghost nrows = rows@;
    let ok = smros_cap_alpha_project_body!(verus_exec_expr, nodes, rows, slots, i, failed, [
        invariant
            i <= rows.len(),
            nodes@ == nnodes,
            rows@ == nrows,
            !failed ==> slots@ == alpha_prefix(nodes@, rows@, i as int),
        decreases (rows.len() - i) * 2 + (if failed { 0int } else { 1int }),
    ], [
        let ghost slots_before = slots@;
        let ghost i_before: int = i as int;
        proof {
            assert(!failed);
            assert(slots_before == alpha_prefix(nodes@, rows@, i_before));
        }
    ], [
        proof {
            assert(i as int == i_before + 1);
            assert(0 <= i_before < rows@.len());
            assert(slots@.drop_last() == slots_before);
            assert(slots@ == slots_before.push(slots@.last()));
            assert(slots@.last() == alpha_slot(nodes@, rows@[i_before]));
            assert(alpha_prefix(nodes@, rows@, i as int)
                == alpha_prefix(nodes@, rows@, i_before).push(alpha_slot(nodes@, rows@[i_before])));
            assert(slots@ == alpha_prefix(nodes@, rows@, i as int));
        }
    ], [
        proof {
            assert(i as int >= rows@.len() || failed);
            if !failed {
                assert(i as int <= rows@.len());
                assert(i as int == rows@.len());
                assert(slots@ == alpha_prefix(nodes@, rows@, rows@.len() as int));
                assert(slots@ == alpha_slots(nodes@, rows@));
            }
        }
    ]);
    ok
}

fn verified_cap_alpha_writeback_exec(
    rows: &mut Vec<CapHandleRow>,
    slots: &Vec<CapShadowSlot>,
) -> (ok: bool)
    ensures
        ok ==> rows@.len() == slots@.len()
            && forall|t: int| 0 <= t < rows@.len() ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
{
    let ok = smros_cap_alpha_writeback_body!(verus_exec_expr, rows, slots, p, wb_failed, [
        let ghost rows0 = rows@;
    ], [
        let ghost pad_base: int = rows@.len() as int;
        proof {
            if rows0.len() > slots@.len() {
                assert(rows@.len() == slots@.len());
            } else {
                assert(rows@.subrange(0, rows@.len() as int) == rows0.subrange(0, rows@.len() as int));
                assert(rows@.len() == rows0.len());
                assert(rows@.len() <= slots@.len());
            }
            assert(rows@.len() <= slots@.len());
            assert(pad_base >= 0);
        }
    ], [
        invariant
            rows@.len() <= slots@.len(),
            pad_base >= 0,
            p as int == (rows@.len() as int) - pad_base,
            pad_base <= rows@.len() as int,
        decreases slots.len() - rows.len(),
    ], [
        proof {
            assert(rows@.len() <= slots@.len());
            assert(pad_base >= 0);
            assert((p as int) == (rows@.len() as int) - 1 - pad_base);
            assert((rows@.len() as int) - 1 - pad_base < slots@.len());
            assert((p as int) < slots@.len());
            assert(slots@.len() <= usize::MAX as int);
            assert((p as int) < usize::MAX as int);
            assert(p < usize::MAX);
        }
    ], i, [
        invariant
            i <= slots.len(),
            rows@.len() == slots@.len(),
            forall|t: int| 0 <= t < i as int ==> #[trigger] rows@[t] == row_of_slot(slots@[t]),
        decreases slots.len() - i,
    ], [
        let ghost rows_before = rows@;
        let ghost i_before: int = i as int;
        proof {
            assert forall|t: int| 0 <= t < i_before implies rows_before[t] == row_of_slot(slots@[t]) by {};
        }
    ], [
        proof {
            assert(i as int == i_before + 1);
            assert(rows@ == rows_before.update(i_before, row_of_slot(slots@[i_before])));
            assert forall|t: int| 0 <= t < i as int implies rows@[t] == row_of_slot(slots@[t]) by {
                if t < i_before {
                    assert(rows@[t] == rows_before[t]);
                } else {
                    assert(t == i_before);
                    assert(rows@[t] == row_of_slot(slots@[t]));
                }
            };
        }
    ], [
        proof {
            assert(i as int >= slots@.len());
            assert(i as int <= slots@.len());
            assert(rows@.len() == slots@.len());
            assert forall|t: int| 0 <= t < rows@.len() implies #[trigger] rows@[t] == row_of_slot(slots@[t]) by {};
        }
    ]);
    ok
}

fn verified_cap_rebuild_links_preserves_inv(
    nodes: &mut Vec<CapModelNode>,
    slots: &Vec<CapShadowSlot>,
    free_head: u32,
)
    requires
        cm_inv(old(nodes)@, slots@, free_head),
        old(nodes)@.len() <= 0xFFFF_FFFEint,
    ensures
        cm_inv(nodes@, slots@, free_head),
        nodes@.len() == old(nodes)@.len(),
        forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], old(nodes)@[t]),
{
    let ghost n0 = nodes@;
    let ghost slot_view = slots@;
    smros_cap_rebuild_links_body!(verus_exec_expr, nodes, i, [
        invariant
            i <= nodes.len(),
            nodes@.len() == n0.len(),
            forall|t: int| 0 <= t < i as int ==> same_inv_fields(#[trigger] nodes@[t], n0[t])
                && nodes@[t].first_child == 0xFFFF_FFFFu32,
            forall|t: int| i as int <= t < nodes@.len() ==> nodes@[t] == n0[t],
            nodes@.len() <= 0xFFFF_FFFEint,
        decreases nodes.len() - i,
    ], [
        let ghost before = nodes@;
        let ghost i_before: int = i as int;
        proof {
            assert forall|t: int| 0 <= t < i_before implies same_inv_fields(before[t], n0[t]) by {};
            assert forall|t: int| i_before <= t < before.len() implies before[t] == n0[t] by {};
        }
    ], [
        proof {
            assert(i as int == i_before + 1);
            assert(before[i_before] == n0[i_before]);
            assert(same_inv_fields(nodes@[i_before], before[i_before]));
            assert(nodes@[i_before].first_child == 0xFFFF_FFFFu32);
            assert forall|t: int| 0 <= t < nodes@.len() && t != i_before implies nodes@[t] == before[t] by {};
            assert forall|t: int| 0 <= t < i as int implies same_inv_fields(nodes@[t], n0[t])
                && nodes@[t].first_child == 0xFFFF_FFFFu32 by {
                if t == i_before {
                    assert(same_inv_fields(nodes@[t], n0[t]));
                    assert(nodes@[t].first_child == 0xFFFF_FFFFu32);
                } else {
                    assert(nodes@[t] == before[t]);
                    assert(same_inv_fields(before[t], n0[t]));
                    assert(before[t].first_child == 0xFFFF_FFFFu32);
                }
            };
            assert forall|t: int| i as int <= t < nodes@.len() implies nodes@[t] == n0[t] by {
                assert(t != i_before);
                assert(nodes@[t] == before[t]);
                assert(before[t] == n0[t]);
            };
        }
    ], j, parent, old_first, [
        invariant
            j <= nodes.len(),
            nodes@.len() == n0.len(),
            nodes@.len() <= 0xFFFF_FFFEint,
            forall|t: int| 0 <= t < nodes@.len() ==> same_inv_fields(#[trigger] nodes@[t], n0[t]),
            forall|t: int| 0 <= t < nodes@.len() ==> nodes@[t].first_child == 0xFFFF_FFFFu32
                || (nodes@[t].first_child as int) < nodes@.len(),
        decreases nodes.len() - j,
    ], [
        let ghost before = nodes@;
        let ghost j_before: int = j as int;
        let ghost j_u: u32 = j as u32;
        proof {
            assert forall|t: int| 0 <= t < before.len() implies same_inv_fields(before[t], n0[t]) by {};
            assert forall|t: int| 0 <= t < before.len() implies before[t].first_child == 0xFFFF_FFFFu32
                || (before[t].first_child as int) < before.len() by {};
            assert(j_before < nodes@.len());
            assert((j_u as int) == j_before);
        }
    ], [
        proof {
            assert((parent as usize) < nodes.len());
            assert(parent as int == parent as usize as int);
            assert(nodes@.len() > parent as int);
            assert(j < nodes.len());
            assert((j as u32) < 0xFFFF_FFFEu32);
        }
    ], [
        proof {
            let pi = parent as int;
            assert(pi >= 0);
            assert(pi < before.len());
            assert(old_first != 0xFFFF_FFFFu32);
            assert(before[pi].first_child == old_first || nodes@[pi].first_child == old_first);
            assert(nodes@.len() > (old_first as int));
            assert((old_first as usize) < nodes.len());
            assert((j as u32) < 0xFFFF_FFFEu32);
        }
    ], [
        proof {
            assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], before[t]) by {
                assert(nodes@[t].present == before[t].present);
                assert(nodes@[t].gen == before[t].gen);
                assert(nodes@[t].retired == before[t].retired);
                assert(nodes@[t].state == before[t].state);
                assert(nodes@[t].koid == before[t].koid);
                assert(nodes@[t].object == before[t].object);
                assert(nodes@[t].otype == before[t].otype);
                assert(nodes@[t].rights == before[t].rights);
                assert(nodes@[t].owner == before[t].owner);
                assert(nodes@[t].parent == before[t].parent);
                assert(nodes@[t].children == before[t].children);
                assert(nodes@[t].slot_refs == before[t].slot_refs);
                assert(nodes@[t].depth == before[t].depth);
                assert(nodes@[t].next_free == before[t].next_free);
            };
            assert forall|t: int| 0 <= t < nodes@.len() implies same_inv_fields(nodes@[t], n0[t]) by {
                assert(same_inv_fields(nodes@[t], before[t]));
                assert(same_inv_fields(before[t], n0[t]));
            };
            assert forall|t: int| 0 <= t < nodes@.len() implies nodes@[t].first_child == 0xFFFF_FFFFu32
                || (nodes@[t].first_child as int) < nodes@.len() by {
                if nodes@[t].first_child == before[t].first_child {
                    assert(before[t].first_child == 0xFFFF_FFFFu32
                        || (before[t].first_child as int) < before.len());
                } else {
                    assert(t == parent as int);
                    assert(nodes@[t].first_child == j_u);
                    assert((j_u as int) < nodes@.len());
                }
            };
        }
    ]);
    proof {
        assert(slots@ == slot_view);
        lemma_same_inv_fields_preserve_cm_inv(n0, nodes@, slots@, free_head);
    }
}

proof fn verified_cap_rebuild_links_preserves_inv_spec(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    free_head: u32,
)
    requires
        cm_inv(oldn, slots, free_head),
        oldn.len() == newn.len(),
        forall|i: int| 0 <= i < oldn.len() ==> same_inv_fields(#[trigger] newn[i], oldn[i]),
    ensures
        cm_inv(newn, slots, free_head),
{
    lemma_same_inv_fields_preserve_cm_inv(oldn, newn, slots, free_head);
}

pub open spec fn cm_row_ren(row: CapHandleRow, from_pid: u32, to_pid: u32) -> CapHandleRow {
    if row.pid == from_pid {
        CapHandleRow {
            pid: to_pid,
            handle: row.handle,
            cap: row.cap,
            koid: row.koid,
            object: row.object,
            otype: row.otype,
            rights: row.rights,
        }
    } else {
        row
    }
}

pub open spec fn cm_same_but_owner(a: CapModelNode, b: CapModelNode) -> bool {
    &&& a.present == b.present
    &&& a.gen == b.gen
    &&& a.retired == b.retired
    &&& a.state == b.state
    &&& a.koid == b.koid
    &&& a.object == b.object
    &&& a.otype == b.otype
    &&& a.rights == b.rights
    &&& a.parent == b.parent
    &&& a.first_child == b.first_child
    &&& a.next_sibling == b.next_sibling
    &&& a.prev_sibling == b.prev_sibling
    &&& a.children == b.children
    &&& a.slot_refs == b.slot_refs
    &&& a.depth == b.depth
    &&& a.next_free == b.next_free
}

pub open spec fn cm_pair_in(rows: Seq<CapHandleRow>, pid: u32, handle: u32) -> bool {
    exists|t: int|
        #![trigger rows[t].pid, rows[t].handle]
        0 <= t < rows.len() && rows[t].pid == pid && rows[t].handle == handle
}

pub open spec fn cm_rows_unique(rows: Seq<CapHandleRow>) -> bool {
    forall|a: int, b: int|
        0 <= a < b < rows.len() ==> !(
            (#[trigger] rows[a]).pid == (#[trigger] rows[b]).pid && rows[a].handle == rows[b].handle
        )
}

pub open spec fn cm_cap_index(cap: u64) -> int {
    (cap / 0x1_0000_0000u64) as int - 1
}

proof fn lemma_rename_alpha_at(nodes: Seq<CapModelNode>, rows: Seq<CapHandleRow>, hi: int, i: int)
    requires
        0 <= i < hi <= rows.len(),
    ensures
        alpha_prefix(nodes, rows, hi)[i] == alpha_slot(nodes, rows[i]),
    decreases hi,
{
    lemma_alpha_prefix_pid_handle(nodes, rows, hi - 1);
    let pre = alpha_prefix(nodes, rows, hi - 1);
    let full = pre.push(alpha_slot(nodes, rows[hi - 1]));
    assert(pre.len() == hi - 1);
    assert(alpha_prefix(nodes, rows, hi) == full);
    if i + 1 == hi {
        assert(full[i] == alpha_slot(nodes, rows[i]));
    } else {
        lemma_rename_alpha_at(nodes, rows, hi - 1, i);
        assert(i < pre.len());
        assert(full[i] == pre[i]);
        assert(pre[i] == alpha_slot(nodes, rows[i]));
    }
}

proof fn lemma_rename_cap_in_arena(nodes: Seq<CapModelNode>, rows: Seq<CapHandleRow>, i: int)
    requires
        cm_i3(nodes, alpha_slots(nodes, rows)),
        0 <= i < rows.len(),
        rows[i].cap != 0,
    ensures
        rows[i].cap / 0x1_0000_0000u64 >= 1 && rows[i].cap / 0x1_0000_0000u64 <= nodes.len(),
{
    lemma_alpha_prefix_pid_handle(nodes, rows, rows.len() as int);
    lemma_rename_alpha_at(nodes, rows, rows.len() as int, i);
    let slots = alpha_slots(nodes, rows);
    assert(slots.len() == rows.len());
    assert(0 <= i < slots.len());
    assert(slots[i] == alpha_slot(nodes, rows[i]));
    assert(alpha_slot(nodes, rows[i]).cap == rows[i].cap);
    assert(slots[i].cap == rows[i].cap);
    assert(slots[i].cap != 0);
}

proof fn lemma_rename_rows_unique(nodes: Seq<CapModelNode>, rows: Seq<CapHandleRow>)
    requires
        cm_shadow(nodes, alpha_slots(nodes, rows)),
    ensures
        cm_rows_unique(rows),
{
    lemma_alpha_prefix_pid_handle(nodes, rows, rows.len() as int);
    let slots = alpha_slots(nodes, rows);
    assert forall|a: int, b: int| 0 <= a < b < rows.len() implies
        !((#[trigger] rows[a]).pid == (#[trigger] rows[b]).pid && rows[a].handle == rows[b].handle) by {
        assert(slots[a].pid == rows[a].pid);
        assert(slots[b].pid == rows[b].pid);
        assert(slots[a].handle == rows[a].handle);
        assert(slots[b].handle == rows[b].handle);
    };
}

proof fn lemma_rename_rows_stay_unique(rows: Seq<CapHandleRow>, from_pid: u32, to_pid: u32)
    requires
        cm_rows_unique(rows),
        from_pid != to_pid,
        forall|t: int|
            0 <= t < rows.len() && rows[t].pid == from_pid ==> !cm_pair_in(rows, to_pid, rows[t].handle),
    ensures
        cm_rows_unique(Seq::new(rows.len(), |t: int| cm_row_ren(rows[t], from_pid, to_pid))),
{
    let out = Seq::new(rows.len(), |t: int| cm_row_ren(rows[t], from_pid, to_pid));
    assert forall|a: int, b: int| 0 <= a < b < out.len() implies
        !((#[trigger] out[a]).pid == (#[trigger] out[b]).pid && out[a].handle == out[b].handle) by {
        assert(out[a] == cm_row_ren(rows[a], from_pid, to_pid));
        assert(out[b] == cm_row_ren(rows[b], from_pid, to_pid));
        if rows[a].pid != from_pid && rows[b].pid != from_pid {
            assert(out[a] == rows[a]);
            assert(out[b] == rows[b]);
        } else if rows[a].pid == from_pid && rows[b].pid == from_pid {
            assert(rows[a].pid == rows[b].pid);
            assert(rows[a].handle != rows[b].handle);
        } else if rows[a].pid == from_pid {
            assert(out[a].pid == to_pid);
            if rows[b].pid == to_pid {
                assert(!cm_pair_in(rows, to_pid, rows[a].handle));
            }
        } else {
            assert(rows[b].pid == from_pid);
            assert(out[b].pid == to_pid);
            if rows[a].pid == to_pid {
                assert(!cm_pair_in(rows, to_pid, rows[b].handle));
            }
        }
    };
}

proof fn lemma_rename_frame(
    n0: Seq<CapModelNode>,
    n1: Seq<CapModelNode>,
    s0: Seq<CapShadowSlot>,
    s1: Seq<CapShadowSlot>,
    free_head: u32,
)
    requires
        cm_i1(n0),
        cm_i2(n0),
        cm_i3(n0, s0),
        cm_free_ok(n0, free_head),
        n0.len() == n1.len(),
        n0.len() <= 0xFFFF_FFFEint,
        s0.len() == s1.len(),
        forall|i: int| 0 <= i < n0.len() ==> #[trigger] cm_same_but_owner(n1[i], n0[i]),
        forall|t: int| 0 <= t < s0.len() ==> (#[trigger] s1[t]).cap == s0[t].cap,
    ensures
        cm_i1(n1),
        cm_i2(n1),
        cm_i3(n1, s1),
        cm_free_ok(n1, free_head),
{
    assert forall|i: int| 0 <= i < n0.len() implies
        n1[i].present == n0[i].present && n1[i].parent == n0[i].parent
            && n1[i].rights == n0[i].rights && n1[i].depth == n0[i].depth
            && n1[i].state == n0[i].state && n1[i].gen == n0[i].gen
            && n1[i].slot_refs == n0[i].slot_refs && n1[i].children == n0[i].children
            && n1[i].next_free == n0[i].next_free && n1[i].retired == n0[i].retired
            && n1[i].koid == n0[i].koid && n1[i].object == n0[i].object
            && n1[i].otype == n0[i].otype by {
        assert(cm_same_but_owner(n1[i], n0[i]));
    };
    assert(cm_i1(n1)) by {
        assert forall|i: int|
            0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
            n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
            let p = n1[i].parent as int;
            assert(n0[i].present && n0[i].parent != 0xFFFF_FFFFu32);
            assert(n0[p].present);
            assert(n0[p].rights == n1[p].rights);
        };
    };
    assert(cm_i2(n1)) by {
        assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
            if n1[i].parent == 0xFFFF_FFFFu32 {
                n1[i].depth == 0
            } else {
                n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                    && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
            } by {
            if n1[i].parent != 0xFFFF_FFFFu32 {
                let p = n1[i].parent as int;
                assert(n0[p].present);
                assert(n0[p].depth == n1[p].depth);
            }
        };
    };
    assert(cm_i3(n1, s1)) by {
        assert forall|p: int| 0 <= p < n1.len() implies
            cm_child_count(n1, p, n1.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
            lemma_cm_child_count_same(n1, n0, p, n0.len() as int);
        };
        assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
            &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
            &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
            &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
            &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
            &&& n1[i].slot_refs as int == cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int)
            &&& n1[i].children as int == cm_child_count(n1, i, n1.len() as int)
        } by {
            assert(n0[i].gen == n1[i].gen);
            lemma_cm_refs_same(s1, s0, cm_id(i, n0[i].gen), s0.len() as int);
            assert(n0[i].slot_refs as int == cm_refs(s0, cm_id(i, n0[i].gen), s0.len() as int));
        };
        assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
            n1.len() <= 0xFFFF_FFFEusize && cm_refs(s1, cm_id(i, n1[i].gen), s1.len() as int) == 0
                && cm_child_count(n1, i, n1.len() as int) == 0 by {
            assert(!n0[i].present);
            assert(n0[i].gen == n1[i].gen);
            lemma_cm_refs_same(s1, s0, cm_id(i, n0[i].gen), s0.len() as int);
        };
    };
    let fuel = (n0.len() as int) + 1;
    assert forall|j: int| 0 <= j < n0.len() implies
        n0[j].next_free == n1[j].next_free && n0[j].present == n1[j].present
            && n0[j].retired == n1[j].retired && n0[j].state == n1[j].state by {
        assert(cm_same_but_owner(n1[j], n0[j]));
    };
    lemma_cm_free_has_not_negative(n0, free_head, fuel);
    lemma_cm_free_chain_transfer_fuel(n0, n1, free_head, -1, fuel, Set::<int>::empty());
    assert(cm_free_ok(n1, free_head)) by {
        assert forall|t: int| 0 <= t < n1.len() && (#[trigger] n1[t]).present implies
            n1[t].next_free == 0xFFFF_FFFFu32 && !n1[t].retired by {
            assert(n0[t].present);
        };
        assert forall|t: int| 0 <= t < n1.len() && (#[trigger] n1[t]).retired implies
            !n1[t].present && n1[t].state == 0u8 && n1[t].next_free == 0xFFFF_FFFFu32 by {
            assert(n0[t].retired);
        };
        assert forall|t: int|
            0 <= t < n1.len() && !n1[t].present && !n1[t].retired && n1[t].state == 0u8 implies
            cm_free_has(n1, free_head, t, fuel) by {
            assert(!n0[t].present && !n0[t].retired && n0[t].state == 0u8);
            assert(cm_free_has(n0, free_head, t, fuel));
            lemma_cm_free_has_transfer(n0, n1, free_head, t, -1, fuel);
        };
    };
}

proof fn lemma_rename_shadow(
    n0: Seq<CapModelNode>,
    n1: Seq<CapModelNode>,
    r0: Seq<CapHandleRow>,
    r1: Seq<CapHandleRow>,
    from_pid: u32,
    to_pid: u32,
)
    requires
        cm_shadow(n0, alpha_slots(n0, r0)),
        n0.len() == n1.len(),
        r0.len() == r1.len(),
        from_pid != to_pid,
        forall|j: int| 0 <= j < n0.len() ==> #[trigger] cm_same_but_owner(n1[j], n0[j]),
        forall|t: int| 0 <= t < r0.len() ==> r1[t] == cm_row_ren(r0[t], from_pid, to_pid),
        forall|t: int|
            0 <= t < r0.len() && r0[t].pid == from_pid ==> !cm_pair_in(r0, to_pid, r0[t].handle),
        forall|t: int|
            0 <= t < r0.len() && r0[t].pid == from_pid && r0[t].cap != 0 ==>
            n1[cm_cap_index(r0[t].cap)].owner == to_pid,
        forall|j: int|
            0 <= j < n0.len() && n1[j].owner != n0[j].owner ==> n0[j].owner == from_pid
                && n1[j].owner == to_pid,
    ensures
        cm_shadow(n1, alpha_slots(n1, r1)),
{
    let s0 = alpha_slots(n0, r0);
    let s1 = alpha_slots(n1, r1);
    lemma_alpha_prefix_pid_handle(n0, r0, r0.len() as int);
    lemma_alpha_prefix_pid_handle(n1, r1, r1.len() as int);
    assert(s0.len() == r0.len());
    assert(s1.len() == r1.len());
    assert forall|i: int| 0 <= i < s1.len() && (#[trigger] s1[i]).cap != 0 implies {
        let k = (s1[i].cap / 0x1_0000_0000u64) - 1;
        &&& s1[i].cap / 0x1_0000_0000u64 >= 1
        &&& k < n1.len()
        &&& cm_live(n1[k])
        &&& n1[k].gen as u64 == s1[i].cap % 0x1_0000_0000u64
        &&& n1[k].koid == s1[i].koid
        &&& n1[k].object == s1[i].object
        &&& n1[k].otype == s1[i].otype
        &&& n1[k].rights == s1[i].rights
        &&& n1[k].owner == s1[i].pid
    } by {
        lemma_rename_alpha_at(n0, r0, r0.len() as int, i);
        lemma_rename_alpha_at(n1, r1, r1.len() as int, i);
        assert(s0[i].cap == r0[i].cap);
        assert(s1[i].cap == r1[i].cap);
        assert(r1[i].cap == r0[i].cap);
        assert(s0[i].cap != 0);
        assert(s0[i].pid == r0[i].pid);
        assert(s1[i].pid == r1[i].pid);
        let k = (s0[i].cap / 0x1_0000_0000u64) - 1;
        assert(cm_live(n0[k]));
        assert(n0[k].owner == s0[i].pid);
        assert(cm_same_but_owner(n1[k], n0[k]));
        assert(cm_live(n1[k]));
        assert(n1[k].gen == n0[k].gen);
        assert(n1[k].koid == n0[k].koid);
        assert(n1[k].object == n0[k].object);
        assert(n1[k].otype == n0[k].otype);
        assert(n1[k].rights == n0[k].rights);
        if r0[i].pid == from_pid {
            assert(n1[cm_cap_index(r0[i].cap)].owner == to_pid);
            assert(r1[i].pid == to_pid);
            assert(s1[i].pid == to_pid);
        } else {
            if n1[k].owner != n0[k].owner {
                assert(n0[k].owner == from_pid);
                assert(false);
            }
            assert(n1[k].owner == n0[k].owner);
            assert(r1[i].pid == r0[i].pid);
            assert(s1[i].pid == s0[i].pid);
        }
    };
    let renamed = Seq::new(r0.len(), |t: int| cm_row_ren(r0[t], from_pid, to_pid));
    lemma_rename_rows_unique(n0, r0);
    lemma_rename_rows_stay_unique(r0, from_pid, to_pid);
    assert(cm_rows_unique(renamed));
    assert forall|a: int, b: int| 0 <= a < b < s1.len() implies
        !((#[trigger] s1[a]).pid == (#[trigger] s1[b]).pid && s1[a].handle == s1[b].handle) by {
        lemma_rename_alpha_at(n1, r1, r1.len() as int, a);
        lemma_rename_alpha_at(n1, r1, r1.len() as int, b);
        assert(s1[a].pid == r1[a].pid && s1[a].handle == r1[a].handle);
        assert(s1[b].pid == r1[b].pid && s1[b].handle == r1[b].handle);
        assert(r1[a] == renamed[a]);
        assert(r1[b] == renamed[b]);
    };
}

fn verified_cap_arena_op_rename_pid(
    nodes: &mut Vec<CapModelNode>,
    rows: &mut Vec<CapHandleRow>,
    free_head: &mut u32,
    from_pid: u32,
    to_pid: u32,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEint,
        cm_inv(old(nodes)@, alpha_slots(old(nodes)@, old(rows)@), *old(free_head)),
    ensures
        ok ==> cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head),
        !ok ==> nodes@ == old(nodes)@ && rows@ == old(rows)@ && *free_head == *old(free_head),
{
    let ghost n0 = nodes@;
    let ghost r0 = rows@;
    let ghost head0: u32 = *free_head;
    proof {
        assert(cm_inv(n0, alpha_slots(n0, r0), head0));
        assert(cm_shadow(n0, alpha_slots(n0, r0)));
        assert(cm_i3(n0, alpha_slots(n0, r0)));
    }
    if from_pid == to_pid {
        proof {
            assert(nodes@ == n0 && rows@ == r0 && *free_head == head0);
        }
        return true;
    }
    let code = smros_cap_rows_rename_pid_body!(
        verus_exec_expr, nodes, rows, from_pid, to_pid, failed, c, [
            invariant
                c <= rows.len(),
                rows@ == r0,
                nodes@ == n0,
                *free_head == head0,
                cm_inv(n0, alpha_slots(n0, r0), head0),
                cm_shadow(n0, alpha_slots(n0, r0)),
                forall|t: int|
                    0 <= t < c as int && r0[t].pid == from_pid ==> !cm_pair_in(r0, to_pid, r0[t].handle),
            decreases (if failed == 0 { (rows.len() - c) as int + 1 } else { 0int }),
        ], [
            let ghost c0: int = c as int;
            proof {
                assert(c < rows.len());
                assert(rows@[c0] == r0[c0]);
            }
        ], [
            proof {
                assert(handle == rows@[c0].handle);
                assert(rows@[c0] == r0[c0]);
                assert(handle == r0[c0].handle);
            }
        ], seen, handle, k, [
            invariant
                k <= rows.len(),
                rows@ == r0,
                c as int == c0,
                handle == r0[c0].handle,
                !seen ==> forall|t: int|
                    0 <= t < k as int ==> r0[t].pid != to_pid || r0[t].handle != handle,
            decreases (rows.len() - k) as int,
        ], [
            let ghost k0: int = k as int;
            let ghost seen0: bool = seen;
            proof {
                assert(k < rows.len());
                assert(handle == r0[c0].handle);
            }
        ], [
            proof {
                assert(k as int == k0 + 1);
                assert(seen == (seen0 || (r0[k0].pid == to_pid && r0[k0].handle == handle)));
                if !seen {
                    assert(!seen0);
                    assert(!(r0[k0].pid == to_pid && r0[k0].handle == handle));
                    assert forall|t: int| 0 <= t < k as int implies
                        r0[t].pid != to_pid || r0[t].handle != handle by {
                        if t < k0 {
                            assert(r0[t].pid != to_pid || r0[t].handle != handle);
                        } else {
                            assert(t == k0);
                        }
                    };
                }
            }
        ], [
            proof {
                if !seen {
                    assert(k == rows.len());
                    assert forall|t: int| 0 <= t < r0.len() implies
                        r0[t].pid != to_pid || r0[t].handle != handle by {};
                    assert(!cm_pair_in(r0, to_pid, handle));
                }
            }
        ], [
            proof {
                assert(c as int == c0 + 1);
                if r0[c0].pid == from_pid {
                    assert(!seen);
                    assert(handle == r0[c0].handle);
                    assert(!cm_pair_in(r0, to_pid, r0[c0].handle));
                }
                assert forall|t: int|
                    0 <= t < c as int && r0[t].pid == from_pid implies
                    !cm_pair_in(r0, to_pid, r0[t].handle) by {
                    if t < c0 {
                    } else {
                        assert(t == c0);
                    }
                };
            }
        ], [
            proof {
                assert(nodes@ == n0);
                assert(rows@ == r0);
                assert(*free_head == head0);
            }
        ], [
            proof {
                assert(failed == 0u8);
                assert(c == rows.len());
                assert(rows@.len() == r0.len());
                assert(c as int == r0.len());
                assert forall|t: int|
                    0 <= t < r0.len() && r0[t].pid == from_pid implies
                    !cm_pair_in(r0, to_pid, r0[t].handle) by {};
            }
        ], index, w, [
            invariant
                w <= rows.len(),
                *free_head == head0,
                cm_inv(n0, alpha_slots(n0, r0), head0),
                cm_shadow(n0, alpha_slots(n0, r0)),
                failed == 0u8,
                forall|t: int|
                    0 <= t < r0.len() && r0[t].pid == from_pid ==> !cm_pair_in(r0, to_pid, r0[t].handle),
                rows@.len() == r0.len(),
                nodes@.len() == n0.len(),
                forall|t: int| 0 <= t < w as int ==> rows@[t] == cm_row_ren(r0[t], from_pid, to_pid),
                forall|t: int| w as int <= t < r0.len() ==> rows@[t] == r0[t],
                forall|j: int| 0 <= j < n0.len() ==> #[trigger] cm_same_but_owner(nodes@[j], n0[j]),
                forall|j: int|
                    0 <= j < n0.len() && nodes@[j].owner != n0[j].owner ==> n0[j].owner == from_pid
                        && nodes@[j].owner == to_pid,
                forall|t: int|
                    0 <= t < w as int && r0[t].pid == from_pid && r0[t].cap != 0 ==>
                    nodes@[cm_cap_index(r0[t].cap)].owner == to_pid,
            decreases (if failed == 0 { (rows.len() - w) as int + 1 } else { 0int }),
        ], [
            let ghost w0: int = w as int;
            let ghost nb = nodes@;
            let ghost rb = rows@;
            let ghost mut owner_written: bool = false;
            let ghost mut owner_idx: int = 0;
            let ghost mut row_written: bool = false;
            proof {
                assert(w < rows.len());
                assert(rb[w0] == r0[w0]);
                assert(nb == nodes@);
                assert(*free_head == head0);
                assert forall|t: int|
                    0 <= t < w0 && r0[t].pid == from_pid && r0[t].cap != 0 implies
                    nb[cm_cap_index(r0[t].cap)].owner == to_pid by {
                    lemma_rename_cap_in_arena(n0, r0, t);
                    let idx = cm_cap_index(r0[t].cap);
                    assert(0 <= idx < n0.len());
                    assert(nodes@.len() == n0.len());
                    assert(0 <= t < w as int);
                    assert(nodes@[idx].owner == to_pid);
                    assert(nb[idx] == nodes@[idx]);
                };
                assert forall|j: int|
                    0 <= j < n0.len() && nb[j].owner != n0[j].owner implies
                    n0[j].owner == from_pid && nb[j].owner == to_pid by {
                    assert(nodes@[j] == nb[j]);
                };
            }
        ], [
            proof {
                assert(cm_inv(n0, alpha_slots(n0, r0), head0));
                assert(cm_i3(n0, alpha_slots(n0, r0)));
                assert(rows@.len() == r0.len());
                assert(0 <= w0 < r0.len());
                assert(rows@[w0] == r0[w0]);
                assert(r0[w0].cap != 0);
                lemma_rename_cap_in_arena(n0, r0, w0);
                let tag = r0[w0].cap / 0x1_0000_0000u64;
                assert(tag >= 1 && tag <= n0.len());
                assert(false);
            }
        ], [
            proof {
                let k = cm_cap_index(r0[w0].cap);
                assert(index as int == k);
                assert(nodes@[k].owner == to_pid);
                assert(nodes@ == nb.update(k, nodes@[k]));
                assert forall|j: int| 0 <= j < n0.len() && j != k implies nodes@[j] == nb[j] by {};
                owner_written = true;
                owner_idx = k;
            }
        ], [
            proof {
                row_written = true;
                assert(rows@[w0].pid == to_pid);
                assert(rows@[w0].handle == r0[w0].handle);
                assert(rows@[w0].cap == r0[w0].cap);
                assert forall|t: int| 0 <= t < r0.len() && t != w0 implies rows@[t] == rb[t] by {};
            }
        ], [
            proof {
                assert(w as int == w0 + 1);
                assert(*free_head == head0);
                if r0[w0].pid == from_pid {
                    assert(row_written);
                    assert(rows@[w0] == cm_row_ren(r0[w0], from_pid, to_pid));
                    if r0[w0].cap != 0 {
                        assert(owner_written);
                        assert(owner_idx == cm_cap_index(r0[w0].cap));
                        assert(nodes@ == nb.update(owner_idx, nodes@[owner_idx]));
                        assert(nodes@[owner_idx].owner == to_pid);
                    } else {
                        assert(!owner_written);
                        assert(nodes@ == nb);
                    }
                } else {
                    assert(!row_written);
                    assert(!owner_written);
                    assert(rows@ == rb);
                    assert(nodes@ == nb);
                }
                if owner_written {
                    assert(nodes@ == nb.update(owner_idx, nodes@[owner_idx]));
                } else {
                    assert(nodes@ == nb);
                }
                assert forall|t: int| 0 <= t < w as int implies
                    rows@[t] == cm_row_ren(r0[t], from_pid, to_pid) by {
                    if t < w0 {
                        assert(rows@[t] == rb[t]);
                    } else {
                        assert(t == w0);
                    }
                };
                assert forall|t: int| w as int <= t < r0.len() implies rows@[t] == r0[t] by {
                    assert(rb[t] == r0[t]);
                };
                assert forall|j: int| 0 <= j < n0.len() implies #[trigger] cm_same_but_owner(nodes@[j], n0[j]) by {
                    if owner_written && j == owner_idx {
                        assert(cm_same_but_owner(nb[j], n0[j]));
                    } else {
                        assert(nodes@[j] == nb[j]);
                    }
                };
                assert forall|j: int|
                    0 <= j < n0.len() && nodes@[j].owner != n0[j].owner implies
                    n0[j].owner == from_pid && nodes@[j].owner == to_pid by {
                    if owner_written && j == owner_idx {
                        assert(nodes@[j].owner == to_pid);
                        if nb[j].owner != n0[j].owner {
                            assert(n0[j].owner == from_pid);
                            assert(nb[j].owner == to_pid);
                        } else {
                            let slots0 = alpha_slots(n0, r0);
                            lemma_rename_alpha_at(n0, r0, r0.len() as int, w0);
                            assert(slots0[w0] == alpha_slot(n0, r0[w0]));
                            assert(slots0[w0].cap == r0[w0].cap);
                            assert(slots0[w0].pid == r0[w0].pid);
                            assert(r0[w0].pid == from_pid);
                            assert(cm_shadow(n0, slots0));
                            lemma_alpha_prefix_pid_handle(n0, r0, r0.len() as int);
                            assert(slots0.len() == r0.len());
                            assert(0 <= w0);
                            assert(w0 < r0.len());
                            assert(w0 < slots0.len());
                            assert(slots0[w0].cap != 0);
                            assert(cm_live(n0[(slots0[w0].cap / 0x1_0000_0000u64) - 1]));
                            assert(n0[(slots0[w0].cap / 0x1_0000_0000u64) - 1].owner == slots0[w0].pid);
                            assert(owner_idx == (slots0[w0].cap / 0x1_0000_0000u64) as int - 1);
                        }
                    } else {
                        assert(nodes@[j] == nb[j]);
                    }
                };
                assert forall|t: int|
                    0 <= t < w as int && r0[t].pid == from_pid && r0[t].cap != 0 implies
                    nodes@[cm_cap_index(r0[t].cap)].owner == to_pid by {
                    let idx = cm_cap_index(r0[t].cap);
                    if t < w0 {
                        lemma_rename_cap_in_arena(n0, r0, t);
                        assert(0 <= idx < n0.len());
                        assert(nb.len() == n0.len());
                        assert(nb[idx].owner == to_pid);
                        if owner_written && idx == owner_idx {
                            assert(nodes@[idx].owner == to_pid);
                        } else if owner_written {
                            assert(idx != owner_idx);
                            assert(0 <= idx < nb.len());
                            assert(0 <= owner_idx < nb.len());
                            assert(nodes@ == nb.update(owner_idx, nodes@[owner_idx]));
                            assert((nb.update(owner_idx, nodes@[owner_idx]))[idx] == nb[idx]);
                            assert(nodes@[idx] == nb[idx]);
                            assert(nb[idx].owner == to_pid);
                        } else {
                            assert(nodes@ == nb);
                            assert(nodes@[idx] == nb[idx]);
                            assert(nb[idx].owner == to_pid);
                        }
                    } else {
                        assert(t == w0);
                        assert(owner_written);
                        assert(owner_idx == idx);
                        assert(nodes@[idx].owner == to_pid);
                    }
                };
            }
        ], [
            proof {
                assert(failed == 0u8);
                assert(!(w < rows.len()));
                assert(w <= rows.len());
                assert(w == rows.len());
                assert(rows@.len() == r0.len());
                assert(*free_head == head0);
                let s0 = alpha_slots(n0, r0);
                let s1 = alpha_slots(nodes@, rows@);
                lemma_alpha_prefix_pid_handle(n0, r0, r0.len() as int);
                lemma_alpha_prefix_pid_handle(nodes@, rows@, rows@.len() as int);
                assert(s0.len() == r0.len());
                assert(s1.len() == rows@.len());
                lemma_rename_rows_unique(n0, r0);
                lemma_rename_rows_stay_unique(r0, from_pid, to_pid);
                assert forall|t: int| 0 <= t < r0.len() implies rows@[t].cap == r0[t].cap by {
                    assert(rows@[t] == cm_row_ren(r0[t], from_pid, to_pid));
                };
                assert forall|t: int| 0 <= t < s0.len() implies (#[trigger] s1[t]).cap == s0[t].cap by {
                    lemma_rename_alpha_at(n0, r0, r0.len() as int, t);
                    lemma_rename_alpha_at(nodes@, rows@, rows@.len() as int, t);
                    assert(s0[t].cap == r0[t].cap);
                    assert(s1[t].cap == rows@[t].cap);
                };
                lemma_rename_frame(n0, nodes@, s0, s1, *free_head);
                assert(cm_i1(nodes@));
                assert(cm_i2(nodes@));
                assert(cm_i3(nodes@, s1));
                assert(cm_free_ok(nodes@, *free_head));
                lemma_rename_shadow(n0, nodes@, r0, rows@, from_pid, to_pid);
                assert(cm_shadow(nodes@, s1));
                assert(cm_inv(nodes@, s1, *free_head));
            }
        ]
    );
    if code != 0 {
        proof {
            assert(nodes@ == n0 && rows@ == r0 && *free_head == head0);
        }
        return false;
    }
    proof {
        assert(cm_inv(nodes@, alpha_slots(nodes@, rows@), *free_head));
    }
    true
}

pub open spec fn cm_mark_ok(newn: CapModelNode, oldn: CapModelNode) -> bool {
    &&& newn.present == oldn.present
    &&& newn.gen == oldn.gen
    &&& newn.retired == oldn.retired
    &&& newn.koid == oldn.koid
    &&& newn.object == oldn.object
    &&& newn.otype == oldn.otype
    &&& newn.rights == oldn.rights
    &&& newn.owner == oldn.owner
    &&& newn.parent == oldn.parent
    &&& newn.first_child == oldn.first_child
    &&& newn.next_sibling == oldn.next_sibling
    &&& newn.prev_sibling == oldn.prev_sibling
    &&& newn.children == oldn.children
    &&& newn.slot_refs == oldn.slot_refs
    &&& newn.depth == oldn.depth
    &&& newn.next_free == oldn.next_free
    &&& (newn.state == oldn.state
        || ((oldn.state == 1u8 || oldn.state == 3u8) && newn.state == 2u8))
}

proof fn lemma_mark_free_chain(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    fuel: int,
    seen: Set<int>,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int|
            0 <= j < oldn.len() ==> oldn[j].next_free == newn[j].next_free
                && oldn[j].present == newn[j].present && oldn[j].retired == newn[j].retired
                && (oldn[j].state == 0u8 ==> newn[j].state == 0u8),
        cm_free_chain_ok(oldn, head, fuel, seen),
    ensures
        cm_free_chain_ok(newn, head, fuel, seen),
    decreases fuel,
{
    if head != 0xFFFF_FFFFu32 && fuel > 0 && (head as int) < oldn.len() && !seen.contains(head as int) {
        assert(!oldn[head as int].present);
        assert(oldn[head as int].state == 0u8);
        assert(newn[head as int].state == 0u8);
        assert(newn[head as int].next_free == oldn[head as int].next_free);
        lemma_mark_free_chain(
            oldn,
            newn,
            oldn[head as int].next_free,
            fuel - 1,
            seen.insert(head as int),
        );
    }
}

proof fn lemma_mark_free_has(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    head: u32,
    target: int,
    fuel: int,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int|
            0 <= j < oldn.len() ==> oldn[j].next_free == newn[j].next_free
                && oldn[j].present == newn[j].present,
        cm_free_has(oldn, head, target, fuel),
    ensures
        cm_free_has(newn, head, target, fuel),
    decreases fuel,
{
    if fuel > 0 && head != 0xFFFF_FFFFu32 && (head as int) < oldn.len() && head as int != target {
        assert(oldn[head as int].next_free == newn[head as int].next_free);
        lemma_mark_free_has(oldn, newn, oldn[head as int].next_free, target, fuel - 1);
    }
}

proof fn lemma_mark_preserves_revoked(
    n0: Seq<CapModelNode>,
    n1: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    free_head: u32,
)
    requires
        cm_inv(n0, slots, free_head),
        n0.len() == n1.len(),
        forall|j: int| 0 <= j < n0.len() ==> #[trigger] cm_mark_ok(n1[j], n0[j]),
    ensures
        cm_inv_revoked(n1, slots, free_head),
{
    assert forall|j: int| 0 <= j < n0.len() implies
        n1[j].present == n0[j].present && n1[j].parent == n0[j].parent
            && n1[j].rights == n0[j].rights && n1[j].depth == n0[j].depth
            && n1[j].gen == n0[j].gen && n1[j].slot_refs == n0[j].slot_refs
            && n1[j].children == n0[j].children && n1[j].next_free == n0[j].next_free
            && n1[j].retired == n0[j].retired && n1[j].koid == n0[j].koid
            && n1[j].object == n0[j].object && n1[j].otype == n0[j].otype
            && n1[j].owner == n0[j].owner by {
        assert(cm_mark_ok(n1[j], n0[j]));
    };
    assert(cm_i1(n1)) by {
        assert forall|i: int|
            0 <= i < n1.len() && (#[trigger] n1[i]).present && n1[i].parent != 0xFFFF_FFFFu32 implies
            n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                && (n1[i].rights & !n1[n1[i].parent as int].rights) == 0 by {
            let p = n1[i].parent as int;
            assert(n0[i].present);
            assert(n0[p].present);
        };
    };
    assert(cm_i2(n1)) by {
        assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies
            if n1[i].parent == 0xFFFF_FFFFu32 {
                n1[i].depth == 0
            } else {
                n1[i].parent < n1.len() && n1[n1[i].parent as int].present
                    && n1[i].depth as int == n1[n1[i].parent as int].depth as int + 1
            } by {
            if n1[i].parent != 0xFFFF_FFFFu32 {
                let p = n1[i].parent as int;
                assert(n0[p].depth == n1[p].depth);
            }
        };
    };
    assert(cm_i3(n1, slots)) by {
        assert forall|p: int| 0 <= p < n1.len() implies
            cm_child_count(n1, p, n1.len() as int) == cm_child_count(n0, p, n0.len() as int) by {
            lemma_cm_child_count_same(n1, n0, p, n0.len() as int);
        };
        assert forall|i: int| 0 <= i < n1.len() && (#[trigger] n1[i]).present implies {
            &&& n1[i].state == 1u8 || n1[i].state == 2u8 || n1[i].state == 3u8
            &&& n1[i].state == 1u8 ==> n1[i].slot_refs > 0
            &&& n1[i].state == 3u8 ==> (n1[i].slot_refs == 0 && n1[i].children > 0)
            &&& n1[i].state == 2u8 ==> (n1[i].slot_refs > 0 || n1[i].children > 0)
            &&& n1[i].slot_refs as int == cm_refs(slots, cm_id(i, n1[i].gen), slots.len() as int)
            &&& n1[i].children as int == cm_child_count(n1, i, n1.len() as int)
        } by {
            assert(cm_mark_ok(n1[i], n0[i]));
            if n1[i].state == n0[i].state {
            } else {
                assert(n0[i].state == 1u8 || n0[i].state == 3u8);
                assert(n1[i].state == 2u8);
                if n0[i].state == 1u8 {
                    assert(n0[i].slot_refs > 0);
                } else {
                    assert(n0[i].children > 0);
                }
            }
        };
        assert forall|i: int| 0 <= i < n1.len() && !(#[trigger] n1[i]).present implies
            n1.len() <= 0xFFFF_FFFEusize && cm_refs(slots, cm_id(i, n1[i].gen), slots.len() as int) == 0
                && cm_child_count(n1, i, n1.len() as int) == 0 by {
            assert(!n0[i].present);
        };
    };
    assert(cm_shadow_revoked(n1, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < n1.len()
            &&& cm_held(n1[k])
            &&& n1[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& n1[k].koid == slots[s].koid
            &&& n1[k].object == slots[s].object
            &&& n1[k].otype == slots[s].otype
            &&& n1[k].rights == slots[s].rights
            &&& n1[k].owner == slots[s].pid
        } by {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_live(n0[k]));
            assert(cm_mark_ok(n1[k], n0[k]));
            assert(n1[k].present);
            assert(n1[k].state == 1u8 || n1[k].state == 2u8);
        };
    };
    let fuel = (n0.len() as int) + 1;
    assert forall|j: int| 0 <= j < n0.len() implies
        n0[j].next_free == n1[j].next_free && n0[j].present == n1[j].present
            && n0[j].retired == n1[j].retired
            && (n0[j].state == 0u8 ==> n1[j].state == 0u8) by {
        assert(cm_mark_ok(n1[j], n0[j]));
        if n0[j].state == 0u8 && n1[j].state != n0[j].state {
            assert(n0[j].state == 1u8 || n0[j].state == 3u8);
        }
    };
    lemma_mark_free_chain(n0, n1, free_head, fuel, Set::<int>::empty());
    assert(cm_free_ok(n1, free_head)) by {
        assert forall|t: int| 0 <= t < n1.len() && (#[trigger] n1[t]).present implies
            n1[t].next_free == 0xFFFF_FFFFu32 && !n1[t].retired by {
            assert(n0[t].present);
        };
        assert forall|t: int| 0 <= t < n1.len() && (#[trigger] n1[t]).retired implies
            !n1[t].present && n1[t].state == 0u8 && n1[t].next_free == 0xFFFF_FFFFu32 by {
            assert(n0[t].retired);
            assert(!n0[t].present);
            assert(n0[t].state == 0u8);
            assert(cm_mark_ok(n1[t], n0[t]));
            assert(n1[t].state == 0u8);
        };
        assert forall|t: int|
            0 <= t < n1.len() && !n1[t].present && !n1[t].retired && n1[t].state == 0u8 implies
            cm_free_has(n1, free_head, t, fuel) by {
            assert(!n0[t].present);
            assert(n1[t].state == 0u8);
            assert(cm_mark_ok(n1[t], n0[t]));
            assert(n0[t].state == 0u8);
            assert(cm_free_has(n0, free_head, t, fuel));
            lemma_mark_free_has(n0, n1, free_head, t, fuel);
        };
    };
}

fn verified_cap_model_revoke_mark(
    nodes: &mut Vec<CapModelNode>,
    slots: &Vec<CapShadowSlot>,
    free_head: u32,
    subtree: &Vec<u32>,
    root: u32,
    keep_root: bool,
) -> (count: u32)
    requires
        cm_inv(old(nodes)@, slots@, free_head),
    ensures
        nodes@.len() == old(nodes)@.len(),
        cm_inv_revoked(nodes@, slots@, free_head),
        forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_mark_ok(nodes@[j], old(nodes)@[j]),
{
    let ghost n0 = nodes@;
    let marked = smros_cap_model_revoke_mark_body!(
        verus_exec_expr, nodes, subtree, root, keep_root, i, count, [
            invariant
                i <= subtree.len(),
                nodes@.len() == n0.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_mark_ok(nodes@[j], n0[j]),
            decreases subtree.len() - i,
        ], [
            let ghost before = nodes@;
            let ghost i0: int = i as int;
            proof {
                assert(i < subtree.len());
                assert forall|j: int| 0 <= j < before.len() implies #[trigger] cm_mark_ok(before[j], n0[j]) by {};
            }
        ], [
            proof {
                assert(i as int == i0 + 1);
                let idx = subtree[i0] as usize;
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_mark_ok(nodes@[j], n0[j]) by {
                    if nodes@[j] == before[j] {
                        assert(cm_mark_ok(before[j], n0[j]));
                    } else {
                        assert(j == idx as int);
                        assert(before[j].state == 1u8 || before[j].state == 3u8);
                        assert(nodes@[j].state == 2u8);
                        assert(cm_mark_ok(before[j], n0[j]));
                    }
                };
            }
        ],
        []
    );
    proof {
        lemma_mark_preserves_revoked(n0, nodes@, slots@, free_head);
    }
    marked
}

pub open spec fn cm_empty_revoked(n: CapModelNode) -> bool {
    n.present && n.state == 2u8 && n.slot_refs == 0 && n.children == 0
}

pub open spec fn cm_pending_free(n: CapModelNode) -> bool {
    n.present && (n.state == 2u8 || n.state == 3u8) && n.slot_refs == 0 && n.children == 0
}

pub open spec fn cm_subtree_has(subtree: Seq<u32>, idx: int) -> bool {
    exists|k: int| 0 <= k < subtree.len() && #[trigger] subtree[k] == idx as u32
}

pub open spec fn cm_children_only(a: CapModelNode, b: CapModelNode) -> bool {
    &&& a.present == b.present
    &&& a.gen == b.gen
    &&& a.retired == b.retired
    &&& a.state == b.state
    &&& a.koid == b.koid
    &&& a.object == b.object
    &&& a.otype == b.otype
    &&& a.rights == b.rights
    &&& a.owner == b.owner
    &&& a.parent == b.parent
    &&& a.first_child == b.first_child
    &&& a.next_sibling == b.next_sibling
    &&& a.prev_sibling == b.prev_sibling
    &&& a.slot_refs == b.slot_refs
    &&& a.depth == b.depth
    &&& a.next_free == b.next_free
    &&& b.children <= a.children
}

/// Nodes that stayed present (or stayed absent) may only lose children.
/// A node that disappeared was already unreferenced and revoked or zombie.
pub open spec fn cm_reclaim_kept(oldn: Seq<CapModelNode>, newn: Seq<CapModelNode>) -> bool {
    &&& oldn.len() == newn.len()
    &&& forall|j: int|
        0 <= j < oldn.len() && !(oldn[j].present && !(#[trigger] newn[j]).present) ==>
        cm_children_only(oldn[j], newn[j])
    &&& forall|j: int|
        0 <= j < oldn.len() && oldn[j].present && !(#[trigger] newn[j]).present ==>
        oldn[j].slot_refs == 0 && (oldn[j].state == 2u8 || oldn[j].state == 3u8)
}

pub closed spec fn cm_reclaim_ok(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
) -> bool {
    &&& cm_i1(nodes)
    &&& cm_i2(nodes)
    &&& cm_shadow_revoked(nodes, slots)
    &&& cm_free_ok(nodes, head)
    &&& cm_counts_ok(nodes, slots)
    &&& forall|i: int|
        0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==>
        cm_state_ok_node(nodes[i]) || (cm_empty_revoked(nodes[i]) && cm_subtree_has(subtree, i))
}

/// `cm_reclaim_ok`, plus one extra pending node at `up` (the ancestor walk).
pub closed spec fn cm_reclaim_at(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
    up: int,
) -> bool {
    &&& cm_i1(nodes)
    &&& cm_i2(nodes)
    &&& cm_shadow_revoked(nodes, slots)
    &&& cm_free_ok(nodes, head)
    &&& cm_counts_ok(nodes, slots)
    &&& forall|i: int|
        0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==>
        cm_state_ok_node(nodes[i])
            || (cm_empty_revoked(nodes[i]) && cm_subtree_has(subtree, i))
            || (i == up && cm_pending_free(nodes[i]))
}

proof fn lemma_inv_revoked_implies_reclaim_ok(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
)
    requires
        cm_inv_revoked(nodes, slots, head),
    ensures
        cm_reclaim_ok(nodes, slots, head, subtree),
{
    reveal(cm_reclaim_ok);
    assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
        cm_state_ok_node(nodes[i]) || (cm_empty_revoked(nodes[i]) && cm_subtree_has(subtree, i)) by {
        assert(nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8);
        assert(nodes[i].state == 1u8 ==> nodes[i].slot_refs > 0);
        assert(nodes[i].state == 3u8 ==> nodes[i].slot_refs == 0 && nodes[i].children > 0);
        assert(nodes[i].state == 2u8 ==> nodes[i].slot_refs > 0 || nodes[i].children > 0);
    };
    assert(cm_counts_ok(nodes, slots));
}

proof fn lemma_reclaim_none_is_inv(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
)
    requires
        cm_reclaim_ok(nodes, slots, head, subtree),
        forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present ==> !cm_empty_revoked(nodes[i]),
    ensures
        cm_inv_revoked(nodes, slots, head),
{
    reveal(cm_reclaim_ok);
    assert(cm_i3(nodes, slots)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies {
            &&& nodes[i].state == 1u8 || nodes[i].state == 2u8 || nodes[i].state == 3u8
            &&& nodes[i].state == 1u8 ==> nodes[i].slot_refs > 0
            &&& nodes[i].state == 3u8 ==> (nodes[i].slot_refs == 0 && nodes[i].children > 0)
            &&& nodes[i].state == 2u8 ==> (nodes[i].slot_refs > 0 || nodes[i].children > 0)
            &&& nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int)
            &&& nodes[i].children as int == cm_child_count(nodes, i, nodes.len() as int)
        } by {
            assert(cm_state_ok_node(nodes[i]));
        };
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            nodes.len() <= 0xFFFF_FFFEusize
            && cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            assert(cm_counts_ok(nodes, slots));
        };
    };
}

proof fn lemma_reclaim_ok_at(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
    up: int,
)
    requires
        cm_reclaim_ok(nodes, slots, head, subtree),
    ensures
        cm_reclaim_at(nodes, slots, head, subtree, up),
{
    reveal(cm_reclaim_ok);
    reveal(cm_reclaim_at);
}

proof fn lemma_reclaim_at_done(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
)
    requires
        nodes.len() <= 0xFFFF_FFFEint,
        cm_reclaim_at(nodes, slots, head, subtree, 0xFFFF_FFFFu32 as int),
    ensures
        cm_reclaim_ok(nodes, slots, head, subtree),
{
    reveal(cm_reclaim_at);
    reveal(cm_reclaim_ok);
    assert(0xFFFF_FFFFu32 as int >= nodes.len());
}

proof fn lemma_no_leaked_revoked(nodes: Seq<CapModelNode>, slots: Seq<CapShadowSlot>, head: u32)
    requires
        cm_inv_revoked(nodes, slots, head),
    ensures
        forall|i: int|
            0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].state == 2u8
                && nodes[i].slot_refs == 0 ==> nodes[i].children > 0,
{
}

proof fn lemma_reclaim_free_index(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    subtree: Seq<u32>,
    victim: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
)
    requires
        cm_reclaim_at(pre_n, pre_s, pre_h, subtree, victim),
        pre_n.len() <= 0xFFFF_FFFEint,
        0 <= victim < pre_n.len(),
        cm_pending_free(pre_n[victim]),
        slots == pre_s,
        nodes.len() == pre_n.len(),
        pre_n[victim].parent as int != victim,
        ({
            let p = pre_n[victim].parent as int;
            &&& (pre_n[victim].parent == 0xFFFF_FFFFu32 ==> forall|j: int|
                0 <= j < pre_n.len() && j != victim ==> nodes[j] == pre_n[j])
            &&& (pre_n[victim].parent != 0xFFFF_FFFFu32 ==> {
                &&& 0 <= p < pre_n.len()
                &&& pre_n[p].children > 0
                &&& nodes[p].children == (pre_n[p].children - 1) as u32
                &&& nodes[p].present == pre_n[p].present
                &&& nodes[p].state == pre_n[p].state
                &&& nodes[p].slot_refs == pre_n[p].slot_refs
                &&& nodes[p].parent == pre_n[p].parent
                &&& nodes[p].depth == pre_n[p].depth
                &&& nodes[p].rights == pre_n[p].rights
                &&& nodes[p].gen == pre_n[p].gen
                &&& nodes[p].retired == pre_n[p].retired
                &&& nodes[p].next_free == pre_n[p].next_free
                &&& nodes[p].koid == pre_n[p].koid
                &&& nodes[p].object == pre_n[p].object
                &&& nodes[p].otype == pre_n[p].otype
                &&& nodes[p].owner == pre_n[p].owner
                &&& nodes[p].first_child == pre_n[p].first_child
                &&& nodes[p].next_sibling == pre_n[p].next_sibling
                &&& nodes[p].prev_sibling == pre_n[p].prev_sibling
                &&& forall|j: int| 0 <= j < pre_n.len() && j != victim && j != p ==> nodes[j] == pre_n[j]
            })
        }),
        pre_n[victim].gen < 0xFFFF_FFFEu32 ==> nodes[victim]
            == cm_cleared_node((pre_n[victim].gen + 1) as u32, false, pre_h) && head == victim as u32,
        pre_n[victim].gen >= 0xFFFF_FFFEu32 ==> nodes[victim]
            == cm_cleared_node(pre_n[victim].gen, true, 0xFFFF_FFFFu32) && head == pre_h,
    ensures
        cm_reclaim_at(nodes, slots, head, subtree, pre_n[victim].parent as int),
        !nodes[victim].present,
{
    reveal(cm_reclaim_at);
    let p = pre_n[victim].parent as int;
    let old_id = cm_id(victim, pre_n[victim].gen);
    assert(old_id != 0);
    assert(pre_n[victim].slot_refs as int == cm_refs(pre_s, old_id, pre_s.len() as int));
    assert(cm_refs(pre_s, old_id, pre_s.len() as int) == 0);
    assert(cm_i1(nodes)) by {
        assert forall|i: int|
            0 <= i < nodes.len() && (#[trigger] nodes[i]).present && nodes[i].parent != 0xFFFF_FFFFu32
            implies
            nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
                && (nodes[i].rights & !nodes[nodes[i].parent as int].rights) == 0 by {
            assert(i != victim);
            assert(nodes[i].parent == pre_n[i].parent);
            assert(nodes[i].rights == pre_n[i].rights);
            assert(pre_n[i].present);
            let q = nodes[i].parent as int;
            if q == victim {
                lemma_child_count_hits(pre_n, victim, i, pre_n.len() as int);
                assert(pre_n[victim].children as int == cm_child_count(pre_n, victim, pre_n.len() as int));
                assert(false);
            }
            assert(nodes[q].present == pre_n[q].present);
            assert(nodes[q].rights == pre_n[q].rights);
        };
    };
    assert(cm_i2(nodes)) by {
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            if nodes[i].parent == 0xFFFF_FFFFu32 {
                nodes[i].depth == 0
            } else {
                nodes[i].parent < nodes.len() && nodes[nodes[i].parent as int].present
                    && nodes[i].depth as int == nodes[nodes[i].parent as int].depth as int + 1
            } by {
            assert(i != victim);
            assert(nodes[i].parent == pre_n[i].parent);
            assert(nodes[i].depth == pre_n[i].depth);
            if nodes[i].parent != 0xFFFF_FFFFu32 {
                let q = nodes[i].parent as int;
                if q == victim {
                    lemma_child_count_hits(pre_n, victim, i, pre_n.len() as int);
                    assert(false);
                }
                assert(nodes[q].present == pre_n[q].present);
                assert(nodes[q].depth == pre_n[q].depth);
            }
        };
    };
    assert(cm_shadow_revoked(nodes, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& j < nodes.len()
            &&& cm_held(nodes[j])
            &&& nodes[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& nodes[j].koid == slots[s].koid
            &&& nodes[j].object == slots[s].object
            &&& nodes[j].otype == slots[s].otype
            &&& nodes[j].rights == slots[s].rights
            &&& nodes[j].owner == slots[s].pid
        } by {
            let j = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(slots == pre_s);
            assert(cm_held(pre_n[j]));
            if j == victim {
                assert(pre_n[j].gen as u64 == slots[s].cap % 0x1_0000_0000u64);
                assert(slots[s].cap == old_id);
                lemma_cm_refs_lower(pre_s, old_id, pre_s.len() as int, s + 1);
                lemma_cm_refs_nonneg(pre_s, old_id, s);
                assert(cm_refs(pre_s, old_id, s + 1) == cm_refs(pre_s, old_id, s) + 1);
                assert(false);
            }
            assert(j != victim);
            assert(nodes[j].present == pre_n[j].present);
            assert(nodes[j].state == pre_n[j].state);
            assert(nodes[j].gen == pre_n[j].gen);
            assert(nodes[j].koid == pre_n[j].koid);
            assert(nodes[j].object == pre_n[j].object);
            assert(nodes[j].otype == pre_n[j].otype);
            assert(nodes[j].rights == pre_n[j].rights);
            assert(nodes[j].owner == pre_n[j].owner);
        };
    };
    assert(cm_counts_ok(nodes, slots)) by {
        assert forall|q: int| 0 <= q < nodes.len() && (#[trigger] nodes[q]).present implies
            nodes[q].children as int == cm_child_count(nodes, q, nodes.len() as int) by {
            lemma_child_count_clear(pre_n, nodes, q, pre_n.len() as int, victim, p);
            if q == p {
                assert(pre_n[q].children > 0);
                assert(nodes[q].children as int == pre_n[q].children as int - 1);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            } else {
                assert(nodes[q].children == pre_n[q].children);
                assert(pre_n[q].children as int == cm_child_count(pre_n, q, pre_n.len() as int));
            }
        };
        assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
            nodes[i].slot_refs as int == cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) by {
            assert(i != victim);
            assert(nodes[i].gen == pre_n[i].gen);
            assert(nodes[i].slot_refs == pre_n[i].slot_refs);
            assert(slots == pre_s);
        };
        assert forall|i: int| 0 <= i < nodes.len() && !(#[trigger] nodes[i]).present implies
            nodes.len() <= 0xFFFF_FFFEusize
            && cm_refs(slots, cm_id(i, nodes[i].gen), slots.len() as int) == 0
            && cm_child_count(nodes, i, nodes.len() as int) == 0 by {
            lemma_child_count_clear(pre_n, nodes, i, pre_n.len() as int, victim, p);
            if i == victim {
                assert(cm_child_count(pre_n, i, pre_n.len() as int) == 0);
                if nodes[i].gen == pre_n[i].gen {
                    assert(slots == pre_s);
                } else {
                    assert(cm_id(i, nodes[i].gen) != 0);
                    lemma_cm_refs_unreferenced_id_revoked(nodes, slots, cm_id(i, nodes[i].gen), slots.len() as int);
                }
            } else {
                assert(!pre_n[i].present);
                assert(nodes[i].gen == pre_n[i].gen);
                assert(slots == pre_s);
            }
        };
    };
    assert forall|j: int| 0 <= j < pre_n.len() && j != victim implies
        pre_n[j].next_free == nodes[j].next_free && pre_n[j].present == nodes[j].present
        && pre_n[j].retired == nodes[j].retired && pre_n[j].state == nodes[j].state by {
        if p != 0xFFFF_FFFFu32 as int && j == p {
        }
    };
    if pre_n[victim].gen >= 0xFFFF_FFFEu32 {
        assert(head == pre_h);
        assert(nodes[victim].retired && !nodes[victim].present && nodes[victim].state == 0u8);
        lemma_free_ok_retire(pre_n, nodes, head, victim);
    } else {
        assert(head == victim as u32);
        assert(!nodes[victim].retired && !nodes[victim].present && nodes[victim].state == 0u8);
        assert(nodes[victim].next_free == pre_h);
        lemma_free_ok_push(pre_n, nodes, pre_h, victim);
    }
    assert(cm_free_ok(nodes, head));
    assert forall|i: int| 0 <= i < nodes.len() && (#[trigger] nodes[i]).present implies
        cm_state_ok_node(nodes[i])
            || (cm_empty_revoked(nodes[i]) && cm_subtree_has(subtree, i))
            || (i == p && cm_pending_free(nodes[i])) by {
        assert(i != victim);
        if p != 0xFFFF_FFFFu32 as int && i == p {
            assert(pre_n[i].children > 0);
            assert(cm_state_ok_node(pre_n[i]));
            assert(nodes[i].state == pre_n[i].state);
            assert(nodes[i].slot_refs == pre_n[i].slot_refs);
            assert(nodes[i].present == pre_n[i].present);
            if cm_state_ok_node(nodes[i]) {
            } else {
                assert(cm_pending_free(nodes[i]));
            }
        } else {
            assert(nodes[i] == pre_n[i]);
        }
    };
    assert(cm_reclaim_at(nodes, slots, head, subtree, p));
}

proof fn lemma_reclaim_cascade_stop(
    pre_n: Seq<CapModelNode>,
    pre_s: Seq<CapShadowSlot>,
    pre_h: u32,
    subtree: Seq<u32>,
    pre_up: int,
    pre_i: int,
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    up: int,
    ci: int,
)
    requires
        cm_reclaim_at(pre_n, pre_s, pre_h, subtree, pre_up),
        cm_cascade_fuel(pre_n, pre_up, pre_i),
        pre_n.len() <= 0xFFFF_FFFEint,
        0 <= pre_up < pre_n.len(),
        !cm_pending_free(pre_n[pre_up]),
        nodes == pre_n,
        slots == pre_s,
        head == pre_h,
        up == 0xFFFF_FFFFu32 as int,
        ci == pre_i + 1,
    ensures
        cm_reclaim_at(nodes, slots, head, subtree, up),
        cm_cascade_fuel(nodes, up, ci),
{
    reveal(cm_reclaim_at);
    assert(pre_up != 0xFFFF_FFFFu32 as int);
    assert(pre_n[pre_up].present);
    assert(pre_i + pre_n[pre_up].depth as int + 1 <= pre_n.len() as int);
    assert(pre_i + 1 <= pre_n.len() as int);
    assert(ci <= nodes.len() as int);
    assert(cm_state_ok_node(pre_n[pre_up]) || (cm_empty_revoked(pre_n[pre_up]) && cm_subtree_has(subtree, pre_up)));
    assert(!cm_empty_revoked(pre_n[pre_up]));
    assert(cm_state_ok_node(pre_n[pre_up]));
    assert(cm_reclaim_at(nodes, slots, head, subtree, up));
    assert(cm_cascade_fuel(nodes, up, ci));
}

fn verified_cap_model_reclaim(
    nodes: &mut Vec<CapModelNode>,
    slots: &Vec<CapShadowSlot>,
    free_head: &mut u32,
    subtree: &Vec<u32>,
    fuel: usize,
) -> (ok: bool)
    requires
        old(nodes).len() <= 0xFFFF_FFFEusize,
        cm_reclaim_ok(old(nodes)@, slots@, *old(free_head), subtree@),
    ensures
        nodes@.len() == old(nodes)@.len(),
        !ok ==> cm_reclaim_ok(nodes@, slots@, *free_head, subtree@),
        ok ==> cm_inv_revoked(nodes@, slots@, *free_head),
        cm_reclaim_kept(old(nodes)@, nodes@),
{
    let ghost n0 = nodes@;
    let ghost h0: u32 = *free_head;
    proof {
        assert(cm_reclaim_kept(n0, nodes@));
    }
    let ok = smros_cap_model_reclaim_body!(
        verus_exec_expr, nodes, free_head, subtree, fuel, reclaim_steps, cursor, victim, progress, corrupt, idx, parent, up,
        [
            invariant
                reclaim_steps <= fuel,
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_reclaim_ok(nodes@, slots@, *free_head, subtree@),
                cm_reclaim_kept(n0, nodes@),
                !progress && !corrupt ==> cm_inv_revoked(nodes@, slots@, *free_head),
            decreases (fuel - reclaim_steps) as int,
        ],
        [
            let ghost n_iter = nodes@;
            let ghost h_iter: u32 = *free_head;
        ],
        [
            invariant
                cursor <= subtree.len(),
                nodes@ == n_iter,
                *free_head == h_iter,
                !corrupt ==> victim.is_none() ==> forall|k: int|
                    0 <= k < cursor as int && (subtree@[k] as int) < nodes@.len() ==>
                    !cm_empty_revoked(nodes@[subtree@[k] as int]),
                match victim {
                    None => true,
                    Some(v) => {
                        let vi = v as int;
                        0 <= vi < nodes@.len() && cm_empty_revoked(nodes@[vi]) && cm_subtree_has(subtree@, vi)
                    },
                },
            decreases (subtree.len() - cursor) as int,
        ],
        [],
        node,
        [
            proof {
                let j = subtree@[cursor as int] as int;
                assert(0 <= j < nodes@.len());
                assert(node.present == nodes@[j].present);
                assert(node.state == nodes@[j].state);
                assert(node.slot_refs == nodes@[j].slot_refs);
                assert(node.children == nodes@[j].children);
            }
        ],
        [
            proof {
                let j = idx as int;
                let k = cursor as int - 1;
                assert(subtree@[k] == idx);
                assert(node.present == nodes@[j].present);
                assert(node.state == nodes@[j].state);
                assert(node.slot_refs == nodes@[j].slot_refs);
                assert(node.children == nodes@[j].children);
                if node.present && node.state == 2u8 && node.slot_refs == 0 && node.children == 0 {
                    assert(cm_empty_revoked(nodes@[j]));
                    assert(cm_subtree_has(subtree@, j)) by {
                        assert(0 <= k < subtree@.len());
                        assert(subtree@[k] == (j as u32));
                    };
                } else {
                    assert(!cm_empty_revoked(nodes@[j]));
                }
            }
        ],
        [
            proof {
                if !corrupt {
                    assert(victim.is_none());
                    assert(cursor == subtree.len());
                    reveal(cm_reclaim_ok);
                    assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
                        !cm_empty_revoked(nodes@[i]) by {
                        if cm_empty_revoked(nodes@[i]) {
                            let k = choose|k: int| 0 <= k < subtree@.len() && subtree@[k] == i as u32;
                            assert((subtree@[k] as int) < nodes@.len());
                            assert(!cm_empty_revoked(nodes@[subtree@[k] as int]));
                            assert(false);
                        }
                    };
                    lemma_reclaim_none_is_inv(nodes@, slots@, *free_head, subtree@);
                }
            }
        ],
        [
            proof {
                let vi = idx as int;
                reveal(cm_reclaim_ok);
                assert(cm_pending_free(n_iter[vi]));
                assert(n_iter[vi].parent as int != vi) by {
                    if n_iter[vi].parent != 0xFFFF_FFFFu32 {
                        assert(n_iter[vi].depth as int == n_iter[n_iter[vi].parent as int].depth as int + 1);
                    }
                };
                if parent != 0xFFFF_FFFFu32 {
                    let p = parent as int;
                    assert(0 <= p < n_iter.len());
                    lemma_child_count_hits(n_iter, p, vi, n_iter.len() as int);
                    assert(n_iter[p].children as int == cm_child_count(n_iter, p, n_iter.len() as int));
                    assert(n_iter[p].children > 0);
                }
            }
        ],
        walk,
        [
            invariant
                walk <= nodes.len(),
                nodes@.len() == n0.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_reclaim_at(nodes@, slots@, *free_head, subtree@, up as int),
                cm_cascade_fuel(nodes@, up as int, walk as int),
                cm_reclaim_kept(n0, nodes@),
            decreases (nodes.len() - walk) as int,
        ],
        [
            let ghost pre_n = nodes@;
            let ghost pre_h: u32 = *free_head;
            let ghost pre_up: int = up as int;
            let ghost pre_i: int = walk as int;
            proof {
                if 0 <= pre_up < pre_n.len() && cm_pending_free(pre_n[pre_up]) {
                    let parent_now = pre_n[pre_up].parent;
                    if parent_now != 0xFFFF_FFFFu32 {
                        let p = parent_now as int;
                        assert(0 <= p < pre_n.len());
                        lemma_child_count_hits(pre_n, p, pre_up, pre_n.len() as int);
                        reveal(cm_reclaim_at);
                        assert(pre_n[p].children > 0);
                    }
                    assert(pre_n[pre_up].parent as int != pre_up);
                }
            }
        ],
        [
            proof {
                if pre_up < 0 || pre_up >= pre_n.len() || !cm_pending_free(pre_n[pre_up]) {
                    assert(0 <= pre_up < pre_n.len());
                    assert(nodes@ == pre_n);
                    assert(*free_head == pre_h);
                    assert(up == 0xFFFF_FFFFu32);
                    lemma_reclaim_cascade_stop(
                        pre_n, slots@, pre_h, subtree@, pre_up, pre_i, nodes@, slots@, *free_head, up as int, walk as int,
                    );
                } else {
                    let p = pre_n[pre_up].parent;
                    assert(p as int != pre_up);
                    if p != 0xFFFF_FFFFu32 {
                        assert(0 <= (p as int) < pre_n.len());
                        assert(pre_n[p as int].children > 0);
                        assert(nodes@[p as int].children == (pre_n[p as int].children - 1) as u32);
                        assert(nodes@[p as int].present == pre_n[p as int].present);
                        assert(nodes@[p as int].state == pre_n[p as int].state);
                        assert(nodes@[p as int].slot_refs == pre_n[p as int].slot_refs);
                        assert(nodes@[p as int].parent == pre_n[p as int].parent);
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(nodes@[p as int].rights == pre_n[p as int].rights);
                        assert(nodes@[p as int].gen == pre_n[p as int].gen);
                        assert(nodes@[p as int].retired == pre_n[p as int].retired);
                        assert(nodes@[p as int].next_free == pre_n[p as int].next_free);
                        assert(nodes@[p as int].koid == pre_n[p as int].koid);
                        assert(nodes@[p as int].object == pre_n[p as int].object);
                        assert(nodes@[p as int].otype == pre_n[p as int].otype);
                        assert(nodes@[p as int].owner == pre_n[p as int].owner);
                        assert(nodes@[p as int].first_child == pre_n[p as int].first_child);
                        assert(nodes@[p as int].next_sibling == pre_n[p as int].next_sibling);
                        assert(nodes@[p as int].prev_sibling == pre_n[p as int].prev_sibling);
                    }
                    assert(pre_n[pre_up].gen < 0xFFFF_FFFEu32 ==> nodes@[pre_up]
                        == cm_cleared_node((pre_n[pre_up].gen + 1) as u32, false, pre_h) && *free_head == pre_up as u32);
                    assert(pre_n[pre_up].gen >= 0xFFFF_FFFEu32 ==> nodes@[pre_up]
                        == cm_cleared_node(pre_n[pre_up].gen, true, 0xFFFF_FFFFu32) && *free_head == pre_h);
                    lemma_reclaim_free_index(
                        pre_n, slots@, pre_h, subtree@, pre_up, nodes@, slots@, *free_head,
                    );
                    if p == 0xFFFF_FFFFu32 {
                        assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    } else {
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(pre_n[pre_up].depth as int == pre_n[p as int].depth as int + 1);
                        assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    }
                }
            }
        ],
        [
            proof {
                if up != 0xFFFF_FFFFu32 {
                    assert(walk >= nodes.len());
                    assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    assert(false);
                }
                lemma_reclaim_at_done(nodes@, slots@, *free_head, subtree@);
            }
        ],
        [
            proof {
                let vi = idx as int;
                let p = parent as int;
                lemma_reclaim_ok_at(n_iter, slots@, h_iter, subtree@, vi);
                if parent != 0xFFFF_FFFFu32 {
                    assert(nodes@[p].children == (n_iter[p].children - 1) as u32);
                    assert(forall|j: int| 0 <= j < n_iter.len() && j != vi && j != p ==> nodes@[j] == n_iter[j]);
                } else {
                    assert(forall|j: int| 0 <= j < n_iter.len() && j != vi ==> nodes@[j] == n_iter[j]);
                }
                assert(n_iter[vi].gen < 0xFFFF_FFFEu32 ==> nodes@[vi]
                    == cm_cleared_node((n_iter[vi].gen + 1) as u32, false, h_iter) && *free_head == idx);
                assert(n_iter[vi].gen >= 0xFFFF_FFFEu32 ==> nodes@[vi]
                    == cm_cleared_node(n_iter[vi].gen, true, 0xFFFF_FFFFu32) && *free_head == h_iter);
                lemma_reclaim_free_index(n_iter, slots@, h_iter, subtree@, vi, nodes@, slots@, *free_head);
                if p == 0xFFFF_FFFFu32 as int {
                    assert(cm_cascade_fuel(nodes@, p, 0));
                } else {
                    lemma_depth_bounded(nodes@, p, Set::<int>::empty());
                    assert((nodes@[p].depth as int) + 1 <= nodes@.len() as int);
                    assert(cm_cascade_fuel(nodes@, p, 0));
                }
            }
        ],
        []
    );
    proof {
        if ok {
            assert(cm_inv_revoked(nodes@, slots@, *free_head));
        } else {
            assert(cm_reclaim_ok(nodes@, slots@, *free_head, subtree@));
        }
        assert(cm_reclaim_kept(n0, nodes@));
    }
    ok
}


pub open spec fn cm_link_ok(link: u32, len: int) -> bool {
    link == 0xFFFF_FFFFu32 || (link as int) < len
}

pub open spec fn cm_link_in_range(n: CapModelNode, len: int) -> bool {
    &&& cm_link_ok(n.first_child, len)
    &&& cm_link_ok(n.next_sibling, len)
    &&& cm_link_ok(n.prev_sibling, len)
}

pub open spec fn cm_except_links(a: CapModelNode, b: CapModelNode) -> bool {
    &&& a.present == b.present
    &&& a.gen == b.gen
    &&& a.retired == b.retired
    &&& a.state == b.state
    &&& a.koid == b.koid
    &&& a.object == b.object
    &&& a.otype == b.otype
    &&& a.rights == b.rights
    &&& a.owner == b.owner
    &&& a.parent == b.parent
    &&& a.children == b.children
    &&& a.slot_refs == b.slot_refs
    &&& a.depth == b.depth
    &&& a.next_free == b.next_free
}

proof fn lemma_links_keep_revoked(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
)
    requires
        oldn.len() == newn.len(),
        forall|j: int| 0 <= j < oldn.len() ==> #[trigger] cm_except_links(oldn[j], newn[j]),
        cm_inv_revoked(oldn, slots, head),
    ensures
        cm_inv_revoked(newn, slots, head),
{
    assert(cm_i1(newn)) by {
        assert forall|i: int|
            0 <= i < newn.len() && (#[trigger] newn[i]).present && newn[i].parent != 0xFFFF_FFFFu32
            implies
            newn[i].parent < newn.len() && newn[newn[i].parent as int].present
                && (newn[i].rights & !newn[newn[i].parent as int].rights) == 0 by {
            assert(cm_except_links(oldn[i], newn[i]));
            let q = newn[i].parent as int;
            assert(cm_except_links(oldn[q], newn[q]));
        };
    };
    assert(cm_i2(newn)) by {
        assert forall|i: int| 0 <= i < newn.len() && (#[trigger] newn[i]).present implies
            if newn[i].parent == 0xFFFF_FFFFu32 {
                newn[i].depth == 0
            } else {
                newn[i].parent < newn.len() && newn[newn[i].parent as int].present
                    && newn[i].depth as int == newn[newn[i].parent as int].depth as int + 1
            } by {
            assert(cm_except_links(oldn[i], newn[i]));
            if newn[i].parent != 0xFFFF_FFFFu32 {
                let q = newn[i].parent as int;
                assert(cm_except_links(oldn[q], newn[q]));
            }
        };
    };
    assert(cm_shadow_revoked(newn, slots)) by {
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            &&& slots[s].cap / 0x1_0000_0000u64 >= 1
            &&& k < newn.len()
            &&& cm_held(newn[k])
            &&& newn[k].gen as u64 == slots[s].cap % 0x1_0000_0000u64
            &&& newn[k].koid == slots[s].koid
            &&& newn[k].object == slots[s].object
            &&& newn[k].otype == slots[s].otype
            &&& newn[k].rights == slots[s].rights
            &&& newn[k].owner == slots[s].pid
        } by {
            let k = (slots[s].cap / 0x1_0000_0000u64) - 1;
            assert(cm_except_links(oldn[k], newn[k]));
        };
    };
    assert(cm_i3(newn, slots)) by {
        assert forall|i: int| 0 <= i < newn.len() && (#[trigger] newn[i]).present implies {
            &&& newn[i].state == 1u8 || newn[i].state == 2u8 || newn[i].state == 3u8
            &&& newn[i].state == 1u8 ==> newn[i].slot_refs > 0
            &&& newn[i].state == 3u8 ==> (newn[i].slot_refs == 0 && newn[i].children > 0)
            &&& newn[i].state == 2u8 ==> (newn[i].slot_refs > 0 || newn[i].children > 0)
            &&& newn[i].slot_refs as int == cm_refs(slots, cm_id(i, newn[i].gen), slots.len() as int)
            &&& newn[i].children as int == cm_child_count(newn, i, newn.len() as int)
        } by {
            assert(cm_except_links(oldn[i], newn[i]));
            assert forall|j: int| 0 <= j < oldn.len() implies
                oldn[j].present == newn[j].present && oldn[j].parent == newn[j].parent by {
                assert(cm_except_links(oldn[j], newn[j]));
            };
            lemma_cm_child_count_same(oldn, newn, i, oldn.len() as int);
            assert(oldn[i].children as int == cm_child_count(oldn, i, oldn.len() as int));
            assert(newn[i].gen == oldn[i].gen);
        };
        assert forall|i: int| 0 <= i < newn.len() && !(#[trigger] newn[i]).present implies
            newn.len() <= 0xFFFF_FFFEusize
            && cm_refs(slots, cm_id(i, newn[i].gen), slots.len() as int) == 0
            && cm_child_count(newn, i, newn.len() as int) == 0 by {
            assert(cm_except_links(oldn[i], newn[i]));
            assert forall|j: int| 0 <= j < oldn.len() implies
                oldn[j].present == newn[j].present && oldn[j].parent == newn[j].parent by {
                assert(cm_except_links(oldn[j], newn[j]));
            };
            lemma_cm_child_count_same(oldn, newn, i, oldn.len() as int);
        };
        assert forall|s: int| 0 <= s < slots.len() && (#[trigger] slots[s]).cap != 0 implies
            slots[s].cap / 0x1_0000_0000u64 >= 1 && slots[s].cap / 0x1_0000_0000u64 <= newn.len() by {
        };
    };
    let fuel = (oldn.len() as int) + 1;
    assert forall|j: int| 0 <= j < oldn.len() implies
        oldn[j].next_free == newn[j].next_free && oldn[j].present == newn[j].present
            && oldn[j].retired == newn[j].retired && oldn[j].state == newn[j].state by {
        assert(cm_except_links(oldn[j], newn[j]));
    };
    lemma_mark_free_chain(oldn, newn, head, fuel, Set::<int>::empty());
    assert(cm_free_ok(newn, head)) by {
        assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).present implies
            newn[t].next_free == 0xFFFF_FFFFu32 && !newn[t].retired by {
            assert(cm_except_links(oldn[t], newn[t]));
        };
        assert forall|t: int| 0 <= t < newn.len() && (#[trigger] newn[t]).retired implies
            !newn[t].present && newn[t].state == 0u8 && newn[t].next_free == 0xFFFF_FFFFu32 by {
            assert(cm_except_links(oldn[t], newn[t]));
        };
        assert forall|t: int|
            0 <= t < newn.len() && !newn[t].present && !newn[t].retired && newn[t].state == 0u8
            implies cm_free_has(newn, head, t, fuel) by {
            assert(cm_except_links(oldn[t], newn[t]));
            assert(cm_free_has(oldn, head, t, fuel));
            lemma_mark_free_has(oldn, newn, head, t, fuel);
        };
    };
}

fn verified_cap_model_rebuild(nodes: &mut Vec<CapModelNode>, slots: &Vec<CapShadowSlot>, free_head: u32)
    requires
        cm_inv_revoked(old(nodes)@, slots@, free_head),
    ensures
        nodes@.len() == old(nodes)@.len(),
        cm_inv_revoked(nodes@, slots@, free_head),
        forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_except_links(old(nodes)@[j], nodes@[j]),
{
    let ghost start = nodes@;
    smros_cap_arena_rebuild_call!(
        verus_exec_expr, nodes, ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == start.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_except_links(start[j], nodes@[j]),
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost i0: int = ri as int;
            proof {
                assert(ri < nodes.len());
            }
        ], [
            proof {
                assert(ri as int == i0 + 1);
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_except_links(start[j], nodes@[j]) by {
                    if j == i0 {
                        assert(cm_except_links(start[j], before[j]));
                    } else {
                        assert(nodes@[j] == before[j]);
                    }
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == start.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_except_links(start[j], nodes@[j]),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j0: int = rj as int;
            proof {
                assert(rj < nodes.len());
            }
        ], [], [], [
            proof {
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_except_links(start[j], nodes@[j]) by {
                    assert(cm_except_links(start[j], before[j]));
                    if nodes@[j] != before[j] {
                        assert(nodes@[j].present == before[j].present);
                        assert(nodes@[j].gen == before[j].gen);
                        assert(nodes@[j].retired == before[j].retired);
                        assert(nodes@[j].state == before[j].state);
                        assert(nodes@[j].parent == before[j].parent);
                        assert(nodes@[j].children == before[j].children);
                        assert(nodes@[j].slot_refs == before[j].slot_refs);
                        assert(nodes@[j].next_free == before[j].next_free);
                        assert(nodes@[j].rights == before[j].rights);
                        assert(nodes@[j].owner == before[j].owner);
                        assert(nodes@[j].depth == before[j].depth);
                        assert(nodes@[j].koid == before[j].koid);
                        assert(nodes@[j].object == before[j].object);
                        assert(nodes@[j].otype == before[j].otype);
                    }
                };
            }
        ]
    );
    proof {
        lemma_links_keep_revoked(start, nodes@, slots@, free_head);
    }
}

/// Number of present nodes.
pub open spec fn cm_present_count(nodes: Seq<CapModelNode>) -> int
    decreases nodes.len(),
{
    if nodes.len() == 0 {
        0
    } else {
        cm_present_count(nodes.drop_last()) + if nodes.last().present {
            1int
        } else {
            0int
        }
    }
}

proof fn lemma_present_count_extend(nodes: Seq<CapModelNode>, i: int)
    requires
        0 <= i < nodes.len(),
    ensures
        cm_present_count(nodes.subrange(0, i + 1)) == cm_present_count(nodes.subrange(0, i))
            + if nodes[i].present {
            1int
        } else {
            0int
        },
{
    let pre = nodes.subrange(0, i);
    let ext = nodes.subrange(0, i + 1);
    assert(ext =~= pre.push(nodes[i]));
    assert(ext.drop_last() =~= pre);
    assert(ext.last() == nodes[i]);
}

proof fn lemma_present_count_same(a: Seq<CapModelNode>, b: Seq<CapModelNode>)
    requires
        a.len() == b.len(),
        forall|j: int| 0 <= j < a.len() ==> (#[trigger] a[j]).present == b[j].present,
    ensures
        cm_present_count(a) == cm_present_count(b),
    decreases a.len(),
{
    if a.len() > 0 {
        assert forall|j: int| 0 <= j < a.len() - 1 implies (#[trigger] a.drop_last()[j]).present
            == b.drop_last()[j].present by {
            assert(a.drop_last()[j] == a[j]);
            assert(b.drop_last()[j] == b[j]);
        };
        lemma_present_count_same(a.drop_last(), b.drop_last());
        assert(a.last().present == b[a.len() - 1].present);
        assert(b.last().present == b[b.len() - 1].present);
    }
}

/// `!ok` from reclaim still meets `cm_reclaim_ok`, and some present node is empty and revoked.
pub open spec fn cm_corrupt_kept(
    nodes: Seq<CapModelNode>,
    slots: Seq<CapShadowSlot>,
    head: u32,
    subtree: Seq<u32>,
) -> bool {
    &&& cm_reclaim_ok(nodes, slots, head, subtree)
    &&& exists|i: int|
        0 <= i < nodes.len() && (#[trigger] nodes[i]).present && cm_empty_revoked(nodes[i])
}

/// Outside `subtree`, only `first_child`, `next_sibling`, and `prev_sibling` may differ.
pub open spec fn cm_outside_kept(
    oldn: Seq<CapModelNode>,
    newn: Seq<CapModelNode>,
    subtree: Seq<u32>,
) -> bool {
    &&& oldn.len() == newn.len()
    &&& forall|j: int|
        0 <= j < oldn.len() && !cm_subtree_has(subtree, j) ==> #[trigger] cm_except_links(
            oldn[j],
            newn[j],
        )
}

fn verified_cap_arena_recompute_used(nodes: &Vec<CapModelNode>, used_out: &mut usize)
    ensures
        *used_out as int == cm_present_count(nodes@),
        *used_out <= nodes.len(),
        nodes@.len() == 0 ==> cm_present_count(nodes@) == 0,
        nodes@.len() > 0 ==> cm_present_count(nodes@) == cm_present_count(nodes@.drop_last())
            + if nodes@.last().present {
            1int
        } else {
            0int
        },
{
    let ghost n0 = nodes@;
    proof {
        assert(cm_present_count(n0.subrange(0, 0)) == 0);
    }
    let used = smros_cap_arena_recompute_used_body!(
        verus_exec_expr, nodes, used, index, [
            invariant
                index <= nodes.len(),
                used <= index,
                nodes@ == n0,
                used as int == cm_present_count(nodes@.subrange(0, index as int)),
            decreases nodes.len() - index,
        ], [
            let ghost i0: int = index as int;
            let ghost u0: int = used as int;
            proof {
                assert(index < nodes.len());
                assert(used <= index);
                assert(used < usize::MAX);
            }
        ], [
            proof {
                assert(index as int == i0 + 1);
                lemma_present_count_extend(nodes@, i0);
                if nodes@[i0].present {
                    assert(used as int == u0 + 1);
                } else {
                    assert(used as int == u0);
                }
                assert(used as int == cm_present_count(nodes@.subrange(0, index as int)));
                assert(used <= index);
            }
        ]
    );
    *used_out = used;
    proof {
        assert(nodes@.subrange(0, nodes@.len() as int) =~= nodes@);
        assert(used as int == cm_present_count(nodes@));
        assert(used <= nodes.len());
        if nodes@.len() == 0 {
            assert(cm_present_count(nodes@) == 0);
        } else {
            assert(nodes@.drop_last().push(nodes@.last()) =~= nodes@);
            assert(cm_present_count(nodes@) == cm_present_count(nodes@.drop_last()) + if nodes@.last().present {
                1int
            } else {
                0int
            });
        }
    }
}

fn verified_cap_arena_op_revoke(
    nodes: &mut Vec<CapModelNode>,
    slots: &Vec<CapShadowSlot>,
    free_head: &mut u32,
    subtree: &Vec<u32>,
    root: u32,
    keep_root: bool,
    used_out: &mut usize,
) -> (ok: bool)
    requires
        cm_inv(old(nodes)@, slots@, *old(free_head)),
        old(nodes).len() <= 0xFFFF_FFFEusize,
        forall|k: int| 0 <= k < subtree@.len() ==> (subtree@[k] as int) < old(nodes)@.len(),
    ensures
        nodes@.len() == old(nodes)@.len(),
        // `slots` is a shared reference, so the slot vector cannot change.
        // `free_head` moves only inside reclaim, which frees nothing here.
        *free_head == *old(free_head),
        ok,
        ok ==> cm_inv_revoked(nodes@, slots@, *free_head),
        ok ==> !cm_corrupt_kept(nodes@, slots@, *free_head, subtree@),
        !ok ==> cm_corrupt_kept(nodes@, slots@, *free_head, subtree@),
        cm_outside_kept(old(nodes)@, nodes@, subtree@),
        !ok ==> cm_outside_kept(old(nodes)@, nodes@, subtree@),
        ok ==> forall|k: int|
            0 <= k < subtree@.len() && (subtree@[k] as int) < nodes@.len()
                && !(keep_root && subtree@[k] == root) ==> !nodes@[subtree@[k] as int].present
                || nodes@[subtree@[k] as int].state == 2u8,
        *used_out as int == cm_present_count(nodes@),
        *used_out <= nodes@.len(),
{
    let ghost n0 = nodes@;
    let ghost h0: u32 = *free_head;
    let marked = smros_cap_model_revoke_mark_body!(
        verus_exec_expr, nodes, subtree, root, keep_root, i, count, [
            invariant
                i <= subtree.len(),
                nodes@.len() == n0.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_mark_ok(nodes@[j], n0[j]),
                forall|j: int|
                    0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) ==> nodes@[j] == n0[j],
                forall|k: int| 0 <= k < subtree@.len() ==> (subtree@[k] as int) < nodes@.len(),
                forall|t: int|
                    0 <= t < i as int && (subtree@[t] as int) < nodes@.len()
                        && !(keep_root && subtree@[t] == root)
                    ==> nodes@[subtree@[t] as int].state != 1u8 && nodes@[subtree@[t] as int].state != 3u8,
            decreases subtree.len() - i,
        ], [
            let ghost before = nodes@;
            let ghost i0: int = i as int;
            proof {
                assert(i < subtree.len());
            }
        ], [
            proof {
                assert(i as int == i0 + 1);
                let idx = subtree[i0] as usize;
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_mark_ok(nodes@[j], n0[j]) by {
                    if nodes@[j] == before[j] {
                        assert(cm_mark_ok(before[j], n0[j]));
                    } else {
                        assert(j == idx as int);
                        assert(before[j].state == 1u8 || before[j].state == 3u8);
                        assert(nodes@[j].state == 2u8);
                        assert(cm_mark_ok(before[j], n0[j]));
                    }
                };
                assert forall|t: int|
                    0 <= t < i as int && (subtree@[t] as int) < nodes@.len()
                        && !(keep_root && subtree@[t] == root)
                    implies nodes@[subtree@[t] as int].state != 1u8 && nodes@[subtree@[t] as int].state != 3u8 by {
                    let id = subtree@[t] as int;
                    if id < nodes@.len() && !(keep_root && subtree@[t] == root) {
                        if nodes@[id] != before[id] {
                            assert(nodes@[id].state == 2u8);
                        } else if t < i0 {
                            assert(before[id].state != 1u8 && before[id].state != 3u8);
                        } else {
                            assert(before[id].state != 1u8 && before[id].state != 3u8);
                            assert(nodes@[id].state == before[id].state);
                        }
                    }
                };
                assert(cm_subtree_has(subtree@, idx as int)) by {
                    assert(subtree@[i0] == idx);
                };
                assert forall|j: int|
                    0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) implies nodes@[j] == n0[j] by {
                    if nodes@[j] != before[j] {
                        assert(j == idx as int);
                        assert(cm_subtree_has(subtree@, j));
                    } else {
                        assert(before[j] == n0[j]);
                    }
                };
                assert forall|k: int| 0 <= k < subtree@.len() implies (subtree@[k] as int) < nodes@.len() by {
                    assert((subtree@[k] as int) < n0.len());
                    assert(nodes@.len() == n0.len());
                };
            }
        ],
        [
            proof {
                assert(i == subtree.len());
                assert forall|t: int|
                    0 <= t < subtree@.len() && (subtree@[t] as int) < nodes@.len()
                        && !(keep_root && subtree@[t] == root)
                    implies nodes@[subtree@[t] as int].state != 1u8
                        && nodes@[subtree@[t] as int].state != 3u8 by {};
            }
        ]
    );
    proof {
        lemma_mark_preserves_revoked(n0, nodes@, slots@, *free_head);
        assert(*free_head == h0);
        assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
            !cm_empty_revoked(nodes@[i]) by {
            assert(nodes@[i].state == 2u8 ==> nodes@[i].slot_refs > 0 || nodes@[i].children > 0);
        };
        assert forall|j: int|
            0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) implies nodes@[j] == n0[j] by {};
        assert forall|k: int| 0 <= k < subtree@.len() implies (subtree@[k] as int) < nodes@.len() by {};
    }
    let ghost marked_nodes = nodes@;
    let ghost n_rec = nodes@;
    proof {
        assert(nodes@.len() == n0.len());
        assert(nodes@.len() <= 0xFFFF_FFFEusize);
        lemma_inv_revoked_implies_reclaim_ok(nodes@, slots@, *free_head, subtree@);
        assert(cm_reclaim_ok(nodes@, slots@, *free_head, subtree@));
        assert(cm_reclaim_kept(n_rec, nodes@));
    }
    let len = nodes.len();
    let fuel = if len == 0 {
        1
    } else if len > (usize::MAX / 2) {
        usize::MAX
    } else {
        len * 2
    };
    proof {
        assert(fuel >= 1) by {
            if len == 0 {
                assert(fuel == 1);
            } else if len > (usize::MAX / 2) {
                assert(fuel == usize::MAX);
            } else {
                assert(len >= 1);
                assert(fuel == len * 2);
            }
        };
    }
    let reclaimed = smros_cap_model_reclaim_body!(
        verus_exec_expr, nodes, free_head, subtree, fuel, reclaim_steps, cursor, victim, progress, corrupt, idx, parent, up,
        [
            invariant
                reclaim_steps <= fuel,
                fuel >= 1,
                !corrupt,
                progress ==> reclaim_steps == 0,
                nodes@ == n_rec,
                *free_head == h0,
                nodes@.len() == n_rec.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_reclaim_ok(nodes@, slots@, *free_head, subtree@),
                cm_reclaim_kept(n_rec, nodes@),
                forall|i: int|
                    0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present ==> !cm_empty_revoked(nodes@[i]),
                forall|j: int|
                    0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) ==> nodes@[j] == n0[j],
                forall|k: int| 0 <= k < subtree@.len() ==> (subtree@[k] as int) < nodes@.len(),
                !progress && !corrupt ==> cm_inv_revoked(nodes@, slots@, *free_head),
            decreases (fuel - reclaim_steps) as int,
        ],
        [
            let ghost n_iter = nodes@;
            let ghost h_iter: u32 = *free_head;
        ],
        [
            invariant
                cursor <= subtree.len(),
                nodes@ == n_iter,
                *free_head == h_iter,
                !corrupt,
                victim.is_none(),
                forall|k: int| 0 <= k < subtree@.len() ==> (subtree@[k] as int) < nodes@.len(),
                forall|i: int|
                    0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present ==> !cm_empty_revoked(nodes@[i]),
                !corrupt ==> victim.is_none() ==> forall|k: int|
                    0 <= k < cursor as int && (subtree@[k] as int) < nodes@.len() ==>
                    !cm_empty_revoked(nodes@[subtree@[k] as int]),
                match victim {
                    None => true,
                    Some(v) => {
                        let vi = v as int;
                        0 <= vi < nodes@.len() && cm_empty_revoked(nodes@[vi]) && cm_subtree_has(subtree@, vi)
                    },
                },
            decreases (subtree.len() - cursor) as int,
        ],
        [],
        node,
        [
            proof {
                let j = subtree@[cursor as int] as int;
                assert(0 <= j < nodes@.len());
                assert(node.present == nodes@[j].present);
                assert(node.state == nodes@[j].state);
                assert(node.slot_refs == nodes@[j].slot_refs);
                assert(node.children == nodes@[j].children);
                assert(!cm_empty_revoked(nodes@[j]));
                assert(!(node.present && node.state == 2u8 && node.slot_refs == 0 && node.children == 0));
            }
        ],
        [
            proof {
                let j = idx as int;
                let k = cursor as int - 1;
                assert(subtree@[k] == idx);
                assert(node.present == nodes@[j].present);
                assert(node.state == nodes@[j].state);
                assert(node.slot_refs == nodes@[j].slot_refs);
                assert(node.children == nodes@[j].children);
                assert(!(node.present && node.state == 2u8 && node.slot_refs == 0 && node.children == 0));
                assert(victim.is_none());
                if node.present && node.state == 2u8 && node.slot_refs == 0 && node.children == 0 {
                    assert(cm_empty_revoked(nodes@[j]));
                    assert(cm_subtree_has(subtree@, j)) by {
                        assert(0 <= k < subtree@.len());
                        assert(subtree@[k] == (j as u32));
                    };
                } else {
                    assert(!cm_empty_revoked(nodes@[j]));
                }
            }
        ],
        [
            proof {
                if !corrupt {
                    assert(victim.is_none());
                    assert(cursor == subtree.len());
                    reveal(cm_reclaim_ok);
                    assert forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present implies
                        !cm_empty_revoked(nodes@[i]) by {
                        if cm_empty_revoked(nodes@[i]) {
                            let k = choose|k: int| 0 <= k < subtree@.len() && subtree@[k] == i as u32;
                            assert((subtree@[k] as int) < nodes@.len());
                            assert(!cm_empty_revoked(nodes@[subtree@[k] as int]));
                            assert(false);
                        }
                    };
                    lemma_reclaim_none_is_inv(nodes@, slots@, *free_head, subtree@);
                }
            }
        ],
        [
            proof {
                let vi = idx as int;
                reveal(cm_reclaim_ok);
                assert(cm_pending_free(n_iter[vi]));
                assert(n_iter[vi].parent as int != vi) by {
                    if n_iter[vi].parent != 0xFFFF_FFFFu32 {
                        assert(n_iter[vi].depth as int == n_iter[n_iter[vi].parent as int].depth as int + 1);
                    }
                };
                if parent != 0xFFFF_FFFFu32 {
                    let p = parent as int;
                    assert(0 <= p < n_iter.len());
                    lemma_child_count_hits(n_iter, p, vi, n_iter.len() as int);
                    assert(n_iter[p].children as int == cm_child_count(n_iter, p, n_iter.len() as int));
                    assert(n_iter[p].children > 0);
                }
            }
        ],
        walk,
        [
            invariant
                walk <= nodes.len(),
                nodes@.len() == n_rec.len(),
                nodes@.len() <= 0xFFFF_FFFEusize,
                cm_reclaim_at(nodes@, slots@, *free_head, subtree@, up as int),
                cm_cascade_fuel(nodes@, up as int, walk as int),
                cm_reclaim_kept(n_rec, nodes@),
            decreases (nodes.len() - walk) as int,
        ],
        [
            let ghost pre_n = nodes@;
            let ghost pre_h: u32 = *free_head;
            let ghost pre_up: int = up as int;
            let ghost pre_i: int = walk as int;
            proof {
                if 0 <= pre_up < pre_n.len() && cm_pending_free(pre_n[pre_up]) {
                    let parent_now = pre_n[pre_up].parent;
                    if parent_now != 0xFFFF_FFFFu32 {
                        let p = parent_now as int;
                        assert(0 <= p < pre_n.len());
                        lemma_child_count_hits(pre_n, p, pre_up, pre_n.len() as int);
                        reveal(cm_reclaim_at);
                        assert(pre_n[p].children > 0);
                    }
                    assert(pre_n[pre_up].parent as int != pre_up);
                }
            }
        ],
        [
            proof {
                if pre_up < 0 || pre_up >= pre_n.len() || !cm_pending_free(pre_n[pre_up]) {
                    assert(0 <= pre_up < pre_n.len());
                    assert(nodes@ == pre_n);
                    assert(*free_head == pre_h);
                    assert(up == 0xFFFF_FFFFu32);
                    lemma_reclaim_cascade_stop(
                        pre_n, slots@, pre_h, subtree@, pre_up, pre_i, nodes@, slots@, *free_head, up as int, walk as int,
                    );
                } else {
                    let p = pre_n[pre_up].parent;
                    assert(p as int != pre_up);
                    if p != 0xFFFF_FFFFu32 {
                        assert(0 <= (p as int) < pre_n.len());
                        assert(pre_n[p as int].children > 0);
                        assert(nodes@[p as int].children == (pre_n[p as int].children - 1) as u32);
                        assert(nodes@[p as int].present == pre_n[p as int].present);
                        assert(nodes@[p as int].state == pre_n[p as int].state);
                        assert(nodes@[p as int].slot_refs == pre_n[p as int].slot_refs);
                        assert(nodes@[p as int].parent == pre_n[p as int].parent);
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(nodes@[p as int].rights == pre_n[p as int].rights);
                        assert(nodes@[p as int].gen == pre_n[p as int].gen);
                        assert(nodes@[p as int].retired == pre_n[p as int].retired);
                        assert(nodes@[p as int].next_free == pre_n[p as int].next_free);
                        assert(nodes@[p as int].koid == pre_n[p as int].koid);
                        assert(nodes@[p as int].object == pre_n[p as int].object);
                        assert(nodes@[p as int].otype == pre_n[p as int].otype);
                        assert(nodes@[p as int].owner == pre_n[p as int].owner);
                        assert(nodes@[p as int].first_child == pre_n[p as int].first_child);
                        assert(nodes@[p as int].next_sibling == pre_n[p as int].next_sibling);
                        assert(nodes@[p as int].prev_sibling == pre_n[p as int].prev_sibling);
                    }
                    assert(pre_n[pre_up].gen < 0xFFFF_FFFEu32 ==> nodes@[pre_up]
                        == cm_cleared_node((pre_n[pre_up].gen + 1) as u32, false, pre_h) && *free_head == pre_up as u32);
                    assert(pre_n[pre_up].gen >= 0xFFFF_FFFEu32 ==> nodes@[pre_up]
                        == cm_cleared_node(pre_n[pre_up].gen, true, 0xFFFF_FFFFu32) && *free_head == pre_h);
                    lemma_reclaim_free_index(
                        pre_n, slots@, pre_h, subtree@, pre_up, nodes@, slots@, *free_head,
                    );
                    if p == 0xFFFF_FFFFu32 {
                        assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    } else {
                        assert(nodes@[p as int].depth == pre_n[p as int].depth);
                        assert(pre_n[pre_up].depth as int == pre_n[p as int].depth as int + 1);
                        assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    }
                }
            }
        ],
        [
            proof {
                if up != 0xFFFF_FFFFu32 {
                    assert(walk >= nodes.len());
                    assert(cm_cascade_fuel(nodes@, up as int, walk as int));
                    assert(false);
                }
                lemma_reclaim_at_done(nodes@, slots@, *free_head, subtree@);
            }
        ],
        [
            proof {
                let vi = idx as int;
                let p = parent as int;
                lemma_reclaim_ok_at(n_iter, slots@, h_iter, subtree@, vi);
                if parent != 0xFFFF_FFFFu32 {
                    assert(nodes@[p].children == (n_iter[p].children - 1) as u32);
                    assert(forall|j: int| 0 <= j < n_iter.len() && j != vi && j != p ==> nodes@[j] == n_iter[j]);
                } else {
                    assert(forall|j: int| 0 <= j < n_iter.len() && j != vi ==> nodes@[j] == n_iter[j]);
                }
                assert(n_iter[vi].gen < 0xFFFF_FFFEu32 ==> nodes@[vi]
                    == cm_cleared_node((n_iter[vi].gen + 1) as u32, false, h_iter) && *free_head == idx);
                assert(n_iter[vi].gen >= 0xFFFF_FFFEu32 ==> nodes@[vi]
                    == cm_cleared_node(n_iter[vi].gen, true, 0xFFFF_FFFFu32) && *free_head == h_iter);
                lemma_reclaim_free_index(n_iter, slots@, h_iter, subtree@, vi, nodes@, slots@, *free_head);
                if p == 0xFFFF_FFFFu32 as int {
                    assert(cm_cascade_fuel(nodes@, p, 0));
                } else {
                    lemma_depth_bounded(nodes@, p, Set::<int>::empty());
                    assert((nodes@[p].depth as int) + 1 <= nodes@.len() as int);
                    assert(cm_cascade_fuel(nodes@, p, 0));
                }
            }
        ],
        [
            proof {
                assert(!corrupt);
                assert(progress ==> reclaim_steps == 0);
                assert(fuel >= 1);
                if progress {
                    assert(reclaim_steps == 0);
                    assert(reclaim_steps < fuel);
                    assert(false);
                }
                assert(!progress);
            }
        ]
    );
    proof {
        assert(reclaimed);
    }
    if !reclaimed {
        proof {
            assert(cm_reclaim_ok(nodes@, slots@, *free_head, subtree@));
            assert(exists|i: int|
                0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present && cm_empty_revoked(nodes@[i]));
            assert(cm_corrupt_kept(nodes@, slots@, *free_head, subtree@));
            assert forall|j: int|
                0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) implies #[trigger] cm_except_links(
                n0[j],
                nodes@[j],
            ) by {
                assert(nodes@[j] == n0[j]);
            };
            assert(cm_outside_kept(n0, nodes@, subtree@));
        }
        verified_cap_arena_recompute_used(nodes, used_out);
        return false;
    }
    proof {
        assert(cm_inv_revoked(nodes@, slots@, *free_head));
        reveal(cm_reclaim_ok);
        assert(forall|i: int| 0 <= i < nodes@.len() && (#[trigger] nodes@[i]).present ==> !cm_empty_revoked(nodes@[i]));
        assert(!cm_corrupt_kept(nodes@, slots@, *free_head, subtree@));
        assert(nodes@ == n_rec);
        assert(*free_head == h0);
        assert(cm_reclaim_kept(marked_nodes, nodes@));
    }
    let ghost reclaimed_nodes = nodes@;
    let head_now: u32 = *free_head;
    verified_cap_arena_recompute_used(nodes, used_out);
    proof {
        assert(nodes@ == reclaimed_nodes);
        assert(*used_out as int == cm_present_count(nodes@));
    }
    let ghost start = nodes@;
    smros_cap_arena_rebuild_call!(
        verus_exec_expr, nodes, ri, [
            invariant
                ri <= nodes.len(),
                nodes@.len() == start.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_except_links(start[j], nodes@[j]),
            decreases nodes.len() - ri,
        ], [
            let ghost before = nodes@;
            let ghost i0: int = ri as int;
            proof {
                assert(ri < nodes.len());
            }
        ], [
            proof {
                assert(ri as int == i0 + 1);
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_except_links(start[j], nodes@[j]) by {
                    if j == i0 {
                        assert(cm_except_links(start[j], before[j]));
                    } else {
                        assert(nodes@[j] == before[j]);
                    }
                };
            }
        ], rj, parent, old_first, [
            invariant
                rj <= nodes.len(),
                nodes@.len() == start.len(),
                forall|j: int| 0 <= j < nodes@.len() ==> #[trigger] cm_except_links(start[j], nodes@[j]),
            decreases nodes.len() - rj,
        ], [
            let ghost before = nodes@;
            let ghost j0: int = rj as int;
            proof {
                assert(rj < nodes.len());
            }
        ], [], [], [
            proof {
                assert forall|j: int| 0 <= j < nodes@.len() implies #[trigger] cm_except_links(start[j], nodes@[j]) by {
                    assert(cm_except_links(start[j], before[j]));
                    if nodes@[j] != before[j] {
                        assert(nodes@[j].present == before[j].present);
                        assert(nodes@[j].gen == before[j].gen);
                        assert(nodes@[j].retired == before[j].retired);
                        assert(nodes@[j].state == before[j].state);
                        assert(nodes@[j].parent == before[j].parent);
                        assert(nodes@[j].children == before[j].children);
                        assert(nodes@[j].slot_refs == before[j].slot_refs);
                        assert(nodes@[j].next_free == before[j].next_free);
                        assert(nodes@[j].rights == before[j].rights);
                        assert(nodes@[j].owner == before[j].owner);
                        assert(nodes@[j].depth == before[j].depth);
                        assert(nodes@[j].koid == before[j].koid);
                        assert(nodes@[j].object == before[j].object);
                        assert(nodes@[j].otype == before[j].otype);
                    }
                };
            }
        ]
    );
    proof {
        lemma_links_keep_revoked(start, nodes@, slots@, head_now);
        assert(cm_inv_revoked(nodes@, slots@, *free_head));
        assert forall|k: int|
            0 <= k < subtree@.len() && (subtree@[k] as int) < nodes@.len()
                && !(keep_root && subtree@[k] == root)
            implies !nodes@[subtree@[k] as int].present || nodes@[subtree@[k] as int].state == 2u8 by {
            let idx = subtree@[k] as int;
            assert(cm_except_links(reclaimed_nodes[idx], nodes@[idx]));
            assert(cm_reclaim_kept(marked_nodes, reclaimed_nodes));
            assert(cm_mark_ok(marked_nodes[idx], n0[idx]));
            if reclaimed_nodes[idx].present {
                assert(cm_children_only(marked_nodes[idx], reclaimed_nodes[idx]));
                assert(marked_nodes[idx].state != 1u8 && marked_nodes[idx].state != 3u8);
                assert(nodes@[idx].state != 1u8 && nodes@[idx].state != 3u8);
                assert(nodes@[idx].state == 1u8 || nodes@[idx].state == 2u8 || nodes@[idx].state == 3u8);
                assert(nodes@[idx].state == 2u8);
            }
        };
        assert(marked == marked);
        assert forall|j: int| 0 <= j < nodes@.len() implies (#[trigger] nodes@[j]).present
            == reclaimed_nodes[j].present by {
            assert(cm_except_links(reclaimed_nodes[j], nodes@[j]));
        };
        lemma_present_count_same(reclaimed_nodes, nodes@);
        assert(*used_out as int == cm_present_count(reclaimed_nodes));
        assert(*used_out as int == cm_present_count(nodes@));
        assert(*used_out <= nodes@.len());
        assert forall|j: int|
            0 <= j < nodes@.len() && !cm_subtree_has(subtree@, j) implies #[trigger] cm_except_links(
            n0[j],
            nodes@[j],
        ) by {
            assert(reclaimed_nodes[j] == n0[j]);
            assert(cm_except_links(reclaimed_nodes[j], nodes@[j]));
        };
        assert(cm_outside_kept(n0, nodes@, subtree@));
        assert(*free_head == head_now);
        assert(*free_head == h0);
    }
    true
}

fn verified_cap_model_cascade_step(
    nodes: &mut Vec<CapModelNode>,
    free_head: &mut u32,
    mut up: u32,
)
    requires
        up == 0xFFFF_FFFFu32,
    ensures
        up == 0xFFFF_FFFFu32,
{
    smros_cap_model_cascade_body!(verus_exec_expr, nodes, free_head, up);
}

} // verus!
