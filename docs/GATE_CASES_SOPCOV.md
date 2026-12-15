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
| GC-SOPCOV-11 | 三个调用方的真实 argv（`run-hermes-campaign.sh`、`smros-shell-replay.py`、`smros-shell-record.py`）经 subprocess 调 `--request-launcher`，假 launcher 走同一协议 | 无 Traceback/KeyError；失败或未知 token 输出显式 FAIL 行且不采用旧 PASS；正常完成时取本次 nonce 的 SOP-COVERAGE 行。`test_gc_sopcov_11_request_launcher_argv` |
| GC-SOPCOV-12 | 键入路径的 FORMAL_LOG 用 make verus 的 stdout 形状：`git_head`、`git_dirty=false` 紧挨在 `VERUS-SUMMARY` 之前 | 与 HEAD 一致时 formal 为 pass；去掉 `git_head` 为 `missing reason=no-git-head`。`test_gc_sopcov_12_verus_stdout_binds_formal` |

smoke 判定仍然不看 `verus=` / `cbmc-futex=` / `signal-wake-model=`。
