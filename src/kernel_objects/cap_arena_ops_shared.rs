// Shared CapArena operation sequence: project, model macro, write back,
// rebuild links. The kernel methods and the kernel_objects harness expand
// the same macros, so skipping writeback or rebuild changes the proved code.
//
// Proof splices are caller-supplied. The kernel passes `[]`. The harness
// passes the invariants that tie α(rows) to the model slots.

macro_rules! smros_cap_arena_project_call {
    ($wrap:ident, $nodes:expr, $rows:expr, $slots:expr, $i:ident, $failed:ident, [$($inv:tt)*], [$($pre:tt)*], [$($step:tt)*], [$($after:tt)*]) => {
        smros_cap_alpha_project_body!(
            $wrap, $nodes, $rows, $slots, $i, $failed, [$($inv)*], [$($pre)*], [$($step)*], [$($after)*]
        )
    };
}

macro_rules! smros_cap_arena_writeback_call {
    ($wrap:ident, $rows:expr, $slots:expr, $p:ident, $failed:ident, [$($begin:tt)*], [$($pad_pre:tt)*], [$($pad:tt)*], [$($pad_step:tt)*], $i:ident, [$($inv:tt)*], [$($copy_pre:tt)*], [$($step:tt)*], [$($after:tt)*]) => {
        smros_cap_alpha_writeback_body!(
            $wrap, $rows, $slots, $p, $failed, [$($begin)*], [$($pad_pre)*], [$($pad)*], [$($pad_step)*], $i,
            [$($inv)*], [$($copy_pre)*], [$($step)*], [$($after)*]
        )
    };
}

macro_rules! smros_cap_arena_rebuild_call {
    ($wrap:ident, $nodes:expr, $i:ident, [$($clear_inv:tt)*], [$($clear_pre:tt)*], [$($clear_step:tt)*], $j:ident, $parent:ident, $old_first:ident, [$($link_inv:tt)*], [$($link_pre:tt)*], [$($link_ok:tt)*], [$($link_old:tt)*], [$($link_step:tt)*]) => {
        smros_cap_rebuild_links_body!(
            $wrap, $nodes, $i, [$($clear_inv)*], [$($clear_pre)*], [$($clear_step)*], $j, $parent, $old_first,
            [$($link_inv)*], [$($link_pre)*], [$($link_ok)*], [$($link_old)*], [$($link_step)*]
        )
    };
}

// Project every handle row, then run one model step. The caller supplies
// the model expansion so proof splices stay at the call site.
macro_rules! smros_cap_arena_project_then {
    ($wrap:ident, $nodes:expr, $rows:expr, $slots:expr, $i:ident, $failed:ident, [$($pinv:tt)*], [$($ppre:tt)*], [$($pstep:tt)*], [$($pafter:tt)*], [$($model:tt)*]) => {
        $wrap!({
            let projected = smros_cap_arena_project_call!(
                $wrap, $nodes, $rows, $slots, $i, $failed, [$($pinv)*], [$($ppre)*], [$($pstep)*], [$($pafter)*]
            );
            if projected { $($model)* } else { false }
        })
    };
}

// Count present nodes. `used` starts at 0 and stays at most the scan index,
// so the increment cannot overflow a usize.
macro_rules! smros_cap_arena_recompute_used_body {
    ($wrap:ident, $nodes:expr, $used:ident, $index:ident, [$($inv:tt)*], [$($pre:tt)*], [$($step:tt)*]) => {
        $wrap!({
            let mut $used: usize = 0;
            let mut $index: usize = 0;
            while $index < $nodes.len()
                $($inv)*
            {
                $($pre)*
                if $nodes[$index].present {
                    $used = $used + 1;
                }
                $index = $index + 1;
                $($step)*
            }
            $used
        })
    };
}

macro_rules! smros_cap_arena_writeback_then_rebuild {
    ($wrap:ident, $nodes:expr, $rows:expr, $slots:expr, $p:ident, $wfailed:ident, [$($wbegin:tt)*], [$($wpad_pre:tt)*], [$($wpad:tt)*], [$($wpad_step:tt)*], $wi:ident, [$($winv:tt)*], [$($wcopy:tt)*], [$($wstep:tt)*], [$($wafter:tt)*], $ri:ident, [$($rclear_inv:tt)*], [$($rclear_pre:tt)*], [$($rclear_step:tt)*], $rj:ident, $rparent:ident, $rold:ident, [$($rlink_inv:tt)*], [$($rlink_pre:tt)*], [$($rlink_ok:tt)*], [$($rlink_old:tt)*], [$($rlink_step:tt)*], [$($before_rebuild:tt)*], [$($done:tt)*], [$($fail:tt)*]) => {
        $wrap!({
            let wrote = smros_cap_arena_writeback_call!(
                $wrap, $rows, $slots, $p, $wfailed, [$($wbegin)*], [$($wpad_pre)*], [$($wpad)*], [$($wpad_step)*], $wi,
                [$($winv)*], [$($wcopy)*], [$($wstep)*], [$($wafter)*]
            );
            if wrote {
                $($before_rebuild)*
                smros_cap_arena_rebuild_call!(
                    $wrap, $nodes, $ri, [$($rclear_inv)*], [$($rclear_pre)*], [$($rclear_step)*], $rj, $rparent, $rold,
                    [$($rlink_inv)*], [$($rlink_pre)*], [$($rlink_ok)*], [$($rlink_old)*], [$($rlink_step)*]
                );
                $($done)*
                true
            } else {
                $($fail)*
                false
            }
        })
    };
}
