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

fn prev_char(source: &str, index: usize) -> char {
    source[..index]
        .chars()
        .next_back()
        .expect("index is on a character boundary")
}

struct PinnedSlot {
    receiver: &'static str,
    function: &'static str,
    producer: &'static str,
}

/// 钉死表：新增合法的 CapAuditReport.slots 访问必须改此表并经设计与任务bot 审查。
const PINNED_SLOTS: &[PinnedSlot] = &[
    PinnedSlot {
        receiver: "audited",
        function: "cap_audit_all",
        producer: "audit_cap_slots",
    },
    PinnedSlot {
        receiver: "first",
        function: "security_probe_cap_arena_audit",
        producer: "cap_audit_all",
    },
    PinnedSlot {
        receiver: "mid",
        function: "security_probe_cap_arena_audit",
        producer: "cap_audit_all",
    },
];

const PIN_TABLE_NOTE: &str = "新增合法的 CapAuditReport.slots 访问必须改此表并经设计与任务bot 审查";

fn line_no(source: &str, at: usize) -> usize {
    let at = at.min(source.len());
    source[..at].bytes().filter(|byte| *byte == b'\n').count() + 1
}

fn err_at(source: &str, at: usize, tag: &str, detail: &str) -> String {
    let at = at.min(source.len());
    let line = line_no(source, at);
    let start = source[..at].rfind('\n').map(|pos| pos + 1).unwrap_or(0);
    let end = source[at..]
        .find('\n')
        .map(|pos| at + pos)
        .unwrap_or(source.len());
    let text = source[start..end].trim();
    format!("[{tag}] line {line}: {detail}: {text} ({PIN_TABLE_NOTE})")
}

fn blank_range(out: &mut [u8], start: usize, end: usize) {
    for byte in &mut out[start..end] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}

fn utf8_char_len(bytes: &[u8], index: usize) -> usize {
    if index >= bytes.len() {
        return 0;
    }
    let byte = bytes[index];
    let len = if byte < 0x80 {
        1
    } else if byte & 0xE0 == 0xC0 {
        2
    } else if byte & 0xF0 == 0xE0 {
        3
    } else if byte & 0xF8 == 0xF0 {
        4
    } else {
        1
    };
    if index + len > bytes.len() {
        1
    } else {
        len
    }
}

fn prev_is_ident(bytes: &[u8], index: usize) -> bool {
    index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_')
}

fn cooked_string_end(bytes: &[u8], index: usize) -> Result<usize, String> {
    let mut cursor = index + 1;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\\' {
            cursor += 1;
            if cursor >= bytes.len() {
                return Err("[lexer] unterminated string".to_string());
            }
            cursor += utf8_char_len(bytes, cursor);
            continue;
        }
        if bytes[cursor] == b'"' {
            return Ok(cursor + 1);
        }
        cursor += utf8_char_len(bytes, cursor);
    }
    Err("[lexer] unterminated string".to_string())
}

fn raw_string_end(bytes: &[u8], index: usize) -> Result<Option<usize>, String> {
    if index >= bytes.len() || bytes[index] != b'r' {
        return Ok(None);
    }
    let mut cursor = index + 1;
    let mut hashes = 0usize;
    while cursor < bytes.len() && bytes[cursor] == b'#' {
        hashes += 1;
        cursor += 1;
    }
    if cursor >= bytes.len() || bytes[cursor] != b'"' {
        return Ok(None);
    }
    cursor += 1;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"' {
            let after = cursor + 1;
            let hash_end = after + hashes;
            if hash_end <= bytes.len() && bytes[after..hash_end].iter().all(|byte| *byte == b'#') {
                return Ok(Some(hash_end));
            }
        }
        cursor += 1;
    }
    Err("[lexer] unterminated raw string".to_string())
}

