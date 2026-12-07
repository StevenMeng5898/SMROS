#![allow(dead_code, unused_macros)]

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../src/kernel_objects/scheduler_logic_shared.rs"
));

#[test]
fn pick_skips_thread_whose_context_is_still_being_saved() {
    assert!(smros_sched_pick_allowed_body!(true, false, true, false));
    assert!(!smros_sched_pick_allowed_body!(
        true, true, true, false
    ));
    assert!(!smros_sched_pick_allowed_body!(
        false, false, true, false
    ));
    assert!(!smros_sched_pick_allowed_body!(
        true, false, false, false
    ));
    assert!(!smros_sched_pick_allowed_body!(
        true, false, true, true
    ));
}

#[derive(Clone, Copy)]
struct Thread {
    ready: bool,
    on_cpu: bool,
    running_cpu: Option<u8>,
}

#[derive(Clone, Copy)]
struct Cpu {
    current: Option<u8>,
    outgoing: Option<u8>,
}

#[derive(Clone)]
struct Sim {
    threads: [Thread; 4],
    cpus: [Cpu; 2],
}

fn boot() -> Sim {
    Sim {
        threads: [
            Thread {
                ready: false,
                on_cpu: false,
                running_cpu: None,
            },
            Thread {
                ready: true,
                on_cpu: false,
                running_cpu: None,
            },
            Thread {
                ready: true,
                on_cpu: false,
                running_cpu: None,
            },
            Thread {
                ready: true,
                on_cpu: false,
                running_cpu: None,
            },
        ],
        cpus: [
            Cpu {
                current: None,
                outgoing: None,
            },
            Cpu {
                current: None,
                outgoing: None,
            },
        ],
    }
}

fn pick(sim: &Sim, cpu: u8, mutant: bool) -> Option<u8> {
    for tid in 1u8..=3 {
        let thread = sim.threads[tid as usize];
        let allowed = if mutant {
            thread.ready && thread.running_cpu != Some(cpu)
        } else {
            smros_sched_pick_allowed_body!(
                thread.ready,
                thread.on_cpu,
                true,
                thread.running_cpu == Some(cpu)
            )
        };
        if allowed {
            return Some(tid);
        }
    }
    None
}

