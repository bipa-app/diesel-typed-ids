//! What must not compile: each binary of `refused`, and the error its first line names.
//! With `integer-columns` on, an `Integer` reads into an id by design.
#![cfg(not(feature = "integer-columns"))]

use std::{collections::BTreeMap, path::Path, process::Command};

/// The errors `cargo check` gives each binary, as `error[E0116]: message`.
fn errors() -> BTreeMap<String, Vec<String>> {
    let output = Command::new(env!("CARGO"))
        .args(["check", "--package", "refused", "--bins", "--keep-going"])
        .args(["--locked", "--message-format", "json"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    let mut errors = BTreeMap::<String, Vec<String>>::new();
    for line in String::from_utf8(output.stdout).expect("UTF-8").lines() {
        let entry: serde_json::Value = serde_json::from_str(line).expect("a JSON message");
        let message = &entry["message"];
        if entry["reason"] != "compiler-message" || message["level"] != "error" {
            continue;
        }
        let target = entry["target"]["name"].as_str().expect("a target");
        let code = message["code"]["code"].as_str().unwrap_or("none");
        let text = message["message"].as_str().expect("a message");
        errors
            .entry(target.to_owned())
            .or_default()
            .push(format!("error[{code}]: {text}"));
    }
    errors
}

#[test]
fn no_code_makes_or_mistakes_an_id() {
    let errors = errors();
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("refused/src/bin");
    let mut refused = 0;
    for case in std::fs::read_dir(cases).expect("the cases") {
        let path = case.expect("a case").path();
        let name = path.file_stem().expect("a name").to_str().expect("UTF-8");
        let source = std::fs::read_to_string(&path).expect("the source");
        let first = source.lines().next().expect("a first line");
        let found = errors.get(name).map_or(&[][..], Vec::as_slice);
        if name == "control" {
            assert_eq!(found, [""; 0], "the control compiles");
            continue;
        }
        let expected = first
            .strip_prefix("//! ")
            .filter(|line| line.starts_with("error[E"))
            .unwrap_or_else(|| panic!("{name}: the first line names its error"));
        assert!(
            found.iter().any(|error| error.starts_with(expected)),
            "{name}: expected {expected}\nfound {found:#?}"
        );
        refused += 1;
    }
    assert_eq!(
        refused,
        errors.len(),
        "every case is refused, and only the cases"
    );
}