fn char_literal_end(bytes: &[u8], index: usize) -> Option<usize> {
    if index >= bytes.len() || bytes[index] != b'\'' || index + 1 >= bytes.len() {
        return None;
    }
    if bytes[index + 1] == b'\\' {
        let mut cursor = index + 2;
        if cursor >= bytes.len() {
            return None;
        }
        cursor += utf8_char_len(bytes, cursor);
        while cursor < bytes.len() && bytes[cursor] != b'\'' {
            cursor += utf8_char_len(bytes, cursor);
        }
        if cursor < bytes.len() && bytes[cursor] == b'\'' {
            return Some(cursor + 1);
        }
        return None;
    }
    let cursor = index + 1 + utf8_char_len(bytes, index + 1);
    if cursor < bytes.len() && bytes[cursor] == b'\'' && bytes[index + 1] != b'\'' {
        Some(cursor + 1)
    } else {
        None
    }
}

fn try_literal(bytes: &[u8], index: usize) -> Result<Option<usize>, String> {
    if index >= bytes.len() {
        return Ok(None);
    }
    if !prev_is_ident(bytes, index) && bytes[index] == b'b' && index + 1 < bytes.len() {
        if bytes[index + 1] == b'"' {
            return cooked_string_end(bytes, index + 1).map(Some);
        }
        if bytes[index + 1] == b'\'' {
            return Ok(char_literal_end(bytes, index + 1));
        }
        if bytes[index + 1] == b'r' {
            return raw_string_end(bytes, index + 1);
        }
    }
    if !prev_is_ident(bytes, index) && bytes[index] == b'r' {
        return raw_string_end(bytes, index);
    }
    if bytes[index] == b'"' {
        return cooked_string_end(bytes, index).map(Some);
    }
    if bytes[index] == b'\'' {
        return Ok(char_literal_end(bytes, index));
    }
    Ok(None)
}

fn mask_rust_source(source: &str) -> Result<String, String> {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
            let mut end = index;
            while end < bytes.len() && bytes[end] != b'\n' {
                end += 1;
            }
            blank_range(&mut out, index, end);
            index = end;
            continue;
        }
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            let mut cursor = index + 2;
            let mut depth = 1i32;
            while cursor < bytes.len() && depth > 0 {
                if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
                    depth += 1;
                    cursor += 2;
                } else if cursor + 1 < bytes.len()
                    && bytes[cursor] == b'*'
                    && bytes[cursor + 1] == b'/'
                {
                    depth -= 1;
                    cursor += 2;
                } else {
                    cursor += 1;
                }
            }
            if depth > 0 {
                return Err("[lexer] unterminated block comment".to_string());
            }
            blank_range(&mut out, index, cursor);
            index = cursor;
            continue;
        }
        if let Some(end) = try_literal(bytes, index)? {
            if end <= index {
                return Err("[lexer] literal did not advance".to_string());
            }
            blank_range(&mut out, index, end);
            index = end;
            continue;
        }
        index += 1;
    }
    String::from_utf8(out).map_err(|error| format!("[lexer] masked source is not utf-8: {error}"))
}

fn count_bare_dot_slots(source: &str) -> usize {
    let mut count = 0usize;
    let mut cursor = 0usize;
    while let Some(rel) = source[cursor..].find(".slots") {
        let at = cursor + rel;
        let after = at + ".slots".len();
        let next = source[after..].chars().next();
        let continues_ident = next.is_some_and(is_ident_char);
        let is_reader = next == Some('(');
        if !continues_ident && !is_reader {
            count += 1;
        }
        cursor = after;
    }
    count
}

