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
    let start = source.find(&needle).unwrap_or_else(|| panic!("missing {name}"));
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
        assert!(body.contains("smros_hns_transfer") && body.contains("check_body!"), "{name}");
        assert!(body.contains("commit_body!"), "{name}");
        assert_eq!(body.matches("smros_plain_expr").count(), 2, "{name}");
        for token in ["while ", "for ", "loop", "if ", "match "] {
            assert!(!body.contains(token), "{name} contains {token}");
        }
    }
}

#[test]
fn handle_namespace_shared_file_has_no_methods() {
    let source = repo_file("src/syscall/handle_namespace_logic_shared.rs");
    assert!(!source.contains("impl<"));
    assert!(!source.contains("fn "));
}
