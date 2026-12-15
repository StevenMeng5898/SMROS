// Decision macros for close failure and CapError mapping.
// Included by the kernel and by the Verus harness. No proof syntax.

// A non-zero cap may leave the handle table only after the arena close
// succeeds. CAP_NONE has no arena node, so the handle close is enough.
/// Shared close-slot decision. `Err` from `cap_close` is `arena_ok == false`,
/// and that must not drop the process-handle slot.
macro_rules! smros_close_slot_arena_ok {
    ($cap:expr, $arena_ok:expr) => {
        smros_cap_close_slot_policy_body!($cap, $arena_ok)
    };
}

macro_rules! smros_cap_close_slot_policy_body {
    ($cap:expr, $arena_ok:expr) => {{
        if $cap == 0 {
            true
        } else {
            $arena_ok
        }
    }};
}

// Syscall close_slot and the host test expand this same body. `$close` is
// `cap_close` in the kernel and the host arena stand-in in the test.
#[allow(unused_macros)]
macro_rules! smros_process_close_slot_body {
    ($handles:expr, $handle:expr, $close:path) => {{
        let value = $handles
            .lookup($handle)
            .copied()
            .ok_or(HandleNamespaceError::Invalid)?;
        $handles.close_slot_with_arena($handle, value.cap, |cap| {
            smros_close_slot_arena_ok!(cap, $close(cap).is_ok())
        })
    }};
}

// CapError tag: 0 NoMemory, 2 AccessDenied, anything else a bad handle.
// Namespace tag: 2 AccessDenied, 3 Full, 4 Invalid.
macro_rules! smros_cap_error_namespace_body {
    ($tag:expr) => {{
        if $tag == 2u8 {
            2u8
        } else if $tag == 0u8 {
            3u8
        } else {
            4u8
        }
    }};
}
