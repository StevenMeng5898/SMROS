# Gate 用例：SOP 四类覆盖率

工单 WI-SOPCOV-20261215。6b 每次运行下列用例。实现与夹具：

- `scripts/test-sop-coverage.py`
- `scripts/testdata/sop-coverage/`
- 命令：`make sop-coverage-test`（已接入 `make test`）

| 编号 | 判定 | 测试 |
| --- | --- | --- |
| GC-SOPCOV-1 | 四类都有数字才 `status=PASS`、rc=0。UT≥87%；IT 为 `--test '*'`；ST 来自 head=HEAD、dirty=false、suite=sop、iterations=SOP 默认、posix 与 sectest 登记数（从源码读）；formal 为 errors=0 且 status=PASS 且 git_head=HEAD、git_dirty=false；最终行含 head=、dirty=、run= | `SopCoverageToolTests.test_gc_sopcov_1_all_four_pass` |
| GC-SOPCOV-2 | 任一类缺失，或 SOP 汇总看不到属于本次运行的主机侧通过行时，overall≠PASS（`coverage-missing`），rc≠0。包括 launcher ERR 后的旧日志、replay/record rc≠0、head 或 run 不符、串口伪造的 PASS 行 | `SopCoverageToolTests.test_each_missing_class_fails`、`SummarizerCoverageTests.test_gc_sopcov_2_missing_coverage_rejects_sop_pass`、`test_gc_sopcov_6_stale_and_forged_lines` |
| GC-SOPCOV-3 | `suite=smoke` 的汇总不因缺少覆盖率行而失败，也不看 `verus=` / `cbmc-futex=` / `signal-wake-model=` | `SummarizerCoverageTests.test_gc_sopcov_3_smoke_ignores_missing_coverage` |
| GC-SOPCOV-4 | ST 来源核对：commit 不一致、`-dirty`、suite=smoke、迭代数 10、sectest 登记数不符、posix selected<1600、无 serial.log、post-guest 缺项，各自 `st=missing reason=…`。n2：posix pass=1599/1600 与 sectest fail=1 保留百分比且 `st_status=FAIL reason=sop-functional`；selected=1599 仍是 `posix-count`。n5：一条横幅加预演 transcript 里的 `Hermes resume test-all` 行通过；两条横幅是 `suite-not-sop` | `SopCoverageToolTests.test_gc_sopcov_4_source_reasons`、`test_gc_sopcov_4_functional_counts_keep_the_number`、`test_gc_sopcov_4_resume_and_two_banners` |
| GC-SOPCOV-5 | 不带 `SOP_RUN_DIR` 直接报错 rc≠0；本卡改动的文件不含本机绝对路径；无 `--qemu-fallback`、`REHEARSAL_DONE` | `SopCoverageToolTests.test_gc_sopcov_5_no_run_dir_and_no_fallback` |
| GC-SOPCOV-6 | launcher/replay/record/summarizer 链：陈旧日志、ERR、rc≠0、head/run 不符、串口伪造。n1：`run-hermes-campaign.sh` 的覆盖率命令失败时，post-guest.log 写真实 `reason=rc7`，不是 `reason=rc0` | `SopCoverageToolTests.test_gc_sopcov_6_launcher_stale_log`、`test_gc_sopcov_6_replay_record_rc`、`test_n1_campaign_records_real_rc` |
| GC-SOPCOV-7 | IT 口径：cargo 命令含 `--test '*'`，不含 `--lib` / `--tests` | `SopCoverageToolTests.test_gc_sopcov_7_it_command` |
| GC-SOPCOV-8 | formal 严格：errors=5 status=PASS 判 FAIL；无 git_head 或 git_dirty=true 判 missing；文件级行不含 target、third_party。n3：串口里的 `PosixCoverageTracker` 字样仍是 `st_syscalls=unmeasured`。n4：命令行 `--ut-json` / `--it-json` 与 launcher context 里的这两项被拒绝 | `SopCoverageToolTests.test_gc_sopcov_8_formal_strict`、`test_gc_sopcov_4_tracker_stays_unmeasured`、`test_n4_cli_rejects_coverage_json` |
| GC-SOPCOV-9 | hns_contracts 不被放宽：相对 55adfee 经 rustfmt 归一化后无差异 | 回执中的 rustfmt diff（空）与 `make it` 对账，不在本脚本里改测试 |
| GC-SOPCOV-10 | 关闭条件：返工提交干净树上 `hermes test-all sop` 的运行目录，`make sop-coverage` 四类都有数字。别的提交的目录必须 commit-mismatch | 第二段回执；`test_gc_sopcov_4_source_reasons` 覆盖 commit-mismatch |
| GC-SOPCOV-11 | 三个调用方（`run-hermes-campaign.sh` 的 `sop_coverage_after_post_guest`、`smros-shell-replay.py` 的 `_sop_coverage`、`smros-shell-record.py` 的 `_append_sop_coverage`）在临时仓库根上被真正调用，假 launcher 的日志也写在这个临时根 | 输出无 Traceback；失败时第一行是 `SOP-COVERAGE … status=FAIL reason=launcher-`，fresh 时是本次 PASS 行。源码里 `--request-launcher` 之后的参数含 `--run-dir`，有 formal 时含 `--formal-log`。真实 checkout 的 `target/hermes-tests/sop-coverage.log` 内容与 mtime 不变（原来没有则测后仍没有）。`test_gc_sopcov_11_request_launcher_argv` |
| GC-SOPCOV-12 | 真实 make verus 的 stdout 交给 `formal_from_log`；再在临时仓库里用 subprocess 跑 `verus-final-summary.py` 的 `main()`，夹具除 `git_head` 一行外与取样文件逐行相同 | 真实 stdout：当前 head 为 pass，别的 head 为 commit-mismatch，去掉 `git_dirty` 为 missing，去掉 `git_head` 为 `no-git-head`。`main()` 的 stdout 第 1 行是 `git_head`，第 2 行是 `git_dirty=false`，最后一行是 `VERUS-SUMMARY` 且 `status=PASS`；这份 stdout 交给 `formal_from_log` 为 pass，百分比是数字。FINAL 文件仍是单行。`test_gc_sopcov_12_verus_stdout_binds_formal` |
| GC-SOPCOV-13 | 作业日志超过 64KB 时，从完整输出里按整行保留最后一条 `git_head`、`git_dirty` 和 `VERUS-SUMMARY`（噪声里的 `xgit_head=`、带前导空格的行不算），再接尾部；不超过 64KB 时落盘字节不变 | 三类行各恰好一条，交给 `formal_from_log` 为 pass。`test_truncated_log_keeps_formal_binding` |

smoke 判定仍然不看 `verus=` / `cbmc-futex=` / `signal-wake-model=`。