fn match_brace(masked: &str, open: usize) -> Option<usize> {
    let bytes = masked.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 0i32;
    for (offset, byte) in bytes[open..].iter().copied().enumerate() {
        if byte == b'{' {
            depth += 1;
        } else if byte == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

fn find_fn_body(masked: &str, name: &str) -> Result<(usize, usize), String> {
    let mut hits = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = masked[search..].find("fn") {
        let at = search + rel;
        let after_fn = at + 2;
        let start_ok = at == 0 || !is_ident_char(prev_char(masked, at));
        if start_ok && ident_boundary(masked, after_fn) {
            let cursor = skip_ws(masked, after_fn);
            if masked[cursor..].starts_with(name) && ident_boundary(masked, cursor + name.len()) {
                let after_name = cursor + name.len();
                let Some(brace_rel) = masked[after_name..].find('{') else {
                    return Err(format!("[lexer] fn {name} has no body ({PIN_TABLE_NOTE})"));
                };
                let open = after_name + brace_rel;
                let Some(close) = match_brace(masked, open) else {
                    return Err(format!(
                        "[lexer] unclosed body of fn {name} ({PIN_TABLE_NOTE})"
                    ));
                };
                hits.push((open, close));
            }
        }
        search = after_fn;
    }
    if hits.len() != 1 {
        return Err(format!(
            "[fn-not-unique] fn {name} count {} ({PIN_TABLE_NOTE})",
            hits.len()
        ));
    }
    Ok(hits[0])
}

fn locate_bodies(masked: &str) -> Result<Vec<(&'static str, usize, usize)>, String> {
    let mut bodies = Vec::new();
    for pin in PINNED_SLOTS {
        if bodies.iter().any(|(name, _, _)| *name == pin.function) {
            continue;
        }
        let (open, close) = find_fn_body(masked, pin.function)?;
        bodies.push((pin.function, open, close));
    }
    Ok(bodies)
}

fn body_for(bodies: &[(&str, usize, usize)], function: &str) -> (usize, usize) {
    bodies
        .iter()
        .find(|(name, _, _)| *name == function)
        .map(|(_, open, close)| (*open, *close))
        .unwrap_or_else(|| panic!("missing pinned function {function}"))
}

fn pin_for(receiver: &str) -> Option<&'static PinnedSlot> {
    PINNED_SLOTS.iter().find(|pin| pin.receiver == receiver)
}

fn slots_field_dot(masked: &str, slots_at: usize) -> Option<(usize, bool)> {
    let mut rest = &masked[..slots_at];
    let mut saw_ws = false;
    loop {
        let ch = rest.chars().next_back()?;
        if ch.is_whitespace() {
            saw_ws = true;
            rest = &rest[..rest.len() - ch.len_utf8()];
            continue;
        }
        if ch == '.' {
            let dot = rest.len() - ch.len_utf8();
            return Some((dot, saw_ws));
        }
        return None;
    }
}

fn receiver_touching_dot(masked: &str, dot: usize) -> Option<(usize, &str)> {
    if dot == 0 {
        return None;
    }
    let before = &masked[..dot];
    let ch = before.chars().next_back()?;
    if !is_ident_char(ch) {
        return None;
    }
    let mut start = before.len();
    for (idx, ch) in before.char_indices().rev() {
        if is_ident_char(ch) {
            start = idx;
        } else {
            break;
        }
    }
    Some((start, &before[start..]))
}

fn prefixed(masked: &str, ident_at: usize) -> bool {
    let mut end = ident_at;
    while end > 0 {
        let ch = prev_char(masked, end);
        if !ch.is_whitespace() {
            break;
        }
        end -= ch.len_utf8();
    }
    if end >= 2 && masked.as_bytes()[end - 2] == b':' && masked.as_bytes()[end - 1] == b':' {
        return true;
    }
    end >= 1 && masked.as_bytes()[end - 1] == b'.'
}

fn word_positions(hay: &str, name: &str) -> Vec<usize> {
    if name.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = hay[cursor..].find(name) {
        let at = cursor + rel;
        let end = at + name.len();
        let start_ok = at == 0 || !is_ident_char(prev_char(hay, at));
        if start_ok && ident_boundary(hay, end) {
            found.push(at);
        }
        cursor = at + 1;
    }
    found
}

fn ends_with_word(before: &str, word: &str) -> bool {
    let trimmed = before.trim_end();
    if !trimmed.ends_with(word) {
        return false;
    }
    let start = trimmed.len() - word.len();
    start == 0 || !is_ident_char(prev_char(trimmed, start))
}

fn is_plain_field_use(masked: &str, at: usize, name: &str) -> bool {
    let end = at + name.len();
    masked[end..].starts_with('.') && !prefixed(masked, at)
}

fn is_let_equals(masked: &str, at: usize, name: &str) -> bool {
    ends_with_word(&masked[..at], "let") && masked[at + name.len()..].trim_start().starts_with('=')
}

fn is_exact_let(masked: &str, at: usize, name: &str, producer: &str) -> bool {
    if !is_let_equals(masked, at, name) {
        return false;
    }
    let after_eq = masked[at + name.len()..].trim_start();
    let after_eq = after_eq[1..].trim_start();
    after_eq.starts_with(producer) && after_eq[producer.len()..].starts_with('(')
}

fn scan_slots(
    source: &str,
    masked: &str,
    bodies: &[(&str, usize, usize)],
) -> Result<SlotsUsage, String> {
    let mut usage = SlotsUsage {
        readers: 0,
        report_field_accesses: 0,
        audited: 0,
        mid: 0,
        first: 0,
    };
    let mut search = 0usize;
    while let Some(rel) = masked[search..].find("slots") {
        let at = search + rel;
        let end = at + "slots".len();
        let start_ok = at == 0 || !is_ident_char(prev_char(masked, at));
        if start_ok && ident_boundary(masked, end) {
            if let Some((dot, saw_ws)) = slots_field_dot(masked, at) {
                if saw_ws {
                    return Err(err_at(
                        source,
                        dot,
                        "ws-after-dot",
                        "whitespace between '.' and slots",
                    ));
                }
                if masked[end..].starts_with('(') {
                    usage.readers += 1;
                } else {
                    let Some((recv_at, receiver)) = receiver_touching_dot(masked, dot) else {
                        return Err(err_at(
                            source,
                            dot,
                            "receiver-missing",
                            "no identifier immediately before '.'",
                        ));
                    };
                    let Some(pin) = pin_for(receiver) else {
                        return Err(err_at(
                            source,
                            dot,
                            "receiver-not-whitelisted",
                            &format!("receiver `{receiver}` is not audited/first/mid"),
                        ));
                    };
                    if prefixed(masked, recv_at) {
                        return Err(err_at(
                            source,
                            recv_at,
                            "receiver-prefixed",
                            &format!("receiver `{receiver}` is prefixed by '.' or '::'"),
                        ));
                    }
                    let (open, close) = body_for(bodies, pin.function);
                    if at <= open || at >= close {
                        return Err(err_at(
                            source,
                            at,
                            "outside-body",
                            &format!("receiver `{receiver}` is outside fn {}", pin.function),
                        ));
                    }
                    usage.report_field_accesses += 1;
                    if receiver == "audited" {
                        usage.audited += 1;
                    } else if receiver == "first" {
                        usage.first += 1;
                    } else if receiver == "mid" {
                        usage.mid += 1;
                    }
                }
            }
        }
        search = at + 1;
    }
    Ok(usage)
}

fn check_bindings(
    source: &str,
    masked: &str,
    bodies: &[(&str, usize, usize)],
) -> Result<(), String> {
    for pin in PINNED_SLOTS {
        let (open, close) = body_for(bodies, pin.function);
        let start = open + 1;
        let body = &masked[start..close];
        let mut binds = Vec::new();
        for rel in word_positions(body, pin.receiver) {
            let at = start + rel;
            if is_plain_field_use(masked, at, pin.receiver) {
                continue;
            }
            if is_exact_let(masked, at, pin.receiver, pin.producer) {
                binds.push(at);
                continue;
            }
            if is_let_equals(masked, at, pin.receiver) {
                return Err(err_at(
                    source,
                    at,
                    "binding-producer",
                    &format!(
                        "receiver `{}` must be let {} = {}(",
                        pin.receiver, pin.receiver, pin.producer
                    ),
                ));
            }
            return Err(err_at(
                source,
                at,
                "shadow-form",
                &format!(
                    "receiver `{}` occurrence is not a let binding or field use",
                    pin.receiver
                ),
            ));
        }
        if binds.len() != 1 {
            return Err(format!(
                "[binding-count] line {}: receiver `{}` bindings={} in fn {} ({PIN_TABLE_NOTE})",
                line_no(source, open),
                pin.receiver,
                binds.len(),
                pin.function
            ));
        }
        let bind_at = binds[0];
        for rel in word_positions(body, pin.receiver) {
            let at = start + rel;
            if is_plain_field_use(masked, at, pin.receiver) && at < bind_at {
                return Err(err_at(
                    source,
                    at,
                    "use-before-binding",
                    &format!("receiver `{}` is used before its let binding", pin.receiver),
                ));
            }
        }
    }
    Ok(())
}

fn check_slots_usage(source: &str) -> Result<SlotsUsage, String> {
    let masked = mask_rust_source(source)?;
    if let Some(at) = masked.find("r#slots") {
        return Err(err_at(
            source,
            at,
            "raw-ident",
            "r#slots is not the slots field",
        ));
    }
    let raw_bare = count_bare_dot_slots(source);
    let masked_bare = count_bare_dot_slots(&masked);
    if raw_bare != masked_bare {
        return Err(format!(
            "[raw-mask-mismatch] raw={raw_bare} masked={masked_bare} ({PIN_TABLE_NOTE})"
        ));
    }
    let bodies = locate_bodies(&masked)?;
    let usage = scan_slots(source, &masked, &bodies)?;
    check_bindings(source, &masked, &bodies)?;
    if usage.readers == 0 {
        return Err(format!(
            "expected at least one .slots() reader ({PIN_TABLE_NOTE})"
        ));
    }
    if usage.report_field_accesses == 0 {
        return Err(format!(
            "expected at least one whitelisted report-field .slots access ({PIN_TABLE_NOTE})"
        ));
    }
    Ok(usage)
}

fn check_slots_exact(source: &str) -> Result<SlotsUsage, String> {
    let usage = check_slots_usage(source)?;
    if usage.audited != 1 || usage.first != 1 || usage.mid != 1 || usage.report_field_accesses != 3
    {
        return Err(format!(
            "[count] audited={} first={} mid={} report_field_accesses={} ({PIN_TABLE_NOTE})",
            usage.audited, usage.first, usage.mid, usage.report_field_accesses
        ));
    }
    Ok(usage)
}

const DEFAULT_AUDIT_BODY: &str = "\
    let audited = audit_cap_slots(arena, &rows);
    let _n = audited.slots;
";

const DEFAULT_PROBE_BODY: &str = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
";

fn fixture(audit_body: &str, probe_body: &str) -> String {
    format!(
        "fn cap_audit_all() {{\n{audit_body}}}\nfn security_probe_cap_arena_audit() {{\n{probe_body}}}\nfn reader() {{ let _ = handles.slots(); }}\n"
    )
}

fn base_fixture() -> String {
    fixture(DEFAULT_AUDIT_BODY, DEFAULT_PROBE_BODY)
}

fn assert_tag(source: &str, tag: &str) {
    let err = check_slots_usage(source).expect_err(source);
    assert!(
        err.contains(tag),
        "expected {tag} in:\n{err}\n--- source ---\n{source}"
    );
}

fn assert_tag_has(source: &str, tag: &str, needle: &str) {
    let err = check_slots_usage(source).expect_err(source);
    assert!(
        err.contains(tag),
        "expected {tag} in:\n{err}\n--- source ---\n{source}"
    );
    assert!(err.contains(needle), "expected {needle} in:\n{err}");
}

#[test]
fn handle_namespace_no_bypass_of_wrappers() {
    let source = repo_file("src/syscall/syscall.rs");
    let usage = check_slots_exact(&source).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(usage.audited, 1, "{usage:?}");
    assert_eq!(usage.first, 1, "{usage:?}");
    assert_eq!(usage.mid, 1, "{usage:?}");
    assert_eq!(usage.report_field_accesses, 3, "{usage:?}");
    assert!(usage.readers >= 1, "{usage:?}");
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
fn accepts_real_syscall_shape() {
    let source = repo_file("src/syscall/syscall.rs");
    let usage = check_slots_exact(&source).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(usage.audited, 1, "{usage:?}");
    assert_eq!(usage.first, 1, "{usage:?}");
    assert_eq!(usage.mid, 1, "{usage:?}");
    assert_eq!(usage.report_field_accesses, 3, "{usage:?}");
    assert!(usage.readers >= 1, "{usage:?}");
}

#[test]
fn accepts_reader_forms() {
    check_slots_usage(&base_fixture()).unwrap_or_else(|error| panic!("base fixture: {error}"));
    let src = format!(
        "{}\nfn chain() {{\n    let _ = handles.slots();\n    let _ = state\n        .slots();\n}}\n",
        base_fixture()
    );
    let usage = check_slots_usage(&src).unwrap_or_else(|error| panic!("{error}\n{src}"));
    assert!(usage.readers >= 3, "{usage:?}");
    let real = repo_file("src/syscall/syscall.rs");
    let anchor = "let slots_grew = mid.slots > first.slots;";
    assert_eq!(real.matches(anchor).count(), 1, "{anchor}");
    let extra = real.replacen(
        anchor,
        "let _reader = handles.slots();\n    let slots_grew = mid.slots > first.slots;",
        1,
    );
    let exact = check_slots_exact(&extra).unwrap_or_else(|error| panic!("{error}"));
    assert!(exact.readers >= 6, "{exact:?}");
    assert_eq!(exact.report_field_accesses, 3, "{exact:?}");
}

#[test]
fn accepts_distinct_identifier() {
    let src = format!(
        "{}\nfn g() {{ let _ = report.slots_grew; }}\n",
        base_fixture()
    );
    let usage = check_slots_usage(&src).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(usage.report_field_accesses, 3, "{usage:?}");
    assert_eq!(usage.audited, 1, "{usage:?}");
    assert_eq!(usage.first, 1, "{usage:?}");
    assert_eq!(usage.mid, 1, "{usage:?}");
}

#[test]
fn lexer_masks_comment_string_char_raw() {
    let src = concat!(
        "fn f() {\n",
        "    // comment { not code\n",
        "    /* block { comment */\n",
        "    let _ = \"str { \\\" \";\n",
        "    let _ = r\"raw {\";\n",
        "    let _ = r#\"raw hash { \"#;\n",
        "    let _ = b\"byte {\";\n",
        "    let _ = br#\"byte raw { \"#;\n",
        "    let _ = '{';\n",
        "    let _ = '\\'';\n",
        "    let _ = 1;\n",
        "}\n",
    );
    let masked = mask_rust_source(src).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(masked.len(), src.len(), "{masked}");
    assert_eq!(
        masked.bytes().filter(|byte| *byte == b'\n').count(),
        src.bytes().filter(|byte| *byte == b'\n').count()
    );
    assert_eq!(masked.matches('{').count(), 1, "{masked}");
    assert_eq!(masked.matches('}').count(), 1, "{masked}");
    assert!(!masked.contains("comment"), "{masked}");
    assert!(!masked.contains("str"), "{masked}");
    assert!(!masked.contains("raw"), "{masked}");
    assert!(!masked.contains("byte"), "{masked}");
}

#[test]
fn mut_param_shadow_in_probe_body() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    fn inj(mid: &mut HandleNamespace<u32>) { mid.slots.clear(); }
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(&fixture(DEFAULT_AUDIT_BODY, probe), "[shadow-form]", "mid");
}

#[test]
fn mut_param_shadow_outside_bodies() {
    let src = format!(
        "{}fn inj(mid: &mut HandleNamespace<u32>) {{ mid.slots.clear(); }}\n",
        base_fixture()
    );
    assert_tag_has(&src, "[outside-body]", "mid");
}

#[test]
fn mut_prefixed_receiver_dot() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let _ = s.first.slots;
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[receiver-prefixed]",
        "first",
    );
}

