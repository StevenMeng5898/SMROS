# Gate 用例：SOP 四类覆盖率

工单 WI-SOPCOV-20261215。6b 每次运行下列用例。实现与夹具：

- `scripts/test-sop-coverage.py`
- `scripts/testdata/sop-coverage/`
- 命令：`make sop-coverage-test`（已接入 `make test`）

| 编号 | 判定 | 测试 |
| --- | --- | --- |
| GC-SOPCOV-1 | 四类（UT、IT、ST、形式化）都有数字且 `VERUS-SUMMARY` 为 PASS、UT 不低于现有 87% 行覆盖下限时，`make sop-coverage` 的最后一行是 `status=PASS`，退出码 0 | `SopCoverageToolTests.test_gc_sopcov_1_all_four_pass` |
| GC-SOPCOV-2 | 任一类缺失，或 SOP 汇总看不到通过的 `SOP-COVERAGE` 行（含 `status=FAIL`）时，SOP 汇总 overall 不能为 PASS，理由 `coverage-missing`，退出码非零 | `SopCoverageToolTests.test_each_missing_class_fails` 与 `SummarizerCoverageTests.test_gc_sopcov_2_missing_coverage_rejects_sop_pass` |
| GC-SOPCOV-3 | `suite=smoke` 的汇总不因缺少覆盖率行而失败，也不把覆盖率算进 smoke 判定 | `SummarizerCoverageTests.test_gc_sopcov_3_smoke_ignores_missing_coverage` |

smoke 判定仍然不看 `verus=` / `cbmc-futex=` / `signal-wake-model=`。
