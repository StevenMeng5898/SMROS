// Verdict of one finished `hermes test-all` stage (pass / fail / unavailable
// counters). `counted_phase_pass` expands this for `HermesSuiteDisposition::Done`.
// The `verus` stage must call it with `allow_unavailable = false`: a missing
// Verus toolchain is an error, never a skip.
#[allow(unused_macros)]
macro_rules! smros_hermes_stage_verdict_body {
    ($pass:expr, $fail:expr, $unavailable:expr, $min_pass:expr, $allow_unavailable:expr) => {{
        if $fail != 0 {
            false
        } else if $unavailable > 0 {
            $allow_unavailable && $pass == 0
        } else {
            $pass >= $min_pass
        }
    }};
}
