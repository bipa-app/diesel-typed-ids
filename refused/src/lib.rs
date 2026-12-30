//! The tables the tests read, and in `src/bin` the code that must not compile.

use diesel::sql_types::SqlType;
use diesel_typed_ids::{ColumnType, UuidV7};

diesel_typed_ids::ids! {
    AuthorId, BookId, DraftId: UuidV7, EventId: i64, NoteId, SessionId: UuidV7
}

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

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    notes (id) {
        id -> sql::NoteId<Int4>,
        author_id -> sql::AuthorId<Int4>,
        reply_to -> Nullable<sql::NoteId<Int4>>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    drafts (id) {
        id -> sql::DraftId<Uuid>,
        note_id -> sql::NoteId<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    stars (note_id) {
        note_id -> sql::NoteId<Int4>,
        count -> Integer,
    }
}

sql::columns! { authors { id } }
sql::columns! { books { id, author_id, sequel_of } }
sql::columns! { events { id, caused_by, book_id } }
sql::columns! { sessions { id, parent } }
sql::columns! { notes of author_id { id: owned, author_id, reply_to: owned } }
sql::columns! { drafts of note_id { id: owned, note_id: owned } }
sql::columns! { stars { note_id: owned } }

diesel::joinable!(books -> authors (author_id));
diesel::joinable!(events -> books (book_id));
diesel::allow_tables_to_appear_in_same_query!(
    authors, books, drafts, events, notes, sessions, stars
);
