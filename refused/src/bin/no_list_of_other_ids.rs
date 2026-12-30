//! error[E0277]: `&[diesel_typed_ids::id::Id<AuthorId>]` is neither a list of ids nor of keys of `diesel_typed_ids::id::IdSql<BookId, Integer>`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>, authors: &[AuthorId]) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq_any(authors)) // refused
        .select(books::id)
        .first(conn)
}

fn main() {}