#[test]
fn mut_closure_param() {
    let audit = "\
    let audited = audit_cap_slots(arena, &rows);
    let _c = |audited: &mut X| audited.slots.clear();
    let _n = audited.slots;
";
    assert_tag_has(
        &fixture(audit, DEFAULT_PROBE_BODY),
        "[shadow-form]",
        "audited",
    );
}

#[test]
fn mut_if_let_binding() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    if let Some(first) = o { first.slots.push(x); }
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[shadow-form]",
        "first",
    );
}

#[test]
fn mut_for_binding() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    for mid in v.iter_mut() { mid.slots.clear(); }
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(&fixture(DEFAULT_AUDIT_BODY, probe), "[shadow-form]", "mid");
}

#[test]
fn mut_comment_fake_binding() {
    let probe = "\
    let first = cap_audit_all();
    // let mid = cap_audit_all();
    let mid = other_fn();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-producer]",
        "mid",
    );
}

#[test]
fn mut_string_fake_binding() {
    let probe = "\
    let first = cap_audit_all();
    let _s = \"let mid = cap_audit_all();\";
    let mid = other_fn();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-producer]",
        "mid",
    );
}

#[test]
fn mut_match_arm_binding() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    match o { Some(mid) => { let _ = 1; } None => {} }
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(&fixture(DEFAULT_AUDIT_BODY, probe), "[shadow-form]", "mid");
}

