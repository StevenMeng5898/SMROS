# SMROS perf-gate：性能与内存开销门禁（设计 v1）

与 `make verus` 并列的第二道门禁。`make verus` 回答“证明对不对”，perf-gate 回答“为了可证明而改写的实现，有没有让系统变慢、变大、变吃内存”。
它**只比较测量值**，从不改变任何证明分类（已证明 / 待证明 / 公理/可信计算基 / 规范假设 / 超出范围 / 未覆盖）。

- 入口：`make perf-gate`（采集 + 对比 `docs/perf-gate/baseline/CURRENT`），`make perf-gate-baseline`（在 master 上建基线），`make perf-gate-self-test`（只查绝对上限）。静态报告需要 `llvm-size`/`llvm-nm`/`llvm-objdump`；`scripts/perf-gate/static_report.py` 先查 PATH，再查 `rustc --print sysroot` 下的 `llvm-tools-preview`（`rustup component add llvm-tools-preview`）。也可用 `LLVM_SIZE`/`LLVM_NM`/`LLVM_OBJDUMP` 覆盖。
- 采集脚本：`scripts/perf-gate/run.sh`；判定：`scripts/perf-gate/gate.py`；预算：`docs/perf-gate/budgets.json`；豁免：`docs/perf-gate/waivers.json`；固定容量登记：`docs/perf-gate/capacity-registry.json`。
- 结果写到 `verification/logs/perf-gate/<sha>/`（已被 .gitignore），含 `static.json`、`guest-icount.json`、`guest-mttcg.json`、`meta.json`、`gate/gate.{json,csv,md}` 和全部原始串口日志。
- 两个剖面（profile），各自构建、各自比较，任何一个 FAIL 即整体 FAIL：
  - `smp1`：`make build QEMU_SMP=1` + QEMU `-smp 1`。icount 下只有一个 vCPU，测到的是纯路径长度，**计时规则是硬门禁**。
  - `smp4`：`make build QEMU_SMP=4`（与 `make skt` 相同）+ `-smp 4`。多个 vCPU 在 icount 下共用同一条虚拟时钟，其它 CPU 的工作会被记到被测样本上，所以这里的计时规则**只告警**，但静态、内存、栈规则仍是硬门禁，max/离群比例用来观察 SMP 下的延迟尖峰。
  - QEMU 固定为 `virt,gic-version=4,virtualization=on`、`cortex-a710`、`-m 2G`。
- 结果目录：`verification/logs/perf-gate/<sha>/{smp1,smp4}/`；基线：`docs/perf-gate/baseline/<sha>/{smp1,smp4}/`，`docs/perf-gate/baseline/CURRENT` 指向当前基线。

## A. 性能

### A1. 客体（EL0）微基准 `benchmarks/perfgate_smros/perfgate.c` → `/shared/perfgate.elf`

真实 EL0 程序，经 `svc #0` 进入内核，覆盖完整的陷入→分发→对象操作→返回路径。每个用例：5 批热身，1001 批计时（sched_yield 为 51 批），每批 B 次操作。B 按“每批约 15–40 µs 客体时间”选取，使被 10 ms 定时器中断打中的样本比例远低于 1%，这样 P99 反映路径本身、max 反映中断。每个用例还输出 `outliers_gt2x`（超过 2 倍中位数的样本数）；离群比例 ≥1% 时门禁告警，提示 P99 可能被中断主导、需要缩小批量。

| 用例 | 覆盖的热路径 |
|---|---|
| `null_syscall_zx` | zx_clock_get_monotonic：Zircon 分发空往返 |
| `null_syscall_linux_getpid` | Linux 分发空往返 |
| `handle_dup_close` | 句柄表插入 + 删除（handle_duplicate/handle_close） |
| `handle_lookup_vmo_get_size` | 句柄查找（含 `MemorySyscallState.vmos` 线性查找） |
| `channel_write_read_64B` / `_1KiB` | channel write + read（含用户拷贝） |
| `channel_write_read_1handle` | channel 带 1 个句柄转移的 write + read |
| `channel_create_close` | channel 对象创建/销毁（固定容量 ring 的分配成本在这里体现） |
| `futex_wake_no_waiter` / `futex_wait_value_mismatch` / `futex_requeue_no_waiter` | futex 三条路径的非阻塞部分 |
| `sched_yield_tick_bound` | sched_yield：调度器 pick_next + 上下文切换；当前实现会等到下一个 10 ms tick，所以只作为“调度延迟”观测，不作为微基准门禁项 |
| `vmo_set_size_4k_8k` | VMO set_len（可变大小 VMO，4K↔8K） |
| `page_alloc_free_vmo_commit` | 页分配/释放：建 1 页 VMO、写入触发提交、关闭释放 |

