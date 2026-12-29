//! error[E0277]: the trait bound `Id<AuthorId>: AsExpression<IdSql<BookId, Integer>>` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>, author: AuthorId) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(author)) // refused
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