#[test]
fn mut_path_prefixed_receiver() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let _ = x::mid.slots;
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[receiver-prefixed]",
        "mid",
    );
}

#[test]
fn mut_extra_whitelist_name() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let _ = last.slots;
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[receiver-not-whitelisted]",
        "last",
    );
}

#[test]
fn mut_use_outside_bodies() {
    let src = format!(
        "{}fn other() {{\n    let mid = cap_audit_all();\n    let _ = mid.slots;\n}}\n",
        base_fixture()
    );
    assert_tag_has(&src, "[outside-body]", "mid");
}

#[test]
fn mut_whitelist_in_wrong_function() {
    let audit = "\
    let audited = audit_cap_slots(arena, &rows);
    let _n = audited.slots;
    let _x = first.slots;
";
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
    let _y = audited.slots;
";
    assert_tag(&fixture(audit, probe), "[outside-body]");
}

#[test]
fn mut_duplicate_binding() {
    let probe = "\
    let first = cap_audit_all();
    let mid = cap_audit_all();
    let mid = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-count]",
        "mid",
    );
}

#[test]
fn mut_binding_swapped_producer_audited() {
    let audit = "\
    let audited = other_fn(arena, &rows);
    let _n = audited.slots;
";
    assert_tag_has(
        &fixture(audit, DEFAULT_PROBE_BODY),
        "[binding-producer]",
        "audited",
    );
}

