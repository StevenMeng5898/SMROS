fn braced_body(source: &str) -> &str {
    let open = source.find('{').expect("opening brace");
    let mut depth = 0usize;
    for (offset, byte) in source.as_bytes()[open..].iter().copied().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open + 1..open + offset];
                }
            }
            _ => {}
        }
    }
    panic!("closing brace");
}

#[test]
fn schedule_on_cpu_sets_on_cpu_under_the_sched_lock() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scheduler = std::fs::read_to_string(repository.join("src/kernel_objects/scheduler.rs"))
        .expect("read scheduler");
    let start = scheduler
        .find("pub fn schedule_on_cpu(")
        .expect("schedule_on_cpu");
    let end = scheduler[start..]
        .find("pub fn start_first_thread_for_cpu(")
        .expect("end of schedule_on_cpu");
    let body = &scheduler[start..start + end];
    let remote = body
        .find("cpu_id != executing_cpu")
        .expect("refuse remote switch");
    let lock = body
        .find("SCHED_LOCK.lock_global()")
        .expect("sched lock");
    let mark = body
        .find(".on_cpu")
        .expect("on_cpu mark");
    let switch_call = body
        .find("thread::switch_context(current_tcb_ptr, next_tcb_ptr, prev_on_cpu)")
        .expect("switch_context");
    assert!(
        remote < lock && lock < mark && mark < switch_call,
        "remote schedule_on_cpu must IPI, not switch; next.on_cpu = 1 stays under SCHED_LOCK"
    );
    assert!(body.contains("request_cpu_resched(cpu_id)"));
}

#[test]
fn context_switch_clears_on_cpu_after_saving_and_before_loading_next() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let switch =
        std::fs::read_to_string(repository.join("src/kernel_lowlevel/ARM64/context_switch.S"))
            .expect("read context_switch.S");
    let save = switch
        .find("stp     q30, q31")
        .expect("last SIMD save");
    let clear = switch
        .find("stlr    wzr, [x2]")
        .expect("release-clear on_cpu");
    let load = switch
        .find("ldp     q0, q1")
        .expect("first SIMD load of next");
    assert!(
        save < clear && clear < load,
        "stlr wzr, [x2] must sit after the last save and before loading next"
    );
}

#[test]
fn yield_paths_do_not_requeue_outside_sched_lock() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scheduler = std::fs::read_to_string(repository.join("src/kernel_objects/scheduler.rs"))
        .expect("read scheduler");
    for name in ["pub fn yield_now()", "pub fn yield_now_on_cpu("] {
        let start = scheduler.find(name).expect(name);
        let body = braced_body(&scheduler[start..]);
        assert!(
            !body.contains("set_ready_bit(current"),
            "{name} must not set_ready_bit on current outside SCHED_LOCK"
        );
    }
    let prepare = braced_body(
        &scheduler[scheduler
            .find("fn yield_should_wfi(")
            .expect("yield_should_wfi")..],
    );
    assert!(prepare.contains("SCHED_LOCK.lock_global()"));
    assert!(prepare.contains("rebuild_ready_index()"));
    assert!(!prepare.contains("set_ready_bit(current"));
}

#[test]
fn posix_timers_stay_on_cpu0() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let main = std::fs::read_to_string(repository.join("src/main.rs")).expect("main");
    let work = braced_body(
        &main[main
            .find("fn process_timer_work(")
            .expect("process_timer_work")..],
    );
    let deliver = work
        .find("deliver_linux_posix_timer_signals_from_irq()")
        .expect("posix timer deliver");
    let cpu0 = work[..deliver]
        .rfind("current_cpu_id() == 0")
        .expect("cpu0 guard");
    assert!(cpu0 < deliver);

    let syscall = std::fs::read_to_string(repository.join("src/syscall/syscall.rs"))
        .expect("syscall");
    let irq = braced_body(
        &syscall[syscall
            .find("pub fn deliver_linux_posix_timer_signals_from_irq(")
            .expect("deliver")..],
    );
    let boot = irq
        .find("LINUX_SIGNAL_STATE_CPU0_ONLY")
        .expect("cpu0-only const");
    let memory = irq
        .find("with_initialized_memory_state")
        .expect("memory state");
    assert!(boot < memory);
    assert!(!irq.contains("let _ = queue_process_linux_signal_and_wake_at"));

    let shell = std::fs::read_to_string(repository.join("src/user_level/services/user_shell.rs"))
        .expect("shell");
    assert!(shell.contains("create_thread_on_cpu(shell_thread_wrapper, \"user_shell\", Some(0))"));
}

#[test]
fn scheduler_writers_take_sched_lock() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scheduler = std::fs::read_to_string(repository.join("src/kernel_objects/scheduler.rs"))
        .expect("scheduler");
    for marker in [
        "fn create_thread_with_state(",
        "pub fn publish_suspended_thread(",
        "pub fn terminate_thread(",
        "pub fn set_thread_priority(",
        "pub fn set_thread_cpu_affinity(",
        "pub fn reconcile_current_thread(",
        "pub fn block_current(",
        "pub fn sleep_ticks(",
        "pub fn start_sample_workers(",
    ] {
        let body = braced_body(&scheduler[scheduler.find(marker).expect(marker)..]);
        assert!(
            body.contains("SCHED_LOCK.lock_global()") || body.contains("_locked("),
            "{marker} must take SCHED_LOCK"
        );
    }
}

