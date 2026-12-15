# PTY 录制 / 回放 / 失败证据

验证入口是在真实 `make run` 的交互 shell 里输入 `hermes test-all smoke` 或 `hermes test-all sop`。`scripts/hermes-sop.sh` 不是这条路径的入口。

同一时刻只能有一个真 QEMU。launcher 固定占 7070。启动会占 QEMU 的命令必须包在 `flock -o -w 60 /tmp/smros-gate.lock` 里，并且带上 `SMROS_GATE_LOCK_HELD=1`，否则 launcher 会继承锁 fd，别的 smoke 会一直等。录制和回放的 `--lock-wait` 默认 60 秒，更大的值也会被压到 60 秒；超时后打印持锁者和本机有没有 `qemu-system`，然后返回，不空等。本机没有 `qemu-system`、锁却被空闲的 `smros-vm-launcher` 占着时，工具会清掉那个空闲 launcher。有 QEMU 在跑就不杀别人的进程。

## 五个用法

```bash
# 1. 录下你在 make run 里手敲的会话（tmux 里做长 SOP）
python3 scripts/smros-shell-record.py --smp 8

# 2. 把会话收成回归用例
python3 scripts/smros-shell-record.py --session latest --to-case my-failure --force

# 3. 离线快用例，或真机回放 smoke
python3 scripts/smros-shell-replay.py --suite fast
flock -o -w 60 /tmp/smros-gate.lock env SMROS_GATE_LOCK_HELD=1 \
  python3 scripts/smros-shell-replay.py --hermes smoke --smp 2

# 4. 失败证据包（summary、excerpt、repro.sh、cli-prompt.md）
python3 scripts/sop-bundle.py --run target/pty-runs/<最新目录>

# 5. 只取证，不改代码
SMROS_LOOP_FIX=0 bash scripts/sop-loop.sh --mode assist --stage session:latest
```

回放 smoke 的通过标准：guest 打出 `Hermes test-all result: PASS`，summarizer `overall=PASS`，`post-guest.log` 里 el0、skt、st 三行都是 PASS。

## 证据包

`target/pty-runs/<run>/bundle/`（同时有一份在 `target/sop-bundles/<时间>/`）：

| 文件 | 内容 |
|---|---|
| `summary.md` | 失败种类、签名、敲的命令、seed、最后一轮、拒收码 |
| `serial-excerpt.log` | 失败点前 300 行 + 后 100 行；停滞则是最后 400 行 |
| `repro.sh` | 可执行。同签名打印 `REPRODUCED` |
| `cli-prompt.md` | 给本地 CLI 的修复任务卡 |
| `signature.txt` | 12 位签名。时间戳、地址、迭代号、seed 变了也不变 |

手敲失败要变成回归：先 `record`，再 `--to-case`。用例只许放宽格式，不许删掉对失败的检测。一行命令不得超过 255 字节。

## 自动修复开关

`SMROS_LOOP_FIX` 默认是 0，闭环只取证。等 M3-6 和 M4-6 都进了 `origin/master` 再 `export SMROS_LOOP_FIX=1`。即使打开，也只提交并只推已经建好的 `wi/<WI-ID>/<卡>` 分支。master 上拒绝推送。

同签名连续失败会退出 20，不会用同一个补丁空转。

## 限制

- 回放用新盘。录制时如果盘已经存在，导出的用例会警告：状态可能复现不了，需要时加 `--disk-from`。
- 换 `QEMU_SMP` 会重新编译。
- 长 SOP 放在 tmux 里。终端断开后，guest 不能从同一个 host session 续跑。
- 不要在 guest 里敲 `exit`（死循环）。结束用 QEMU 的 Ctrl-A 然后 X。
- 不要嵌套 QEMU。post-guest 的 el0/skt/st 一定在这次 `make run` 退出之后再跑。
- 最终 8 核 SOP 仍由人手动完成：`record --smp 8`，在 shell 里敲 `hermes test-all sop`。

## 标定结果

2026-12-14 返工。分支 `wi/WI-PTY-20261213/M2`。这一段替换旧结论。旧结论把 `0fbc9e3` 写成最终 HEAD，那是 amend 成 `7b540b0` 之前的文档版本，代码与 `7b540b0` 相同，不是这次推送的提交。本次从 M1 返工提交 `acf4c510d40cd990c6e24c62fbb31a9300d54ec1`（祖先包含 `7b540b0`）接着追加。推送提交的完整 SHA 记在回执 `05-receipt-M2-rework.md`，不要再把 `0fbc9e3` 当作 HEAD。

