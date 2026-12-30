//! error[E0277]: `refused::books::id` is neither an id nor a key of `diesel_typed_ids::id::IdSql<AuthorId, Integer>`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, authors, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .inner_join(authors::table.on(authors::id.eq(books::id))) // refused
        .select(books::id)
        .first(conn)
}

fn main() {}