#[test]
fn linux_dispatch_state_is_per_cpu() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let task = std::fs::read_to_string(repository.join("src/syscall/linux_task.rs"))
        .expect("linux_task");
    assert!(!task.contains("static KERNEL_DISPATCH_THREAD: AtomicUsize"));
    assert!(task.contains("static KERNEL_DISPATCH_THREAD: [AtomicUsize;"));
}

#[test]
fn proven_gate_requires_smp2_and_evidence() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = std::fs::read_to_string(repository.join("scripts/run-signal-wake-model.sh"))
        .expect("signal-wake model");
    assert!(script.contains("SMP2_FIXED"));
    let evidence = std::fs::read_to_string(
        repository.join("verification/evidence/cross-core-signal-wake.md"),
    )
    .expect("evidence");
    let smp = std::fs::read_to_string(repository.join("src/kernel_lowlevel/ARM64/smp.rs"))
        .expect("smp");
    if smp.contains("pub const CROSS_CORE_SIGNAL_WAKE_PROVEN: bool = true") {
        assert!(evidence.contains("result=PASS"));
        assert!(script.contains("SMP2_FIXED"));
    }
}

#[test]
fn smoke_and_summarizer_require_sigstress() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let smoke = std::fs::read_to_string(repository.join("scripts/smoke-qemu.sh"))
        .expect("smoke");
    assert!(smoke.contains("sigstress case=wake_xcpu"));
    assert!(smoke.contains("smp cores="));
    assert!(smoke.contains("sched sample workers="));
    assert!(smoke.contains("result=FAIL"));
    assert!(
        smoke.contains("run: process finished")
            && smoke.contains("last_command_was_run")
            && !smoke.contains("printf '%s\\n' \"$SMROS_ST_COMMANDS\""),
        "SKT must wait for a live run to finish before the next run command"
    );
    let summary =
        std::fs::read_to_string(repository.join("scripts/summarize-hermes-campaign.py"))
            .expect("summarizer");
    assert!(summary.contains("def _smp_problems("));
    assert!(summary.contains("missing-smp"));
    let scheduler = std::fs::read_to_string(repository.join("src/kernel_objects/scheduler.rs"))
        .expect("scheduler");
    let shell = std::fs::read_to_string(repository.join("src/user_level/services/user_shell.rs"))
        .expect("shell");
    assert!(!shell.contains("fn run_xcpu_signal_cases("));
    assert!(shell.contains("run_sigstress_command(ctx, \"all\", 32)"));
    assert!(shell.contains("run_smp_test(ctx, 0, 64)"));
    assert!(
        !shell.contains("run_smp_test(ctx, 0, 64);\n    run_sched_sample_command"),
        "testsc must not run sched sample; SKT owns that command"
    );
    assert!(shell.contains("fn run_sched_sample_command("));
    let wait_progress = braced_body(
        &shell[shell
            .find("fn wait_guest_progress(")
            .expect("wait_guest_progress")..],
    );
    assert!(wait_progress.contains("wait_for_progress()"));
    assert!(!wait_progress.contains("poll_runnable()"));
    let sample = braced_body(
        &scheduler[scheduler
            .find("pub fn start_sample_workers(")
            .expect("start_sample_workers")..],
    );
    assert!(sample.contains("SCHED_LOCK.lock_global()"));
    assert!(sample.contains("let cpu = slot % online_cpus"));
    assert!(sample.contains("Some(cpu)"));
    assert!(!sample.contains("Some(current_cpu)"));
    assert!(scheduler.contains("fn kick_other_cpus()"));
    assert!(scheduler.contains("kick_ready_thread("));
    let smp_test = braced_body(
        &shell[shell.find("fn run_smp_test(").expect("run_smp_test")..],
    );
    assert!(smp_test.contains("terminate_threads_named(\"smp\")"));
    assert!(smp_test.contains("finish_current_without_stack_free()"));
    assert!(smp_test.contains("terminate_thread(*id)"));
    assert!(smoke.contains("sched sample 8"));
    assert!(smoke.contains("run /shared/n6_smp_stress.elf"));
    assert!(smoke.contains("SMPSTRESS ok"));
    assert!(smoke.contains("SMPSTRESS FAIL"));
    let hermes = std::fs::read_to_string(
        repository.join("src/user_level/services/hermes_shell_logic_shared.rs"),
    )
    .expect("hermes catalog");
    assert!(hermes.contains(
        "campaign_case_const4(\"smp\", \"-cores\", \"0\", \"-round\", \"256\", 4)"
    ));
    assert!(hermes.contains("campaign_case_const(\"sigstress\", \"all\", \"32\", 2)"));
    assert!(!hermes.contains("campaign_case_const(\"sched\", \"sample\", \"8\", 2)"));
    assert!(hermes.contains("pub const HERMES_CAMPAIGN_CASES: usize = 38"));
    assert!(hermes.contains("pub const HERMES_GUEST_CASE_COUNT: usize = 16"));
    assert!(hermes.contains("\"/shared/n6_smp_stress.elf\""));
    assert!(!hermes.contains("\"i3\""));
    let token_round = braced_body(
        &shell[shell
            .find("fn sigstress_token_round(")
            .expect("sigstress_token_round")..],
    );
    assert!(token_round.contains("linux_task::wake_signal_waiter("));
    assert!(token_round.contains("usize::MAX"));
    assert!(!token_round.contains("wake_or_post_token("));
    assert!(!token_round.contains("ThreadState::Blocked"));
    let create = token_round
        .find("create_thread_on_cpu(")
        .expect("create waiter");
    let wake = token_round
        .find("wake_signal_waiter(")
        .expect("signal wake");
    let ipi = token_round
        .find("send_resched_ipi(")
        .expect("resched after token");
    assert!(create < wake && wake < ipi);
    let makefile = std::fs::read_to_string(repository.join("Makefile")).expect("makefile");
    let broken = makefile
        .split("signal-wake-broken-check:")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .expect("signal-wake-broken-check recipe");
    assert!(broken.contains("FXFS_DISK=target/smoke/signal-wake-broken-fxfs.img"));
    assert!(broken.contains("SMROS_HERMES_ISOLATED=1"));
    assert!(!broken.contains("FXFS_DISK=smros-fxfs.img"));
}