#[test]
fn mut_binding_swapped_producer_first() {
    let probe = "\
    let first = other_fn();
    let mid = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-producer]",
        "first",
    );
}

#[test]
fn mut_binding_swapped_producer_mid() {
    let probe = "\
    let first = cap_audit_all();
    let mid = other_fn();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-producer]",
        "mid",
    );
}

#[test]
fn mut_no_binding() {
    let probe = "\
    let first = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[binding-count]",
        "mid",
    );
}

#[test]
fn mut_ws_after_dot() {
    let src = format!("{}fn g() {{ let _ = t. slots; }}\n", base_fixture());
    assert_tag(&src, "[ws-after-dot]");
}

#[test]
fn mut_raw_ident() {
    let src = format!("{}fn g() {{ let _ = t.r#slots; }}\n", base_fixture());
    assert_tag(&src, "[raw-ident]");
}

#[test]
fn mut_fn_not_unique() {
    let src = format!("{}fn cap_audit_all() {{ let _ = 1; }}\n", base_fixture());
    assert_tag(&src, "[fn-not-unique]");
}

#[test]
fn mut_comment_mentions_slots() {
    let src = format!("{}// x.slots\n", base_fixture());
    assert_tag(&src, "[raw-mask-mismatch]");
}

#[test]
fn mut_handles_slots_index() {
    let src = format!("{}fn g() {{ handles.slots[0] = x; }}\n", base_fixture());
    assert_tag_has(&src, "[receiver-not-whitelisted]", "handles");
}

