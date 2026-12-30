//! error[E0277]: `diesel_typed_ids::id::Id<AuthorId>` is neither an id nor a key of the column `refused::books::id`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>, author: AuthorId) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(author)) // refused
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
