# SOP 报告模板

本模板给最终 SOP 使用。开发卡自测（`make build` / `make ut` / `make it` / `make sop-coverage`）不是最终 SOP，也不能代替 Lorenzo 手动验收。

缺任何一类覆盖率时，本报告不得记为通过，也不得请 Lorenzo 手动验收。覆盖率必须同时出现在本章和所附命令行日志原文里。只有报告或只有日志，都不算。

## 覆盖率（UT/IT/ST/形式化）

把 `make sop-coverage` 生成的 `coverage.md` 贴在这里。ST 主数字是用例覆盖，不是客人内核行覆盖。形式化分母不含 `oos`。

| 类 | 覆盖率 | 分子/分母 | 口径 | 来源 |
| --- | --- | --- | --- | --- |
| UT | `<ut>%` | `<covered>/<total>` 行 | host `--lib` llvm-cov，忽略 `tests/host/src/lib.rs`；低于 87% 记失败 | `coverage.log` |
| IT | `<it>%` | `<covered>/<total>` 行 | host `cargo llvm-cov --test '*'`，只含集成测试目标，不含 lib 单测；本卡不设下限 | `coverage.log` |
| ST | `<st>%` | `<passed>/<registered>` 用例；并列 `st_syscalls=<hit>/<registered>` 或 `unmeasured` | posixtest + sectest + guest cases + post-guest el0/skt/st。串口 `git_head` 必须等于 HEAD、`git_dirty=false`、`suite=sop`、迭代数等于 SOP 默认值，sectest/posixtest 等于源码登记数。不是客人内核行覆盖 | `SOP_RUN_DIR` 的 `serial.log` 与 `post-guest.log` |
| 形式化 | `<formal>%` | `proved/(proved+pending+tcb+assumed+uncovered)` | `oos` 不计入分母。`errors` 必须为 0 且 `status=PASS`，否则本格为 FAIL。CBMC 只并列；缺失时另起一行 `formal_cbmc=missing reason=...`，不改变 status | `make verus` 的 stdout 日志（`FORMAL_LOG`，必须带 `git_head` 与 `git_dirty=false`，且与 HEAD 同一提交） |

SOP-COVERAGE 原文（最后一行必须整行抄录，不得改写）：

```text
SOP-COVERAGE ut=<%>% it=<%>% st=<%>% formal=<%>% status=PASS|FAIL log=<coverage.log> report=<coverage.md> head=<40-hex> dirty=false run=<run-dir-name>
```

四类明细原文：

```text
SOP-COVERAGE-UT ...
SOP-COVERAGE-IT ...
SOP-COVERAGE-ST ...
SOP-COVERAGE-FORMAL ...
```

命令行日志原文附件路径（必须能打开，且与上表数字一致）：

- 原始日志：`target/coverage/sop/<UTC时间戳>-<short sha>/coverage.log`
- 报告片段：`target/coverage/sop/<UTC时间戳>-<short sha>/coverage.md`
- 机器可读副本：`target/coverage/sop/<UTC时间戳>-<short sha>/coverage.json`

任一类为 `missing`，或 `status=FAIL`，本章结论为不通过。

覆盖率门禁由 `scripts/test-sop-coverage.py` 与 `scripts/test-smros-vm-launcher.py` 的用例覆盖。形式化覆盖率要有数字，并附上 `make verus` 的 stdout 日志。

## 两台 CLI 自动化与 Lorenzo 手动验收

最终 SOP 同时需要两台 CLI 的自动化结果，以及 Lorenzo 在两台上手动键入 `hermes test-all sop` 的验收。主机脚本、`suite=` 开关或 `hermes-sop.sh` 不能代替这次键入。

| 项 | CLI-1 | CLI-2 |
| --- | --- | --- |
| 自动化提交 | `<sha>` | `<sha>` |
| 自动化结论 | 通过 / 不通过 / 未跑 | 通过 / 不通过 / 未跑 |
| 四类覆盖率 | 报告 + 日志原文 / 缺失 | 报告 + 日志原文 / 缺失 |
| Lorenzo 手动键入 | 未做 / 通过 / 不通过 | 未做 / 通过 / 不通过 |

smoke 不看 `verus=` / `cbmc-futex=` / `signal-wake-model=`。SOP 必须带形式化覆盖率。两台自动化或任一侧手动验收未通过时，本章结论为未验收。
