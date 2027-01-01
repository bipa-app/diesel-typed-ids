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
    total.expect("a summary").trim().parse().expect("a count")
}

#[test]
#[ignore = "needs valgrind, and takes a minute"]
fn a_typed_id_costs_the_compiler_little_more_than_a_number() {
    let counts = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cost");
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
    assert!(typed <= plain + plain / 50, "over 2% more than a number");
    assert!(typed <= newtype, "more than a newtype");
}
