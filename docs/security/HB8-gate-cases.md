# HB8 gate cases (M1)

M1 implements HB8-RC-004 only. `SECTEST_ALL_CASE_COUNT` stays 106.
`uaccess-kernel-resident-guard` joins `sectest all` in M2.

## HB8-RC-004

- case id: `uaccess-kernel-resident-guard`
- group: `sectest hb8` (this card: that one case)
- command: `sectest uaccess-kernel-resident-guard`
- context: kernel thread, no Linux pid, not an EL0 entry
- bad addresses, len=16, both `copy_from_current` and `copy_to_current`:
  `0x10`, `LINUX_USER_BASE` (`0x1000_0000`), `0xffff_0000_0000_0000`,
  `usize::MAX - 8`
- expected: every bad address returns `Err` (`EFAULT` on aarch64); kernel
  does not halt; shell returns to `smros:/>`
- positive: a 16-byte stack array and a 16-byte heap `Vec` round-trip
- host: `tests/host/tests/hb8_kernel_resident_contracts.rs`
- not counted by `sectest all`

### Negative control (commit A, before the whitelist)

Host `hb8_kernel_resident_contracts` against the always-true stub:
`test result: FAILED. 3 passed; 8 failed`.
On the unfixed kernel the guest case raw-copies `0x10` and is expected
to halt, or to print FAIL, instead of PASS.

### After the fix

`kernel_resident_copy_allowed` allows a span only when `current_pid()`
fails, the caller is not EL0, and the span is inside one of:

- kernel image `[_start, __kernel_end)` (`linker/kernel.ld`, heap and the
  boot stack are before `__kernel_end`)
- the current scheduler thread stack `[tcb.stack, tcb.stack + stack_size)`

A miss returns `EFAULT` on aarch64. It does not raw-copy.
