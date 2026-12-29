//! error[E0277]: the trait bound `diesel_typed_ids::id::Id<AuthorId>: AsExpression<diesel_typed_ids::id::IdSql<BookId>>` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>, author: AuthorId) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(author)) // refused
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
