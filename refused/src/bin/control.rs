//! Compiles, so the other cases stop on their own error and not on what they share.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

fn read(
    conn: &mut impl LoadConnection<Backend = Pg>,
    id: BookId,
) -> QueryResult<(BookId, AuthorId)> {
    books::table
        .find(id)
        .select((books::id, books::author_id))
        .first(conn)
}

fn main() {}