#[test]
fn mut_t_slots_assign() {
    let src = format!("{}fn g() {{ t.slots = 3; }}\n", base_fixture());
    assert_tag_has(&src, "[receiver-not-whitelisted]", "t");
}

#[test]
fn mut_cap_slots_len() {
    let src = format!("{}fn g() {{ cap.slots.len() }}\n", base_fixture());
    assert_tag_has(&src, "[receiver-not-whitelisted]", "cap");
}

#[test]
fn mut_self_handles_slots_push() {
    let src = format!(
        "{}fn g() {{ self.handles.slots.push(x); }}\n",
        base_fixture()
    );
    assert_tag_has(&src, "[receiver-not-whitelisted]", "handles");
}

#[test]
fn mut_newline_chain() {
    let src = format!(
        "{}fn g() {{\n    let _n = resources.handles\n.slots\n.len();\n}}\n",
        base_fixture()
    );
    assert_tag(&src, "[receiver-missing]");
}

fn assert_real_extra_count(anchor: &str, added: &str) {
    let source = repo_file("src/syscall/syscall.rs");
    assert_eq!(source.matches(anchor).count(), 1, "{anchor}");
    check_slots_exact(&source).unwrap_or_else(|error| panic!("{error}"));
    let mutated = source.replacen(anchor, &format!("{anchor}{added}"), 1);
    check_slots_usage(&mutated).unwrap_or_else(|error| panic!("usage should pass: {error}"));
    let err = check_slots_exact(&mutated).expect_err("exact count should fail");
    assert!(err.contains("[count]"), "{err}");
}