**计时源。** EL0 不能直接读 `CNTVCT_EL0`（内核没有设置 `CNTKCTL_EL1.EL0VCTEN`），基准也**不应**为了测量去放开它（EL0 高精度计时器是侧信道攻击面，与“抵御 AI 增强攻击”的要求冲突）。所以每批用两次 `zx_clock_get_monotonic`（内核侧基于 CNTVCT）计时，并单独测 `clock_pair` 开销，主机侧减掉后再除以 B。`PMCCNTR_EL0` 在 TCG 下不提供真实周期数，不采用。

**QEMU 噪声与对策。**
1. **主判定用 `-icount shift=0,align=off,sleep=off`（smp1 剖面）。** 客体时间 = 已退休指令数（1 ns/条），与主机负载无关，同一构建多次启动结果几乎逐位相同（实测 spread 0%）。它度量的是**路径长度（指令数）**，正好是“实现改写是否让代码路径变长”的指标。缺点：不反映 cache/TLB/分支预测，不等于真实硬件 WCET。
2. **辅助用 MTTCG（真实主机时间）。** 多次启动、取每次中位数的中位数，并输出 spread（各次中位数的极差/中位数）。只作告警，不作硬门禁。
3. 每个用例热身 5 批；对比只看**相对变化**；同一台机器、同一 QEMU、同一工具链、同一 `SMROS_LOGICAL_CPUS`。
4. 绝对噪声地板 2 ns：低于此的变化不判定回归。
5. 最大值（max）在 icount 下也会被落在样本里的定时器中断拉高，v1 只告警；真正的 WCET 需要真实硬件 + PMU 周期计数或静态 WCET 工具（见 C 节缺口）。

### A2. 静态侧（`scripts/perf-gate/static_report.py`）

- 每个热点函数：字节数、指令数（AArch64 定长 4 字节，用 `llvm-objdump -d` 计数）、直接调用 `bl` 数（新增 = 可能丢失内联）、间接调用 `blr` 数、栈帧大小。
- 热点函数表在脚本 `HOT_FUNCTIONS` 中，按最新 master 的符号名维护；符号消失会显示 N/A（可能被内联或改名），需要人工确认。

## B. 内存

| 指标 | 来源 |
|---|---|
| `.text/.rodata/.data/.bss/.heap/.stack` | `llvm-size -A` |
| `.rodata` 去掉嵌入的 host_shared 镜像 `SMROS_HS_BLOB` | `llvm-nm -S`；host_shared 是测试/演示载荷，单独统计，避免掩盖内核自身增长 |
| 最大的静态对象（≥16 KiB） | `llvm-nm -S`，逐项对比 |
| 关键结构 `size_of/align_of` | `rustc -Zprint-type-sizes`（只重编内核 crate，依赖复用） |
| 启动后 / 跑完基准后 / 跑完 `testsc` 后：物理页占用、堆当前值、**堆峰值**、分配次数 | 客体 `meminfo`；堆峰值和分配次数由本分支新增的 `HEAP_PEAK`/`ALLOC_CALLS` 读数提供（`src/main.rs`，在已持有分配器锁时一次 `fetch_max`） |
| 栈深度 | 从函数序言（`stp …[sp,#-N]!`、`sub sp,sp,#N`）求帧大小，按直接调用图求根（syscall 入口、IRQ 入口、schedule_on_cpu）出发的最坏链。**这是估计**：间接调用、递归被切断的环都会在结果里列出，不会被静默忽略 |
| 每对象放大率 | 由类型大小 + 容量常量推导（见下） |

