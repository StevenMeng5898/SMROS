# perf-gate 首轮实测（2026-12-06，Asia/Tokyo）

所有数字来自 `scripts/perf-gate/run.sh` 的真实输出；原始串口日志与 JSON 在导出包 `results/` 下。

| 版本 | 提交 | 说明 |
|---|---|---|
| 最新 master | `13117cc`（2026-12-06 14:11:45 +0900） | 主对象；基线 |
| 历史 master | `51b8126`（2026-12-03 17:11:30 +0900） | 历史对照 |
| 证明分支试合并 | `fc965de`（= 51b8126 + proof-s1s5@802f47d） | 历史对照；在 13117cc 上试合并有 6 个文件冲突，未强行解决 |

三者都加了同样的 perf-gate 插桩（堆峰值/分配计数）和同一个 `perfgate.elf`，构建参数相同。

## icount 每次操作指令数（ns = 指令，smp1，3 次启动，中位数）

| 用例 | 51b8126 | fc965de | Δ证明 | 13117cc | Δmaster |
|---|---:|---:|---:|---:|---:|
| null_syscall_zx | 1926 | 1932 | +0.3% | 1994 | +3.5% |
| null_syscall_linux_getpid | 2342 | 2348 | +0.3% | 2430 | +3.8% |
| handle_dup_close | 7568 | 7600 | +0.4% | 7792 | +3.0% |
| handle_lookup_vmo_get_size | 2786 | 2796 | +0.4% | 2876 | +3.2% |
| channel_write_read_64B | 6580 | 10680 | +62.3% | 6764 | +2.8% |
| channel_write_read_1KiB | 7956 | 13704 | +72.2% | 8148 | +2.4% |
| channel_write_read_1handle | 9432 | 17608 | +86.7% | 9648 | +2.3% |
| channel_create_close | 14296 | 20304 | +42.0% | 14672 | +2.6% |
| futex_wake_no_waiter | 2088 | 2092 | +0.2% | 2154 | +3.2% |
| futex_wait_value_mismatch | 1900 | 3750 | +97.4% | 1966 | +3.5% |
| futex_requeue_no_waiter | 2154 | 3972 | +84.4% | 2188 | +1.6% |
| sched_yield_tick_bound | 10233040 | 10231868 | -0.0% | 10222700 | -0.1% |
| vmo_set_size_4k_8k | 5128 | 5144 | +0.3% | 5232 | +2.0% |
| page_alloc_free_vmo_commit | 17920 | 18064 | +0.8% | 18240 | +1.8% |

### P99 / max（smp1）

| 用例 | 51b8126 p99/max | fc965de p99/max | 13117cc p99/max | 13117cc 离群% |
|---|---:|---:|---:|---:|
| null_syscall_zx | 1928 / 19444 | 1932 / 19422 | 1996 / 19270 | 0.2 |
| null_syscall_linux_getpid | 2342 / 19858 | 2348 / 19838 | 2430 / 19706 | 0.17 |
| handle_dup_close | 7572 / 42600 | 7600 / 42580 | 7792 / 42344 | 0.33 |
| handle_lookup_vmo_get_size | 2788 / 31894 | 2796 / 31760 | 2878 / 30698 | 0.3 |
| channel_write_read_64B | 6580 / 41612 | 10684 / 45660 | 6764 / 41312 | 0.3 |
| channel_write_read_1KiB | 7956 / 42988 | 13704 / 2605848 | 8148 / 42700 | 0.37 |
| channel_write_read_1handle | 9432 / 5194424 | 17616 / 87568 | 9648 / 5188496 | 0.23 |
| channel_create_close | 14296 / 84360 | 20312 / 5204592 | 14680 / 83776 | 0.37 |
| futex_wake_no_waiter | 2088 / 19606 | 2092 / 19582 | 2156 / 19430 | 0.2 |
| futex_wait_value_mismatch | 1902 / 19418 | 3752 / 21240 | 1968 / 19242 | 0.2 |
| futex_requeue_no_waiter | 2154 / 1298400 | 3974 / 1300044 | 2188 / 1296900 | 0.2 |
| sched_yield_tick_bound | 10268076 / 10268076 | 10266844 / 10266844 | 10257248 / 10257248 | 0.0 |
| vmo_set_size_4k_8k | 5128 / 40160 | 5148 / 40128 | 5232 / 39784 | 0.2 |
| page_alloc_free_vmo_commit | 17928 / 87992 | 18072 / 88024 | 18240 / 87344 | 0.4 |

## icount 每次操作指令数（ns = 指令，smp4，3 次启动，中位数）

