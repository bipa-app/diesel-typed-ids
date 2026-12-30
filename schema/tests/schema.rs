//! The whole way: a config, a schema like the ones `diesel print-schema` writes, and keys. The last
//! two tests need `TEST_DATABASE_URL`. One rolls back what it creates, the other only reads.

use std::{
    io::Write as _,
    process::{Command, Stdio},
};
use typed_schema::{
    Column, Config, Namespace, Refusal, Refusals, Typed, foreign_keys, typed_schema,
};

const SCHEMA: &str = r#"// @generated automatically by Diesel CLI.

diesel::table! {
    authors (id) {
        id -> Int4,
        name -> Text,
    }
}

diesel::table! {
    books (id) {
        id -> Int4,
        author_id -> Int4,
        sequel_of -> Nullable<Int4>,
        pages -> Int4,
    }
}

diesel::table! {
    #[sql_name = "loans"]
    book_loans (book_id, lent_at) {
        book_id -> Int4,
        lent_at -> Timestamptz,
    }
}

diesel::joinable!(books -> authors (author_id));
"#;

const KEYS: [(&str, &str); 3] = [
    ("books.author_id", "authors.id"),
    ("books.sequel_of", "books.id"),
    ("loans.book_id", "books.id"),
];

fn column(text: &str) -> Column {
    text.parse().expect("a column")
}

fn typed(config: &str, more_keys: &[(&str, &str)]) -> anyhow::Result<Typed> {
    let config: Config = format!("types = \"crate::ids::sql\"\n{config}")
        .parse()
        .expect("a config");
    let keys = KEYS.iter().chain(more_keys);
    let keys = keys.map(|(from, to)| (column(from), column(to)));
    typed_schema(&config, keys, SCHEMA)
}

/// The lines that changed, as `old => new`, and then the ones that are new.
fn changed(out: &str) -> Vec<String> {
    let (columns, rest): (Vec<_>, Vec<_>) = out
        .split("\n\n")
        .partition(|item| item.starts_with("crate::ids::sql::columns! {"));
    let rest = rest.join("\n\n");
    assert_eq!(SCHEMA.lines().count(), rest.lines().count());
    SCHEMA
        .lines()
        .zip(rest.lines())
        .filter(|(old, new)| old != new)
        .map(|(old, new)| format!("{} => {}", old.trim(), new.trim()))
        .chain(columns.into_iter().map(str::to_owned))
        .collect()
}

fn refusals(result: anyhow::Result<Typed>) -> Vec<Refusal> {
    let error = result.expect_err("refused");
    let refusals: &Refusals = error.downcast_ref().expect("refusals");
    refusals.all().to_vec()
}

#[test]
fn a_table_is_typed_with_every_column_that_leads_to_it_and_nothing_to_write() {
    let all = typed("", &[]).expect("typed");
    assert_eq!(
        changed(&all.schema),
        [
            "id -> Int4, => id -> crate::ids::sql::AuthorId<Int4>,",
            "id -> Int4, => id -> crate::ids::sql::BookId<Int4>,",
            "author_id -> Int4, => author_id -> crate::ids::sql::AuthorId<Int4>,",
            "sequel_of -> Nullable<Int4>, => sequel_of -> Nullable<crate::ids::sql::BookId<Int4>>,",
            "book_id -> Int4, => book_id -> crate::ids::sql::BookId<Int4>,",
            "crate::ids::sql::columns! {\n    authors { id }\n}",
            "crate::ids::sql::columns! {\n    books { id, author_id, sequel_of }\n}",
            "crate::ids::sql::columns! {\n    book_loans { book_id }\n}",
        ]
    );
    assert_eq!(
        all.ids,
        "// @generated automatically by typed-schema.\n\n\
         diesel_typed_ids::ids! {\n    AuthorId,\n    BookId,\n}\n"
    );
}

#[test]
fn a_table_whose_id_is_another_tables_id_has_that_type() {
    let out = typed("", &[("authors.id", "books.id")]).expect("typed");
    assert_eq!(
        changed(&out.schema)[..3],
        [
            "id -> Int4, => id -> crate::ids::sql::BookId<Int4>,",
            "id -> Int4, => id -> crate::ids::sql::BookId<Int4>,",
            "author_id -> Int4, => author_id -> crate::ids::sql::BookId<Int4>,",
        ]
    );
    assert!(out.ids.contains("BookId") && !out.ids.contains("AuthorId"));
}

#[test]
fn a_table_that_has_not_moved_stays_as_it_was() {
    let books = typed("untyped = [\"authors\"]", &[]).expect("typed");
    assert_eq!(
        changed(&books.schema),
        [
            "id -> Int4, => id -> crate::ids::sql::BookId<Int4>,",
            "sequel_of -> Nullable<Int4>, => sequel_of -> Nullable<crate::ids::sql::BookId<Int4>>,",
            "book_id -> Int4, => book_id -> crate::ids::sql::BookId<Int4>,",
            "crate::ids::sql::columns! {\n    books { id, sequel_of }\n}",
            "crate::ids::sql::columns! {\n    book_loans { book_id }\n}",
        ]
    );
    let none = typed("untyped = [\"authors\", \"books\"]", &[]).expect("typed");
    assert_eq!(none.schema, SCHEMA);
    assert!(!none.ids.contains("ids!"));
}

