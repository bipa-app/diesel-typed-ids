//! The whole way: a config, a schema like the ones `diesel print-schema` writes, and keys. The last
//! two tests need `TEST_DATABASE_URL`. One rolls back what it creates, the other only reads.

use std::{
    io::Write as _,
    process::{Command, Stdio},
};
use typed_schema::{Column, Config, Namespace, Refusal, Refusals, foreign_keys, typed_schema};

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

fn config(tables: &str) -> Config {
    format!("types = \"crate::ids::sql\"\n[tables]\n{tables}")
        .parse()
        .expect("a config")
}

fn typed(tables: &str, more_keys: &[(&str, &str)]) -> anyhow::Result<String> {
    let keys = KEYS.iter().chain(more_keys);
    let keys = keys.map(|(from, to)| (column(from), column(to)));
    typed_schema(&config(tables), keys, SCHEMA)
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

fn refusals(result: anyhow::Result<String>) -> Vec<Refusal> {
    let error = result.expect_err("refused");
    let refusals: &Refusals = error.downcast_ref().expect("refusals");
    refusals.all().to_vec()
}

#[test]
fn a_listed_table_moves_with_every_column_that_leads_to_it() {
    assert_eq!(
        changed(&typed("books = \"BookId\"", &[]).expect("typed")),
        [
            "id -> Int4, => id -> crate::ids::sql::BookId<Int4>,",
            "sequel_of -> Nullable<Int4>, => sequel_of -> Nullable<crate::ids::sql::BookId<Int4>>,",
            "book_id -> Int4, => book_id -> crate::ids::sql::BookId<Int4>,",
            "crate::ids::sql::columns! {\n    books { id, sequel_of }\n}",
            "crate::ids::sql::columns! {\n    book_loans { book_id }\n}",
        ]
    );
    assert_eq!(typed("", &[]).expect("typed"), SCHEMA);
}

#[test]
fn every_column_that_holds_an_owned_id_says_so() {
    let owners = |owners: &str| {
        let tables = format!("authors = \"AuthorId\"\nbooks = \"BookId\"\n[owners]\n{owners}");
        typed(&tables, &[])
    };
    let columns = |out: &str| -> Vec<_> {
        let changed = changed(out).into_iter();
        changed.filter(|line| line.contains("columns!")).collect()
    };
    assert_eq!(
        columns(&owners("books = \"author_id\"").expect("typed")),
        [
            "crate::ids::sql::columns! {\n    authors { id }\n}",
            "crate::ids::sql::columns! {\n    \
             books of author_id { id: owned, author_id, sequel_of: owned }\n}",
            "crate::ids::sql::columns! {\n    book_loans { book_id: owned }\n}",
        ]
    );
    let of_two = owners("books = \"author_id\"\nloans = \"lent_at\"").expect("typed");
    assert!(of_two.contains("book_loans of lent_at { book_id: owned }"));
    assert_eq!(
        refusals(owners("books = \"publisher_id\"\nshelves = \"room_id\"")),
        [Refusal::NothingOwned("shelves".to_owned().into())]
    );
    assert_eq!(
        refusals(owners("books = \"publisher_id\"")),
        [Refusal::Missing(column("books.publisher_id"))]
    );
    assert_eq!(
        refusals(owners("loans = \"lent_at\"")),
        [Refusal::NothingOwned("loans".to_owned().into())],
        "nobody owns a book, so no key of one asks for an owner"
    );
}

#[test]
fn a_key_to_another_column_is_no_link_to_the_id() {
    let books = "books = \"BookId\"";
    assert_eq!(
        typed(books, &[("authors.name", "books.pages")]).expect("typed"),
        typed(books, &[]).expect("typed")
    );
}

#[test]
fn a_column_keeps_its_own_type_for_the_compiler_to_judge() {
    let out = typed("books = \"BookId\"", &[("loans.lent_at", "books.id")]).expect("typed");
    assert!(out.contains("lent_at -> crate::ids::sql::BookId<Timestamptz>,"));
}

#[test]
fn a_schema_that_lacks_a_column_is_refused() {
    assert_eq!(
        refusals(typed("shelves = \"ShelfId\"", &[])),
        [Refusal::Missing(column("shelves.id"))],
        "a table the config lists"
    );
    assert_eq!(
        refusals(typed(
            "books = \"BookId\"",
            &[("books.copy_of", "books.id")]
        )),
        [Refusal::Missing(column("books.copy_of"))],
        "a column of a table that the schema has"
    );
    assert!(
        typed("books = \"BookId\"", &[("shelves.book_id", "books.id")]).is_ok(),
        "print-schema may leave out a table"
    );
}

#[test]
fn an_id_with_two_names_is_refused() {
    assert_eq!(
        refusals(typed("books = \"BookId\"", &[("authors.id", "books.id")])),
        [Refusal::SharedId {
            id: column("authors.id"),
            of: "books".to_owned().into(),
        }]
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
fn the_command_reads_a_schema_and_writes_it_typed() {
    let run = |config: &str| {
        let path = std::env::temp_dir().join(format!("typed-ids-{}.toml", std::process::id()));
        std::fs::write(&path, config).expect("the config");
        let mut command = Command::new(env!("CARGO_BIN_EXE_typed-schema"))
            .arg(&path)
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
        std::fs::remove_file(&path).expect("remove the config");
        let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
        (
            output.status.success(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let head = "types = \"crate::ids::sql\"\nnamespace = \"typed_schema_none\"\n[tables]\n";
    assert_eq!(run(head), (true, SCHEMA.to_owned(), String::new()));
    let (success, out, error) = run(&format!("{head}books = \"BookId\"\nshelves = \"ShelfId\""));
    assert!(!success);
    assert_eq!(out, "", "a refused schema is not written");
    assert_eq!(
        error,
        "Error: the schema has no column books.id\nthe schema has no column shelves.id\n"
    );
}