等待 `Hermes test-all result` 的总时限和停滞阈值是两件事。停滞仍是 profile 里的 `STALL_TIMEOUT`（smp2/smp4 为 600 秒）：距上次输出超过这个值才是 hang。总时限用 `scripts/run-hermes-campaign.sh` 的 `campaign_timeout`（`BOOT_TIMEOUT + POSIX_PHASE_BUDGET + iterations * T_ITER_BUDGET + HOST_STAGES_BUDGET + 600`）。smoke 默认 iterations=10，所以 smp2 是 9180 秒，smp4 是 8040 秒。到总时限时 kind 是 `timeout`，不是 hang。profile 没有给出 campaign timeout 时不设总时限，只按停滞判定。

- `--suite fast`（smp4）在 `7b540b0` 的代码上通过：`basic-state`、`sectest-sched`、`hermes-guard`。`sched set rr` 的实际输出是 `scheduler policy set to round-robin`（`SchedulePolicy::as_str`），用例已按这个格式改，没有删失败检测。
- 录制器真跑通过：提示符出现后敲 `echo hi`、`sched status`，Ctrl-A X 退出，`--to-case` 再回放为绿。
- 2026-12-14 上午那次 smp2/smp4 没有跑完，不是内核挂死。心跳在结束前 `last_output_age` 为 0–1 秒，进度是 645/1600、fail=0。回放把总时限设成了 600 秒停滞阈值，到点标成 hang。`pthread_rwlock_rdlock`（smp2 的 `2-3.c`、smp4 的 `2-2.c`）只是被截断时正在跑的用例。证据仍在 `target/pty-runs/20261214-101713-223591-smp2-hermes-smoke-smp2/bundle` 和 `target/pty-runs/20261214-102834-796561-smp4-hermes-smoke-smp4/bundle`。那一轮没有 posixtest 1600 的结果，post-guest 的 el0、skt、st 也没有跑，按功能标准是 smoke 未通过。这与 Verus、cbmc-futex、signal-wake-model 无关。
- 下面是把总时限和停滞阈值分开之后、在 `f2188b0` 上的重跑。通过标准是客人 summarizer `overall=PASS`，并且 post-guest 的 el0、skt、st 都是 PASS。不用 runner 退出码。Verus、cbmc-futex、signal-wake-model 不决定 smoke。
- smp2 重跑（`target/pty-runs/20261214-143316-838512-smp2-hermes-smoke-smp2`）：交互 shell 输入 `hermes test-all smoke`。客人 `posixtest=1600/1600 fail=0`，`sectest=103/0/0/0`，`overall=PASS`，`Hermes test-all result: PASS`。post-guest el0、skt、st 都是 PASS。日志 `git_head=f2188b0-dirty`（未提交的是本文件）。replay 退出码 1，summarizer 记了 `posix-event-commit`、`cpus-mask`、`commit-dirty`，不作为这次 smoke 的功能失败。
- smp4 重跑（`target/pty-runs/20261214-150027-545206-smp4-hermes-smoke-smp4`）：同一条客人命令。客人 `posixtest=1600/1600 fail=0`，`sectest=103/0/0/0`，`overall=PASS`，`Hermes test-all result: PASS`。post-guest el0、skt、st 都是 PASS。日志 `git_head=f2188b0-dirty`。replay 退出码 1，summarizer 记了 `cpus-mask`、`commit-dirty`，不作为这次 smoke 的功能失败。
- pre-SOP（`target/pty-runs/20261214-152727-017401-smp8-pre-sop-smp8`）：交互 shell 输入 `hermes test-all sop iterations=300 hostjobs_every=100 vmc=off posixtest=skip verus=skip cbmc-futex=skip signal-wake-model=skip futex-stress=skip posix-tool-test=skip posix-fetch=skip posix-audit=skip posix-build=skip posix-stage=skip`。第 34/300 轮 `testsc` 打出 `[FAIL] process/time path failed`，回放在客人结果行之前以 soft 结束，退出码 1。没有 post-guest。这不是 smoke 判定。