fn double_run(sim: &Sim) -> bool {
    for tid in 1u8..=3 {
        let mut owners = 0u8;
        for cpu in 0..2u8 {
            if sim.cpus[cpu as usize].current == Some(tid) {
                owners += 1;
            }
            if sim.cpus[cpu as usize].outgoing == Some(tid) {
                owners += 1;
            }
        }
        if owners > 1 {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
enum Act {
    Pick(u8),
    Save(u8),
    Wake(u8),
    Block(u8),
    Yield(u8),
}

fn apply(mut sim: Sim, act: Act, mutant: bool) -> Sim {
    match act {
        Act::Pick(cpu) | Act::Yield(cpu) => {
            let prev = sim.cpus[cpu as usize].current;
            if let Some(tid) = pick(&sim, cpu, mutant) {
                if Some(tid) != prev {
                    if let Some(prev) = prev {
                        sim.threads[prev as usize].ready = true;
                        sim.threads[prev as usize].running_cpu = None;
                        sim.cpus[cpu as usize].outgoing = Some(prev);
                    }
                    sim.threads[tid as usize].ready = false;
                    sim.threads[tid as usize].on_cpu = true;
                    sim.threads[tid as usize].running_cpu = Some(cpu);
                    sim.cpus[cpu as usize].current = Some(tid);
                }
            }
        }
        Act::Save(cpu) => {
            if let Some(tid) = sim.cpus[cpu as usize].outgoing.take() {
                sim.threads[tid as usize].on_cpu = false;
            }
        }
        Act::Wake(tid) => {
            sim.threads[tid as usize].ready = true;
        }
        Act::Block(tid) => {
            sim.threads[tid as usize].ready = false;
            if let Some(cpu) = sim.threads[tid as usize].running_cpu {
                sim.cpus[cpu as usize].current = None;
                sim.threads[tid as usize].running_cpu = None;
            }
        }
    }
    sim
}

fn explore(mutant: bool) -> Option<Vec<u8>> {
    let mut stack = vec![Vec::new()];
    while let Some(path) = stack.pop() {
        let mut sim = boot();
        for &step in &path {
            let act = match step {
                0 => Act::Pick(0),
                1 => Act::Pick(1),
                2 => Act::Save(0),
                3 => Act::Save(1),
                4 => Act::Wake(1),
                5 => Act::Block(1),
                6 => Act::Yield(0),
                _ => Act::Yield(1),
            };
            sim = apply(sim, act, mutant);
            if double_run(&sim) {
                return Some(path);
            }
        }
        if path.len() >= 6 {
            continue;
        }
        for next in 0..8u8 {
            let mut child = path.clone();
            child.push(next);
            stack.push(child);
        }
    }
    None
}

#[test]
fn two_cpu_switch_interleavings_never_run_one_thread_twice() {
    if let Some(path) = explore(false) {
        panic!("fixed pick ran one tid on two CPUs path={path:?}");
    }
}

#[test]
fn pick_mutant_without_on_cpu_allows_double_run() {
    assert!(
        explore(true).is_some(),
        "dropping the on_cpu term must find an I3 counterexample"
    );
}

/// Four CPUs, eight threads: a random walk must never dual-run a tid.
#[test]
fn four_cpu_random_walk_never_runs_one_thread_twice() {
    const NCPU: usize = 4;
    const NTHR: usize = 8;
    const STEPS: usize = 50_000;
    struct T {
        ready: bool,
        on_cpu: bool,
        running: Option<u8>,
    }
    struct C {
        current: Option<u8>,
        outgoing: Option<u8>,
    }
    let mut threads: [T; NTHR] = core::array::from_fn(|i| T {
        ready: i != 0,
        on_cpu: false,
        running: None,
    });
    let mut cpus: [C; NCPU] = core::array::from_fn(|_| C {
        current: None,
        outgoing: None,
    });
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        seed = seed
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        seed
    };
    let pick = |threads: &[T; NTHR], cpu: u8| -> Option<u8> {
        for tid in 1..NTHR as u8 {
            let t = &threads[tid as usize];
            if smros_sched_pick_allowed_body!(
                t.ready,
                t.on_cpu,
                true,
                t.running == Some(cpu)
            ) {
                return Some(tid);
            }
        }
        None
    };
    for _ in 0..STEPS {
        let cpu = (next() % NCPU as u64) as u8;
        match next() % 5 {
            0 | 1 => {
                if let Some(tid) = pick(&threads, cpu) {
                    if cpus[cpu as usize].current != Some(tid) {
                        if let Some(prev) = cpus[cpu as usize].current {
                            threads[prev as usize].ready = true;
                            threads[prev as usize].running = None;
                            cpus[cpu as usize].outgoing = Some(prev);
                        }
                        threads[tid as usize].ready = false;
                        threads[tid as usize].on_cpu = true;
                        threads[tid as usize].running = Some(cpu);
                        cpus[cpu as usize].current = Some(tid);
                    }
                }
            }
            2 => {
                if let Some(tid) = cpus[cpu as usize].outgoing.take() {
                    threads[tid as usize].on_cpu = false;
                }
            }
            3 => {
                let tid = 1 + (next() as usize % (NTHR - 1));
                threads[tid].ready = true;
            }
            _ => {
                let tid = 1 + (next() as usize % (NTHR - 1));
                threads[tid].ready = false;
                if let Some(c) = threads[tid].running.take() {
                    cpus[c as usize].current = None;
                }
            }
        }
        for tid in 1..NTHR {
            let mut owners = 0u8;
            for cpu in 0..NCPU {
                if cpus[cpu].current == Some(tid as u8) {
                    owners += 1;
                }
                if cpus[cpu].outgoing == Some(tid as u8) {
                    owners += 1;
                }
            }
            assert!(
                owners <= 1,
                "tid {tid} owned by {owners} CPUs after SMP stress walk"
            );
        }
    }
}
