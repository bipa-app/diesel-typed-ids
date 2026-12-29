//! The tool on a schema like the ones `diesel print-schema` writes, and on real keys: the last test
//! reads `TEST_DATABASE_URL`, in a transaction it rolls back.

use std::collections::BTreeMap;
use typed_schema::{Column, Config, foreign_keys, retype, typed_columns};

const GENERATED: &str = r#"// @generated automatically by Diesel CLI.

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::Colour;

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
        #[sql_name = "type"]
        type_ -> Nullable<Int4>,
    }
}

diesel::table! {
    #[sql_name = "loans"]
    book_loans (book_id, lent_at) {
        book_id -> Int4,
        lent_at -> Timestamptz,
        #[max_length = 20]
        note -> Nullable<Varchar>,
    }
}

diesel::joinable!(books -> authors (author_id));
"#;

fn config(text: &str) -> Config {
    toml::from_str(&format!("types = \"crate::ids::sql\"\n{text}")).expect("a config")
}

fn keys() -> Vec<(Column, Column)> {
    [
        ("books", "author_id", "authors", "id"),
        ("books", "sequel_of", "books", "id"),
        ("loans", "book_id", "books", "id"),
    ]
    .map(|(a, b, c, d)| (Column::new(a, b), Column::new(c, d)))
    .to_vec()
}

fn run(text: &str, keys: &[(Column, Column)]) -> anyhow::Result<String> {
    let config = config(text);
    retype(&config, GENERATED, &typed_columns(&config, keys)?)
}

/// The lines the tool changed, as `old => new`.
fn changed(out: &str) -> Vec<String> {
    assert_eq!(GENERATED.lines().count(), out.lines().count());
    GENERATED
        .lines()
        .zip(out.lines())
        .filter(|(old, new)| old != new)
        .map(|(old, new)| format!("{} => {}", old.trim(), new.trim()))
        .collect()
}

fn error(text: &str, keys: &[(Column, Column)]) -> String {
    run(text, keys).expect_err("refused").to_string()
}

#[test]
fn a_listed_table_moves_with_every_column_that_leads_to_it() {
    let out = run("[tables]\nbooks = \"BookId\"", &keys()).expect("typed");
    assert_eq!(
        changed(&out),
        [
            "id -> Int4, => id -> crate::ids::sql::BookId,",
            "sequel_of -> Nullable<Int4>, => sequel_of -> Nullable<crate::ids::sql::BookId>,",
            "book_id -> Int4, => book_id -> crate::ids::sql::BookId,",
        ]
    );
}

#[test]
fn an_empty_list_changes_nothing() {
    assert_eq!(run("[tables]", &keys()).expect("typed"), GENERATED);
}

#[test]
fn a_column_without_a_key_moves_when_the_config_names_it() {
    let out = run(
        "[tables]\nauthors = \"AuthorId\"\n[columns]\n\"books.type\" = \"authors\"",
        &keys(),
    )
    .expect("typed");
    assert_eq!(
        changed(&out),
        [
            "id -> Int4, => id -> crate::ids::sql::AuthorId,",
            "author_id -> Int4, => author_id -> crate::ids::sql::AuthorId,",
            "type_ -> Nullable<Int4>, => type_ -> Nullable<crate::ids::sql::AuthorId>,",
        ]
    );
}

#[test]
fn what_is_unclear_is_refused() {
    let books = "[tables]\nbooks = \"BookId\"";
    assert_eq!(
        error("[tables]\nshelves = \"ShelfId\"", &keys()),
        "the schema has no column shelves.id"
    );
    assert_eq!(
        error(
            &format!("{books}\n[columns]\n\"books.shelf\" = \"books\""),
            &keys()
        ),
        "the schema has no column books.shelf"
    );
    assert_eq!(
        error(
            &format!("{books}\n[columns]\n\"books.pages\" = \"authors\""),
            &keys()
        ),
        "[columns] books.pages names authors, which [tables] does not list"
    );
    assert_eq!(
        error(
            &format!("{books}\n[columns]\n\"authors.name\" = \"books\""),
            &keys()
        ),
        "authors.name is Text, and not an Int4"
    );
    let mut shared = keys();
    shared.push((Column::new("authors", "id"), Column::new("books", "id")));
    assert_eq!(
        error(books, &shared),
        "authors.id holds an id of books and is an id itself: one row, two names"
    );
    assert!(toml::from_str::<Config>("types = \"x\"\ntable = {}").is_err());
}

#[test]
fn keys_come_from_the_database_column_by_column() {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL names a Postgres");
    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("connect");
    let mut tx = client.transaction().expect("transaction");
    let namespace = "typed_schema_test";
    tx.batch_execute(&format!(
        "CREATE SCHEMA {namespace}; SET LOCAL search_path TO {namespace}; \
         CREATE TABLE accounts (id int PRIMARY KEY, code text UNIQUE); \
         CREATE TABLE members (id int PRIMARY KEY, account_id int NOT NULL REFERENCES accounts, \
                               UNIQUE (id, account_id)); \
         CREATE TABLE votes (member_id int NOT NULL, account_id int NOT NULL, \
                             code text REFERENCES accounts (code), \
                             FOREIGN KEY (member_id, account_id) REFERENCES members (id, account_id));"
    ))
    .expect("tables");
    let keys = foreign_keys(&mut tx, namespace).expect("keys");
    tx.rollback().expect("rollback");

    let shown: Vec<String> = keys.iter().map(|(a, b)| format!("{a} -> {b}")).collect();
    assert_eq!(
        shown,
        [
            "members.account_id -> accounts.id",
            "votes.account_id -> members.account_id",
            "votes.member_id -> members.id",
        ],
        "a composite key pairs its columns, and a text key is no id"
    );
    let config = config("[tables]\naccounts = \"AccountId\"\nmembers = \"MemberId\"");
    let typed: BTreeMap<String, String> = typed_columns(&config, &keys)
        .expect("typed")
        .into_iter()
        .map(|(column, id)| (column.to_string(), id))
        .collect();
    let expected = [
        ("accounts.id", "AccountId"),
        ("members.account_id", "AccountId"),
        ("members.id", "MemberId"),
        ("votes.account_id", "AccountId"),
        ("votes.member_id", "MemberId"),
    ];
    assert_eq!(
        typed,
        expected.map(|(a, b)| (a.to_owned(), b.to_owned())).into()
    );
}
