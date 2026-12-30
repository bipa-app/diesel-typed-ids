//! Compiles, so the other cases stop on their own error and not on what they share. The keys from
//! outside only filter, and those of a view do too.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

diesel::view! {
    use diesel::sql_types::*;
    use refused::sql;

    latest_books {
        id -> sql::BookId<Int4>,
    }
}
refused::sql::columns! { latest_books { id } }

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

fn main() {}
