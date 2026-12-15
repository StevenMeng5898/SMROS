fn repo_file(rel: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(rel),
    )
    .unwrap_or_else(|error| panic!("read {rel}: {error}"))
}

fn method_body(source: &str, name: &str) -> String {
    let needle = format!("fn {name}(");
    let start = source
        .find(&needle)
        .unwrap_or_else(|| panic!("missing {name}"));
    let open = source[start..].find('{').unwrap() + start;
    let mut depth = 0usize;
    for (offset, byte) in source.as_bytes()[open..].iter().copied().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return source[open + 1..open + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unclosed {name}");
}

#[test]
fn handle_namespace_wrappers_are_single_macro_calls() {
    let source = repo_file("src/syscall/handle_namespace.rs");
    for name in ["lookup", "close", "insert_encoded", "free_slots"] {
        let body = method_body(&source, name);
        assert_eq!(body.matches("smros_hns_").count(), 1, "{name}");
        assert!(body.contains("smros_plain_expr"), "{name}");
        for token in ["while ", "for ", "loop", "if ", "match "] {
            assert!(!body.contains(token), "{name} contains {token}");
        }
    }
    for name in ["transfer_to", "transfer_within"] {
        let body = method_body(&source, name);
        assert!(
            body.contains("smros_hns_transfer") && body.contains("check_body!"),
            "{name}"
        );
        assert!(body.contains("commit_body!"), "{name}");
        assert_eq!(body.matches("smros_plain_expr").count(), 2, "{name}");
        for token in ["while ", "for ", "loop", "if ", "match "] {
            assert!(!body.contains(token), "{name} contains {token}");
        }
    }
}

#[test]
fn handle_namespace_shared_file_is_inside_verus() {
    let source = repo_file("verification/syscall/src/lib.rs");
    let verus_at = source.find("verus!").expect("verus!");
    let needle = "include!(\"../../../src/syscall/handle_namespace_logic_shared.rs\");";
    assert!(
        source[verus_at..].contains(needle),
        "shared include must appear after verus!"
    );
}

#[test]
fn handle_namespace_shared_file_has_no_methods() {
    let source = repo_file("src/syscall/handle_namespace_logic_shared.rs");
    assert!(!source.contains("impl<"));
    assert!(!source.contains("fn "));
}

fn ensures_of(source: &str, name: &str) -> String {
    let needle = format!("fn {name}");
    let start = source
        .find(&needle)
        .unwrap_or_else(|| panic!("missing {name}"));
    let ens = source[start..]
        .find("ensures")
        .unwrap_or_else(|| panic!("{name} has no ensures"))
        + start;
    let open = source[ens..]
        .find('{')
        .unwrap_or_else(|| panic!("{name} has no body"))
        + ens;
    source[ens..open].to_string()
}

#[test]
fn hns_mutating_ops_ensure_evolves() {
    let source = repo_file("verification/syscall/src/lib.rs");
    for name in [
        "verified_hns_close",
        "verified_hns_insert",
        "verified_hns_transfer_commit",
        "verified_hns_transfer_to",
        "verified_hns_transfer_within",
    ] {
        let ensures = ensures_of(&source, name);
        assert!(
            ensures.contains("hns_evolves("),
            "{name} ensures must mention hns_evolves(: {ensures}"
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SlotsUsage {
    readers: usize,
    report_field_accesses: usize,
    audited: usize,
    mid: usize,
    first: usize,
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn skip_ws(source: &str, mut index: usize) -> usize {
    while index < source.len() {
        let ch = source[index..].chars().next().unwrap();
        if ch.is_whitespace() {
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    index
}

fn ident_boundary(source: &str, index: usize) -> bool {
    index >= source.len() || !is_ident_char(source[index..].chars().next().unwrap())
}

fn receiver_before(source: &str, dot: usize) -> Option<&str> {
    let before = &source[..dot];
    let prev = before.chars().next_back()?;
    if !is_ident_char(prev) {
        return None;
    }
    let mut start = before.len();
    for (index, ch) in before.char_indices().rev() {
        if is_ident_char(ch) {
            start = index;
        } else {
            break;
        }
    }
    Some(&before[start..])
}

fn nearest_binding_rhs<'a>(before: &'a str, name: &str) -> Option<&'a str> {
    let mut best: Option<usize> = None;
    let mut search_from = 0;
    while let Some(rel) = before[search_from..].find("let") {
        let index = search_from + rel;
        let after_let = index + 3;
        let let_word = (index == 0 || !is_ident_char(before[..index].chars().next_back().unwrap()))
            && ident_boundary(before, after_let);
        if !let_word {
            search_from = after_let;
            continue;
        }
        let mut cursor = skip_ws(before, after_let);
        if before[cursor..].starts_with("mut") && ident_boundary(before, cursor + 3) {
            cursor = skip_ws(before, cursor + 3);
        }
        if before[cursor..].starts_with(name) && ident_boundary(before, cursor + name.len()) {
            cursor = skip_ws(before, cursor + name.len());
            if before[cursor..].starts_with('=') {
                best = Some(skip_ws(before, cursor + 1));
            }
        }
        search_from = after_let;
    }
    best.map(|rhs| &before[rhs..])
}

fn producer_call(rhs: &str, producer: &str) -> bool {
    rhs.starts_with(producer) && rhs[producer.len()..].starts_with('(')
}

fn slots_error(source: &str, at: usize, detail: &str) -> String {
    let line_no = source[..at].bytes().filter(|byte| *byte == b'\n').count() + 1;
    let start = source[..at].rfind('\n').map(|pos| pos + 1).unwrap_or(0);
    let end = source[at..]
        .find('\n')
        .map(|pos| at + pos)
        .unwrap_or(source.len());
    format!("line {line_no}: {detail}: {}", &source[start..end])
}

fn check_slots_usage(source: &str) -> Result<SlotsUsage, String> {
    let mut usage = SlotsUsage {
        readers: 0,
        report_field_accesses: 0,
        audited: 0,
        mid: 0,
        first: 0,
    };
    let mut cursor = 0;
    while let Some(rel) = source[cursor..].find(".slots") {
        let at = cursor + rel;
        let after = at + ".slots".len();
        let next = source[after..].chars().next();
        if next.is_some_and(is_ident_char) {
            let mut end = after;
            while end < source.len() {
                let ch = source[end..].chars().next().unwrap();
                if !is_ident_char(ch) {
                    break;
                }
                end += ch.len_utf8();
            }
            cursor = end;
            continue;
        }
        if source[after..].starts_with('(') {
            usage.readers += 1;
            cursor = after + 1;
            continue;
        }
        let Some(receiver) = receiver_before(source, at) else {
            return Err(slots_error(
                source,
                at,
                "receiver <none> is not an identifier immediately before .slots",
            ));
        };
        let producer = if receiver == "audited" {
            "audit_cap_slots"
        } else if receiver == "mid" || receiver == "first" {
            "cap_audit_all"
        } else {
            return Err(slots_error(
                source,
                at,
                &format!("receiver `{receiver}` is not in whitelist audited/mid/first"),
            ));
        };
        let bound = nearest_binding_rhs(&source[..at], receiver);
        if !bound.is_some_and(|rhs| producer_call(rhs, producer)) {
            return Err(slots_error(
                source,
                at,
                &format!("receiver `{receiver}` is not bound to {producer}("),
            ));
        }
        usage.report_field_accesses += 1;
        if receiver == "audited" {
            usage.audited += 1;
        } else if receiver == "mid" {
            usage.mid += 1;
        } else {
            usage.first += 1;
        }
        cursor = after;
    }
    if usage.readers == 0 {
        return Err("expected at least one .slots() reader".to_string());
    }
    if usage.report_field_accesses == 0 {
        return Err("expected at least one whitelisted report-field .slots access".to_string());
    }
    Ok(usage)
}

fn valid_report_slots_source() -> &'static str {
    "\
fn demo() {
    let audited = audit_cap_slots(arena, &rows);
    let first = cap_audit_all();
    let mid = cap_audit_all();
    for slot in handles.slots() {}
    let _ = report.slots_grew;
    let _n = audited.slots;
    let slots_grew = mid.slots > first.slots;
}
"
}

fn assert_rejected(source: &str) {
    assert!(check_slots_usage(source).is_err(), "{source}");
}

#[test]
fn handle_namespace_no_bypass_of_wrappers() {
    let source = repo_file("src/syscall/syscall.rs");
    let usage = check_slots_usage(&source).unwrap_or_else(|error| panic!("{error}"));
    assert!(usage.readers >= 1, "{usage:?}");
    assert!(usage.report_field_accesses >= 1, "{usage:?}");
    assert!(usage.audited >= 1, "{usage:?}");
    assert!(usage.mid >= 1, "{usage:?}");
    assert!(usage.first >= 1, "{usage:?}");
}

#[test]
fn handle_namespace_slots_field_is_private() {
    let source = repo_file("src/syscall/handle_namespace_logic_shared.rs");
    let start = source
        .find("pub struct HandleNamespace<T>")
        .expect("HandleNamespace");
    let slots_line = source[start..]
        .lines()
        .find(|line| line.contains("slots: Vec<HandleSlot<T>>"))
        .expect("slots field");
    assert!(
        slots_line.trim_start().starts_with("slots:"),
        "{slots_line}"
    );
    assert!(!slots_line.contains("pub"), "{slots_line}");
}

#[test]
fn accepts_master_report_forms_reader_and_distinct_field() {
    let usage =
        check_slots_usage(valid_report_slots_source()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(usage.readers, 1, "{usage:?}");
    assert_eq!(usage.audited, 1, "{usage:?}");
    assert_eq!(usage.mid, 1, "{usage:?}");
    assert_eq!(usage.first, 1, "{usage:?}");
    assert_eq!(usage.report_field_accesses, 3, "{usage:?}");
}

#[test]
fn rejects_handles_slots_index_assignment() {
    assert_rejected(&format!(
        "{}handles.slots[0] = x;\n",
        valid_report_slots_source()
    ));
}

#[test]
fn rejects_t_slots_assignment() {
    assert_rejected(&format!("{}t.slots = 3;\n", valid_report_slots_source()));
}

#[test]
fn rejects_cap_slots_len() {
    assert_rejected(&format!("{}cap.slots.len()\n", valid_report_slots_source()));
}

#[test]
fn rejects_self_handles_slots_push() {
    assert_rejected(&format!(
        "{}self.handles.slots.push(x)\n",
        valid_report_slots_source()
    ));
}

#[test]
fn rejects_newline_method_chain_slots() {
    assert_rejected(&format!(
        "{}let _n = resources.handles\n.slots\n.len();\n",
        valid_report_slots_source()
    ));
}

#[test]
fn rejects_mid_bound_to_other_fn() {
    assert_rejected(
        "\
fn demo() {
    let audited = audit_cap_slots(arena, &rows);
    let first = cap_audit_all();
    let mid = other_fn();
    for slot in handles.slots() {}
    let _n = audited.slots;
    let slots_grew = mid.slots > first.slots;
}
",
    );
}

#[test]
fn rejects_whitelist_receiver_without_binding() {
    assert_rejected(
        "\
fn demo() {
    let audited = audit_cap_slots(arena, &rows);
    let mid = cap_audit_all();
    for slot in handles.slots() {}
    let _n = audited.slots;
    let slots_grew = mid.slots > first.slots;
}
",
    );
}

#[test]
fn rejects_audited_bound_to_non_audit_cap_slots() {
    assert_rejected(
        "\
fn demo() {
    let audited = other_fn(arena, &rows);
    let first = cap_audit_all();
    let mid = cap_audit_all();
    for slot in handles.slots() {}
    let _n = audited.slots;
    let slots_grew = mid.slots > first.slots;
}
",
    );
}

fn assert_syscall_binding_swap_rejected(from: &str, to: &str) {
    let source = repo_file("src/syscall/syscall.rs");
    assert_eq!(source.matches(from).count(), 1, "{from}");
    assert!(check_slots_usage(&source).is_ok(), "{from}");
    let mutated = source.replacen(from, to, 1);
    assert!(check_slots_usage(&mutated).is_err(), "{from} -> {to}");
}

#[test]
fn syscall_audited_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected(
        "let audited = audit_cap_slots(",
        "let audited = other_fn(",
    );
}

#[test]
fn syscall_first_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected("let first = cap_audit_all(", "let first = other_fn(");
}

#[test]
fn syscall_mid_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected("let mid = cap_audit_all(", "let mid = other_fn(");
}