**ChannelMsgRing 放大率（证明分支引入）。** master 每个端点队列是 `VecDeque<ChannelMessage>`，空 channel 不分配；ring 版在 `Channel::new` 时为两个端点各分配 `MAX_CHANNEL_QUEUE_MESSAGES(32) × size_of::<ChannelMessage>()(56 B) = 1792 B`，一个空 channel 多出 3584 B 堆和 2 次分配。满载时两者上界相同（32 条），所以这是“平均/空载占用”放大，不是最坏值放大；溢出行为两者相同（`ZX_ERR_SHOULD_WAIT`）。这条语义/资源模型变化必须单独验收（登记在 `capacity-registry.json`）。

## C. 门禁规则

| 类别 | 规则 | 级别 |
|---|---|---|
| icount 热路径（smp1） | 中位数回归 ≤ 5%，P99 ≤ 10% | 硬 |
| icount 热路径（smp4） | 同上 | 告警 |
| icount 最大值 | ≤ 10% | 告警（v1） |
| MTTCG 热路径 | 中位数 ≤ 5% | 告警（噪声大） |
| 用例错误 | 0；所有启动都完整跑完 | 硬 |
| 代码大小 | 函数符号大小之和增长 ≤ 3%（`.text` 段按 4 KiB 对齐，只作参考） | 硬 |
| `.rodata`（去 blob） | 增长 ≤ 3% | 硬 |
| `.data/.bss/.heap/.stack` | 增长 > 4 KiB 必须逐项书面说明（豁免）；门禁自动列出变化最大的 5 个符号 | 硬 |
| 新增/变大的大静态对象、类型大小变化 | 逐项列出 | 告警 |
| 热点函数 | 指令数增长 > 10%、新增 `bl`、帧增长 ≥ 64 B | 告警 |
| 栈 | 最坏链估计 ≤ 内核线程栈（ARM64 `DEFAULT_STACK_SIZE` = 256 KiB）的 50%；增长 > 10% 告警 | 硬 / 告警 |
| 堆 | 跑完负载后的堆峰值、堆当前值增长 ≤ 10%；物理页占用 ≤ 5% | 硬 |
| 固定容量 | 新增或改值的容量常量必须登记溢出行为 + 容量论证，且登记值与源码一致 | 硬 |

**豁免。** 超预算只能用 `waivers.json` 书面豁免：`metric`（精确指标名）、`reason`、`owner`、`approved_by`（必须是人；agent 的说法不算批准）、`expires`。过期或字段不全的条目无效。豁免只放行性能指标，**永远不改变证明分类**。

**与 ISO 26262 的对应。** ISO 26262-6 要求软件架构层面的资源使用分析（执行时间、存储、栈）并保留余量。本门禁对应关系：icount 路径长度 + P99 → 时间余量的趋势证据（不是 WCET 本身）；镜像段大小、静态预留、堆峰值、物理页 → 存储余量；栈最坏链 ≤ 50% → 栈余量；固定容量登记 → 资源上限与溢出行为的论证。WCET 结论需要真实目标硬件测量或静态 WCET 分析，本原型不提供，标为缺口。

**性能修复优先级（硬性顺序）。**
1. 保留快实现，证明它精化慢模型（证明工作量大，运行时零成本）。
2. 把运行时检查提为 `requires`，由调用方在证明里保证，删掉运行时检查。
3. 实在做不到，保留未证明的快路径，并如实标为“待证明”或“未覆盖”。
禁止以性能为理由把任何条目改标为“已证明”或其它更宽松的分类。

## D. 已知缺口（v1）

- 调度器 pick_next/上下文切换没有干净的 EL0 微基准：`sched_yield` 当前被 10 ms tick 绑定。需要内核内基准（在 EL1 用 CNTVCT 对 `schedule_on_cpu` 计时）或双线程 ping-pong 基准。
- futex 只测了非阻塞路径；wait→wake 的唤醒延迟需要双线程基准。
- 栈分析只看直接调用；间接调用（trait object、函数指针）和异常向量汇编的陷入帧需要另行补上（或改用 `-Z emit-stack-sizes` + 调用图工具）。
- 没有真实硬件 / PMU 周期数，没有 WCET。
- 堆峰值是自启动以来的全局峰值，不能按用例归因；需要“重置峰值”命令或按用例的分配计数。
