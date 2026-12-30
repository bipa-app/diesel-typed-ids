//! Compiles, so the other cases stop on their own error and not on what they share. The keys from
//! outside only filter, and those of a view do too.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, NoteId, books, notes};

diesel::view! {
    use diesel::sql_types::*;
    use refused::sql;

    latest_books {
        id -> sql::BookId<Int4>,
    }
}
refused::sql::columns! { latest_books { id } }

diesel::view! {
    use diesel::sql_types::*;
    use refused::sql;

    latest_notes {
        id -> sql::NoteId<Int4>,
        author_id -> sql::AuthorId<Int4>,
    }
}
refused::sql::columns! { latest_notes of author_id { id: owned, author_id } }

fn by_id(
    conn: &mut impl LoadConnection<Backend = Pg>,
    id: BookId,
) -> QueryResult<(BookId, AuthorId)> {
    books::table
        .find(id)
        .select((books::id, books::author_id))
        .first(conn)
}

fn by_key(conn: &mut impl LoadConnection<Backend = Pg>, key: i32) -> QueryResult<BookId> {
    books::table
        .find(key)
        .filter(books::sequel_of.eq(key))
        .filter(books::author_id.eq_any(&[key]))
        .select(books::id)
        .first(conn)
}

fn in_a_view(conn: &mut impl LoadConnection<Backend = Pg>, key: i32) -> QueryResult<BookId> {
    latest_books::table
        .filter(latest_books::id.eq(key))
        .select(latest_books::id)
        .first(conn)
}

fn of_its_owner(
    conn: &mut impl LoadConnection<Backend = Pg>,
    (note, author): (i32, AuthorId),
) -> QueryResult<(NoteId, NoteId)> {
    let id: NoteId = latest_notes::table
        .filter(latest_notes::id.eq(note).of(author))
        .select(latest_notes::id)
        .first(conn)?;
    let reply = notes::table
        .filter(notes::reply_to.eq(id))
        .select(notes::id)
        .first(conn)?;
    Ok((id, reply))
}

fn main() {}