#[test]
fn smp_stress_is_wired_through_it_guest_and_skt() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(repository.join(p)).expect(p);
    let stress = read("tests/guest/n6_smp_stress.c");
    assert!(stress.contains("SMPSTRESS ok"));
    assert!(stress.contains("sched_yield()"));
    assert!(stress.contains("pthread_create"));
    assert!(stress.contains("pipe("));
    let makefile = read("Makefile");
    assert!(makefile.contains("n6_smp_stress.elf"));
    assert!(makefile.contains("tests/guest/n6_smp_stress.c"));
    let coverage = read("docs/C_FORMAL_COVERAGE.md");
    assert!(coverage.contains("tests/guest/n6_smp_stress.c"));
    let hermes = read("src/user_level/services/hermes_shell_logic_shared.rs");
    assert!(hermes.contains("\"/shared/n6_smp_stress.elf\""));
    assert!(hermes.contains("pub const HERMES_GUEST_CASE_COUNT: usize = 16"));
    assert!(hermes.contains("HermesExtraStage::Guest => HERMES_GUEST_CASE_COUNT"));
    let scheduler = read("src/kernel_objects/scheduler.rs");
    let wait = braced_body(
        &scheduler[scheduler
            .find("pub fn wait_for_progress(")
            .expect("wait_for_progress")..],
    );
    assert!(wait.contains("unmask_timer_interrupts()"));
    assert!(wait.contains("\"wfi\""));
    assert!(
        wait.contains("restore_interrupts(interrupt_state)"),
        "wait_for_progress must restore the caller's IRQ mask after WFI"
    );
    assert!(scheduler.contains("fn kick_other_cpus()"));
    let terminate = braced_body(
        &scheduler[scheduler
            .find("fn terminate_thread_locked(")
            .expect("terminate_thread_locked")..],
    );
    assert!(
        terminate.contains("request_cpu_resched(cpu)") && !terminate.contains("kick_other_cpus()"),
        "terminate IPI only the remote owner, not every CPU"
    );
    let sample = braced_body(
        &scheduler[scheduler
            .find("pub fn start_sample_workers(")
            .expect("start_sample_workers")..],
    );
    assert!(sample.contains("let cpu = slot % online_cpus"));
}

#[test]
fn signal_i2_proof_is_not_a_tautology() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let proof = std::fs::read_to_string(
        repository.join("verification/kernel_objects/src/lib.rs"),
    )
    .expect("kernel object proofs");
    let start = proof
        .find("fn verified_signal_i2_holds(")
        .expect("verified_signal_i2_holds");
    let spec = proof[start..]
        .split("fn verified_sched_pick_allowed(")
        .next()
        .expect("I2 spec");
    assert!(
        spec.contains("!(sched_blocked && !linux_blocked && !token && !complete && !wait_on)"),
        "I2 ensures must state the invariant, not quote the body macro"
    );
    assert!(!spec.contains("out == smros_signal_i2_holds_body!"));
}

#[test]
fn signal_wake_model_lists_oncpu_handoff_litmus() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = std::fs::read_to_string(repository.join("scripts/run-signal-wake-model.sh"))
        .expect("read signal-wake model script");
    assert!(script.contains("ONCPU_handoff_plain.litmus"));
    assert!(script.contains("ONCPU_handoff_stlr_ldar.litmus"));
}