#[test]
fn mut_real_extra_audited_use() {
    assert_real_extra_count(
        "let audited = audit_cap_slots(arena, &rows);\n",
        "let _extra = audited.slots;\n",
    );
}

#[test]
fn mut_real_extra_first_use() {
    assert_real_extra_count(
        "let first = cap_audit_all();\n",
        "let _extra = first.slots;\n",
    );
}

#[test]
fn mut_real_extra_mid_use() {
    assert_real_extra_count("let mid = cap_audit_all();\n", "let _extra = mid.slots;\n");
}

#[test]
fn mut_lexer_lifetime_does_not_hide_code() {
    let src = format!(
        "{}fn f<'a>(x: &'a X) {{ x.slots.clear(); }}\n",
        base_fixture()
    );
    assert_tag_has(&src, "[receiver-not-whitelisted]", "x");
}

#[test]
fn mut_lexer_unterminated() {
    for src in [
        "fn f() { let _ = \"abc; }",
        "fn f() { /* comment",
        "fn f() { let _ = r\"abc; }",
    ] {
        let err = check_slots_usage(src).expect_err(src);
        assert!(err.contains("[lexer]"), "{src}\n{err}");
    }
}

#[test]
fn mut_use_before_binding() {
    let probe = "\
    let first = cap_audit_all();
    let _early = mid.slots;
    let mid = cap_audit_all();
    let slots_grew = mid.slots > first.slots;
";
    assert_tag_has(
        &fixture(DEFAULT_AUDIT_BODY, probe),
        "[use-before-binding]",
        "mid",
    );
}

fn assert_syscall_binding_swap_rejected(from: &str, to: &str, receiver: &str) {
    let source = repo_file("src/syscall/syscall.rs");
    assert_eq!(source.matches(from).count(), 1, "{from}");
    assert!(check_slots_exact(&source).is_ok(), "{from}");
    let mutated = source.replacen(from, to, 1);
    let err = check_slots_usage(&mutated).expect_err("swap should fail");
    assert!(err.contains("[binding-producer]"), "{from} -> {to}: {err}");
    assert!(err.contains(receiver), "{err}");
}

#[test]
fn syscall_audited_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected(
        "let audited = audit_cap_slots(",
        "let audited = other_fn(",
        "audited",
    );
}

#[test]
fn syscall_first_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected(
        "let first = cap_audit_all(",
        "let first = other_fn(",
        "first",
    );
}

#[test]
fn syscall_mid_binding_swap_is_rejected() {
    assert_syscall_binding_swap_rejected("let mid = cap_audit_all(", "let mid = other_fn(", "mid");
}
