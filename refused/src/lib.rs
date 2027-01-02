//! The tables the tests read, and in `src/bin` the code that must not compile.

use diesel::sql_types::SqlType;
use diesel_typed_ids::{ColumnType, UuidV7};

diesel_typed_ids::ids! { AuthorId, BookId, EventId: i64, SessionId: UuidV7, ShelfId }

/// A domain over `uuid`, as `diesel print-schema` declares it.
#[derive(SqlType)]
#[diesel(postgres_type(name = "uuidv7"))]
pub struct Uuidv7;

impl ColumnType for Uuidv7 {
    type Base = diesel::sql_types::Uuid;
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    authors (id) {
        id -> sql::AuthorId<Int4>,
        name -> Text,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    books (id) {
        id -> sql::BookId<Int4>,
        author_id -> sql::AuthorId<Int4>,
        sequel_of -> Nullable<sql::BookId<Int4>>,
        pages -> Integer,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    events (id) {
        id -> sql::EventId<Int8>,
        caused_by -> Nullable<sql::EventId<Int8>>,
        book_id -> sql::BookId<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::{Uuidv7, sql};

    sessions (id) {
        id -> sql::SessionId<Uuidv7>,
        parent -> Nullable<sql::SessionId<Uuidv7>>,
    }
}

// Its rows are books, and have their ids.
diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    covers (id) {
        id -> sql::BookId<Int4>,
        color -> Text,
    }
}

// Nothing but foreign keys.
diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    pins (book_id, author_id) {
        book_id -> sql::BookId<Int4>,
        author_id -> sql::AuthorId<Int4>,
    }
}

// A list of ids, as Diesel writes an array.
diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    shelves (id) {
        id -> sql::ShelfId<Int4>,
        book_ids -> Array<Nullable<sql::BookId<Int4>>>,
    }
}

sql::columns! { authors { id } }
sql::columns! { books { id, author_id, sequel_of } }
sql::columns! { events { caused_by, id, book_id } }
sql::columns! { sessions { id, parent } }
sql::columns! { covers { id } }
sql::columns! { pins { book_id, author_id } }
sql::columns! { shelves { id } }

diesel::joinable!(books -> authors (author_id));
diesel::joinable!(covers -> books (id));
diesel::joinable!(events -> books (book_id));
diesel::allow_tables_to_appear_in_same_query!(
    authors, books, covers, events, pins, sessions, shelves
);