| 用例 | 51b8126 | fc965de | Δ证明 | 13117cc | Δmaster |
|---|---:|---:|---:|---:|---:|
| null_syscall_zx | 2000 | 2004 | +0.2% | 2102 | +5.1% |
| null_syscall_linux_getpid | 2430 | 2436 | +0.2% | 2562 | +5.4% |
| handle_dup_close | 7844 | 7872 | +0.4% | 8232 | +4.9% |
| handle_lookup_vmo_get_size | 2892 | 2900 | +0.3% | 3040 | +5.1% |
| channel_write_read_64B | 6788 | 10940 | +61.2% | 7096 | +4.5% |
| channel_write_read_1KiB | 8164 | 13960 | +71.0% | 8480 | +3.9% |
| channel_write_read_1handle | 9688 | 17952 | +85.3% | 10056 | +3.8% |
| channel_create_close | 14768 | 20784 | +40.7% | 15448 | +4.6% |
| futex_wake_no_waiter | 2160 | 2164 | +0.2% | 2262 | +4.7% |
| futex_wait_value_mismatch | 1974 | 3840 | +94.5% | 2074 | +5.1% |
| futex_requeue_no_waiter | 2226 | 4062 | +82.5% | 2294 | +3.1% |
| sched_yield_tick_bound | 10235280 | 10236496 | +0.0% | 10226256 | -0.1% |
| vmo_set_size_4k_8k | 5232 | 5252 | +0.4% | 5396 | +3.1% |
| page_alloc_free_vmo_commit | 18288 | 18432 | +0.8% | 18808 | +2.8% |

### P99 / max（smp4）

| 用例 | 51b8126 p99/max | fc965de p99/max | 13117cc p99/max | 13117cc 离群% |
|---|---:|---:|---:|---:|
| null_syscall_zx | 2000 / 19498 | 2006 / 19536 | 2102 / 467840 | 0.5 |
| null_syscall_linux_getpid | 2432 / 19930 | 2438 / 19968 | 2564 / 442984 | 0.53 |
| handle_dup_close | 7844 / 42840 | 7876 / 42936 | 8232 / 939708 | 0.77 |
| handle_lookup_vmo_get_size | 2892 / 32172 | 2902 / 32336 | 3040 / 468778 | 0.6 |
| channel_write_read_64B | 6792 / 41784 | 10940 / 46000 | 7100 / 666736 | 0.67 |
| channel_write_read_1KiB | 8168 / 43164 | 13964 / 2607120 | 8484 / 2646708 | 0.8 |
| channel_write_read_1handle | 9696 / 5195264 | 17952 / 88072 | 10056 / 1329328 | 0.43 |
| channel_create_close | 14776 / 84768 | 20784 / 5207088 | 79240 / 7555784 | 0.87 |
| futex_wake_no_waiter | 2162 / 19660 | 2166 / 19696 | 2262 / 1322880 | 0.47 |
| futex_wait_value_mismatch | 1974 / 1298366 | 3840 / 21370 | 2074 / 467812 | 0.5 |
| futex_requeue_no_waiter | 2228 / 1298620 | 4062 / 1300640 | 2296 / 1588992 | 0.5 |
| sched_yield_tick_bound | 10270276 / 10270276 | 10271556 / 10271556 | 10933432 / 10933432 | 0.0 |
| vmo_set_size_4k_8k | 5236 / 40232 | 5252 / 40312 | 5396 / 936872 | 0.43 |
| page_alloc_free_vmo_commit | 18288 / 88280 | 18432 / 88552 | 18808 / 1881760 | 0.93 |

## MTTCG（主机真实时间，smp4，3 次启动；只作参考）

| 用例 | 51b8126 | fc965de | 13117cc | spread（13117cc） |
|---|---:|---:|---:|---:|
| null_syscall_zx | 5978 | 5642 | 6066 | 2.14% |
| null_syscall_linux_getpid | 6160 | 6196 | 6732 | 5.85% |
| handle_dup_close | 17140 | 17772 | 20072 | 7.51% |
| handle_lookup_vmo_get_size | 6798 | 7072 | 7738 | 3.59% |
| channel_write_read_64B | 15144 | 22832 | 17392 | 3.7% |
| channel_write_read_1KiB | 16416 | 25276 | 18920 | 71.1% |
| channel_write_read_1handle | 20112 | 35744 | 24368 | 6.86% |
| channel_create_close | 30968 | 39152 | 35640 | 13.29% |
| futex_wake_no_waiter | 5812 | 5536 | 6108 | 24.53% |
| futex_wait_value_mismatch | 5308 | 8490 | 6132 | 12.39% |
| futex_requeue_no_waiter | 5330 | 8618 | 6720 | 22.68% |
| sched_yield_tick_bound | 11100772 | 11035060 | 11031168 | 0.89% |
| vmo_set_size_4k_8k | 9652 | 9176 | 9864 | 15.37% |
| page_alloc_free_vmo_commit | 35640 | 35304 | 37328 | 20.83% |