#[test]
fn a_key_to_another_column_is_no_link_to_the_id() {
    assert_eq!(
        typed("", &[("authors.name", "books.pages")]).expect("typed"),
        typed("", &[]).expect("typed")
    );
}

#[test]
fn a_column_keeps_its_own_type_for_the_compiler_to_judge() {
    let out = typed("", &[("loans.lent_at", "books.id")]).expect("typed");
    let lent_at = "lent_at -> crate::ids::sql::BookId<Timestamptz>,";
    assert!(out.schema.contains(lent_at));
}

#[test]
fn a_schema_that_lacks_a_column_is_refused() {
    assert_eq!(
        refusals(typed("[columns]\n\"loans.copy_id\" = \"books\"", &[])),
        [Refusal::Missing(column("loans.copy_id"))],
        "a column that the config names"
    );
    assert_eq!(
        refusals(typed("", &[("books.copy_of", "books.id")])),
        [Refusal::Missing(column("books.copy_of"))],
        "a column of a table that the schema has"
    );
    assert!(
        typed("", &[("shelves.book_id", "books.id")]).is_ok(),
        "print-schema may leave out a table"
    );
}

#[test]
fn an_id_with_two_names_is_refused() {
    assert_eq!(
        refusals(typed("", &[("books.sequel_of", "authors.id")])),
        [Refusal::SharedId(
            ["authors.id", "books.id"].map(column).into()
        )]
    );
}

fn test_database() -> String {
    std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL names a Postgres")
}

#[test]
fn keys_come_from_the_database_column_by_column() {
    let mut client = postgres::Client::connect(&test_database(), postgres::NoTls).expect("connect");
    let mut tx = client.transaction().expect("transaction");
    tx.batch_execute(
        "CREATE SCHEMA typed_schema_test; CREATE SCHEMA typed_schema_audit; \
         CREATE TABLE typed_schema_audit.accounts (id int PRIMARY KEY); \
         SET LOCAL search_path TO typed_schema_test; \
         CREATE TABLE accounts (id int PRIMARY KEY, code text UNIQUE); \
         CREATE TABLE trails (audit_id int REFERENCES typed_schema_audit.accounts); \
         CREATE TABLE members (id int PRIMARY KEY, account_id int NOT NULL REFERENCES accounts, \
                               UNIQUE (id, account_id)); \
         CREATE TABLE \"odd.name\" (member_id int, account_id int, code text REFERENCES accounts (code), \
                                  wide bigint REFERENCES accounts, \
                                  FOREIGN KEY (member_id, account_id) REFERENCES members (id, account_id));",
    )
    .expect("tables");
    let namespace = Namespace::from("typed_schema_test".to_owned());
    let keys = foreign_keys(&mut tx, &namespace).expect("keys");
    tx.rollback().expect("rollback");

    let shown: Vec<_> = keys.iter().map(|(a, b)| format!("{a} -> {b}")).collect();
    assert_eq!(
        shown,
        [
            "members.account_id -> accounts.id",
            "odd.name.account_id -> members.account_id",
            "odd.name.code -> accounts.code",
            "odd.name.member_id -> members.id",
            "odd.name.wide -> accounts.id",
        ],
        "a composite key pairs its columns, any type counts, and a key to another schema does not"
    );
}

#[test]
fn the_command_reads_a_schema_and_writes_two_files() {
    let folder = std::env::temp_dir().join(format!("typed-schema-{}", std::process::id()));
    std::fs::create_dir(&folder).expect("a folder of its own");
    let ids = folder.join("ids.rs");
    let run = |config: &str| {
        let path = folder.join("typed-ids.toml");
        std::fs::write(&path, config).expect("the config");
        let mut command = Command::new(env!("CARGO_BIN_EXE_typed-schema"))
            .args([&path, &ids])
            .env("DATABASE_URL", test_database())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("it starts");
        let mut stdin = command.stdin.take().expect("stdin");
        stdin.write_all(SCHEMA.as_bytes()).expect("the schema");
        drop(stdin);
        let output = command.wait_with_output().expect("it ends");
        let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
        (
            output.status.success(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let head = "types = \"crate::ids::sql\"\n";
    let refused = run(&format!("{head}untyped = [\"shelves\"]"));
    let written = ids.exists();
    let typed = run(&format!("{head}untyped = [\"authors\"]"));
    let declared = std::fs::read_to_string(&ids);
    std::fs::remove_dir_all(&folder).expect("remove the folder");

    let error = "Error: `untyped` lists shelves, a table that the schema lacks\n";
    assert_eq!(refused, (false, String::new(), error.to_owned()));
    assert!(!written, "nothing is written of a refused schema");
    let (success, schema, error) = typed;
    assert_eq!((success, error.as_str()), (true, ""));
    assert!(schema.contains("id -> crate::ids::sql::BookId<Int4>,"));
    assert_eq!(
        declared.expect("the ids"),
        "// @generated automatically by typed-schema.\n\ndiesel_typed_ids::ids! {\n    BookId,\n}\n"
    );
}
