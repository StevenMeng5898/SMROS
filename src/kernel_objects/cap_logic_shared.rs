// Pure capability helpers shared by the kernel and the Verus harness.
//
// Koids are 64-bit and never wrap. The allocator issues values in
// `KOID_FIRST..KOID_EXHAUSTED`. That range's low 32 bits do not overlap
// encoded process handles (`0x4000_0000` prefix) or the kernel handle
// counter (it stops before `0x4000_0000`). Exhaustion returns `None`;
// the kernel panics instead of reusing an id.

pub const KOID_FIRST: u64 = 0x8000_0000;
pub const KOID_EXHAUSTED: u64 = 0xFFFF_FFFF;

macro_rules! smros_cap_koid_step_body {
    ($next:expr) => {{
        // Literals, not the consts above: Verus treats those consts as external
        // when the macro expands inside the harness.
        if $next < 0x8000_0000u64 || $next >= 0xFFFF_FFFFu64 {
            None
        } else {
            Some($next)
        }
    }};
}