## 静态与内存（smp4 构建）

| 指标 | 51b8126 | fc965de | 13117cc |
|---|---:|---:|---:|
| 代码字节（函数符号之和） | 964284 | 966260 | 976612 |
| .text 段 | 962560 | 962560 | 974848 |
| .rodata 去 host_shared blob | 448627 | 448627 | 452723 |
| host_shared blob | 58963853 | 58963853 | 58963853 |
| .data | 106201088 | 106196992 | 106205184 |
| .bss | 1479568 | 1480736 | 1490352 |
| .heap（静态预留） | 268435456 | 268435456 | 268435456 |
| .stack（启动栈） | 524288 | 524288 | 524288 |
| 堆当前值：启动后 | 314592 | 314592 | 314592 |
| 堆当前值：testsc 后 | 2069400 | 2104584 | 2068848 |
| 堆峰值：testsc 后 | 3127368 | 3162568 | 3126720 |
| 物理页占用：testsc 后 | 170 | 170 | 94 |
| 堆分配次数：基准后 | 23616 | 59833 | 23616 |
| 堆分配次数：testsc 后 | 28698 | 64917 | 28832 |
| 栈最坏链估计：syscall 入口 | 4896 | 4896 | 4960 |
| 栈最坏链估计：IRQ 入口 | None | None | 7728 |
| 栈最坏链估计：schedule_on_cpu | 480 | 464 | 880 |

## 关键类型大小（rustc -Zprint-type-sizes，字节）

| 类型 | 51b8126 | fc965de | 13117cc |
|---|---:|---:|---:|
| `kernel_objects::scheduler::Scheduler` | 2088784 | 2088784 | 2089792 |
| `kernel_lowlevel::arch::thread::ThreadControlBlock` | 960 | 960 | 960 |
| `kernel_objects::scheduler::ThreadScheduleInfo` | 40 | 40 | 40 |
| `kernel_lowlevel::memory::PageFrameAllocator` | 65568 | 65568 | 65568 |
| `kernel_lowlevel::lowlevel_logic::PageFrameAllocatorCore<8192>` | 65568 | 65568 | 65568 |
| `kernel_objects::futex::FutexTable` | 768 | 768 | 768 |
| `syscall::linux_futex::FutexQueue<2048>` | 147472 | 147472 | 147472 |
| `kernel_objects::channel::Channel` | 96 | 112 | 96 |
| `kernel_objects::channel::ChannelMessage` | 56 | 56 | 56 |
| `alloc::collections::VecDeque<kernel_objects::channel::ChannelMessage>` | 32 | - | 32 |
| `kernel_objects::channel::ChannelTable` | 32 | 32 | 32 |
| `kernel_objects::vmo::Vmo` | 80 | 80 | 80 |
| `syscall::syscall::MemorySyscallState` | 328 | 328 | 328 |
| `syscall::syscall::HandleNamespace<syscall::syscall::ProcessHandleObject>` | 32 | 32 | 32 |
| `kernel_lowlevel::kernel_budget::Budget` | 57344 | 57344 | 57344 |
| `kernel_objects::channel::ChannelMsgRing` | - | 40 | - |

## 门禁判定

| 对比 | smp1 | smp4 |
|---|---|---|
| 13117cc 自检 | PASS {'PASS': 11, 'WARN': 1, 'FAIL': 0, 'WAIVED': 0, 'N/A': 0} | PASS {'PASS': 11, 'WARN': 1, 'FAIL': 0, 'WAIVED': 0, 'N/A': 0} |
| 51b8126 → fc965de | FAIL {'PASS': 77, 'WARN': 27, 'FAIL': 12, 'WAIVED': 0, 'N/A': 5} | PASS {'PASS': 77, 'WARN': 39, 'FAIL': 0, 'WAIVED': 0, 'N/A': 5} |
| 51b8126 → 13117cc | FAIL {'PASS': 99, 'WARN': 15, 'FAIL': 1, 'WAIVED': 0, 'N/A': 5} | FAIL {'PASS': 74, 'WARN': 44, 'FAIL': 1, 'WAIVED': 0, 'N/A': 5} |
| e9b1ebe（13117cc + perf-gate）→ 基线 e9b1ebe 复跑 `make perf-gate` | PASS（icount 中位数差 0.000%） | PASS |
