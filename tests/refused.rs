//! What must not compile: each binary of `refused`. Its first line is the error it stops on, and
//! every error it gives is on a line marked `// refused`, at its end or, where rustfmt moves it, below.
//! None suggests to dereference an id: its number would compile, and find another table's row.
//! With `plain-columns` on, a plain `Integer` reads into an id by design.
#![cfg(not(feature = "plain-columns"))]

use std::{collections::BTreeMap, path::Path, process::Command};

struct Refusal {
    /// `error[E0116]: message`
    text: String,
    lines: Vec<u64>,
    /// What cargo prints.
    rendered: String,
}

/// The errors `cargo check` gives each binary.
fn refusals() -> BTreeMap<String, Vec<Refusal>> {
    let output = Command::new(env!("CARGO"))
        .args(["check", "--package", "refused", "--bins", "--keep-going"])
        .args(["--locked", "--message-format", "json"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    let mut refusals = BTreeMap::<String, Vec<Refusal>>::new();
    for line in String::from_utf8(output.stdout).expect("UTF-8").lines() {
        let entry: serde_json::Value = serde_json::from_str(line).expect("a JSON message");
        let message = &entry["message"];
        if entry["reason"] != "compiler-message" || message["level"] != "error" {
            continue;
        }
        let target = entry["target"]["name"].as_str().expect("a target");
        let code = message["code"]["code"].as_str().unwrap_or("none");
        let text = message["message"].as_str().expect("a message");
        let spans = message["spans"].as_array().expect("spans");
        refusals
            .entry(target.to_owned())
            .or_default()
            .push(Refusal {
                text: format!("error[{code}]: {text}"),
                lines: spans
                    .iter()
                    .filter(|span| span["is_primary"] == true)
                    .map(|span| span["line_start"].as_u64().expect("a line"))
                    .collect(),
                rendered: message["rendered"].as_str().unwrap_or("").to_owned(),
            });
    }
    assert!(
        !refusals.is_empty(),
        "cargo refused nothing:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    refusals
}

#[test]
fn no_code_makes_or_mistakes_an_id() {
    let mut refusals = refusals();
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("refused/src/bin");
    for case in std::fs::read_dir(cases).expect("the cases") {
        let path = case.expect("a case").path();
        let name = path.file_stem().expect("a name").to_str().expect("UTF-8");
        let source = std::fs::read_to_string(&path).expect("the source");
        let found = refusals.remove(name).unwrap_or_default();
        let texts: Vec<_> = found.iter().map(|refusal| &refusal.text).collect();
        if name == "control" {
            assert!(texts.is_empty(), "the control compiles: {texts:#?}");
            continue;
        }
        let first = source.lines().next().expect("a first line");
        let expected = first.strip_prefix("//! ").expect("its error");
        assert!(
            texts.iter().any(|text| *text == expected),
            "{name}: expected {expected}\nfound {texts:#?}"
        );
        let marked: Vec<_> = (1..)
            .zip(source.lines())
            .filter(|(_, line)| line.ends_with("// refused"))
            .map(|(number, line)| number - u64::from(line.trim() == "// refused"))
            .collect();
        for refusal in &found {
            assert!(
                !refusal.lines.is_empty() && refusal.lines.iter().all(|line| marked.contains(line)),
                "{name}: {} is on {:?}, and {marked:?} are marked",
                refusal.text,
                refusal.lines
            );
            assert!(
                !refusal.rendered.contains("dereferenc"),
                "{name}: rustc suggests the id's number:\n{}",
                refusal.rendered
            );
        }
    }
    assert!(
        refusals.is_empty(),
        "refused beside the cases: {:?}",
        refusals.keys()
    );
}
