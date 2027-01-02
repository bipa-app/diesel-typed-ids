//! What an id costs the compiler: the tables and queries of `cost`, compiled with plain numbers, with
//! newtypes written by hand and with this library. It counts rustc's instructions, because its seconds
//! change with what else the machine does.

use std::{fs, path::Path, process::Command};

/// The instructions that rustc took for an example of `cost`.
fn instructions(counts: &Path, example: &str) -> u64 {
    let counted = fs::read_to_string(counts.join(example)).expect("cachegrind counted");
    let total = counted
        .lines()
        .last()
        .and_then(|it| it.strip_prefix("summary: "));
    let total = total.expect("a summary").trim().parse().expect("a count");
    assert!(
        total > 1_000_000_000,
        "{example}: {total} is no compile of six tables"
    );
    total
}

#[test]
#[ignore = "needs valgrind, and takes a minute"]
fn a_typed_id_costs_the_compiler_what_a_number_does() {
    let counts = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cost");
    if counts.exists() {
        fs::remove_dir_all(&counts).expect("the last run's counts go");
    }
    fs::create_dir_all(&counts).expect("a folder");
    let cargo = |arguments: &[&str]| {
        let status = Command::new(env!("CARGO"))
            .args(arguments)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env("CARGO_INCREMENTAL", "0")
            .env("RUSTC_WORKSPACE_WRAPPER", "cost/count.sh")
            .env("COST_OUT", &counts)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "cargo {arguments:?}");
    };
    cargo(&["clean", "--package", "cost"]);
    cargo(&["check", "--package", "cost", "--examples", "--locked"]);

    let [plain, newtype, typed] =
        ["plain", "newtype", "typed"].map(|example| instructions(&counts, example));
    println!("plain {plain}, newtype {newtype}, typed {typed}");
    // It was 0.1% less when this was written.
    assert!(typed <= plain + plain / 100, "over 1% more than a number");
    assert!(typed <= newtype, "more than a newtype");
}
