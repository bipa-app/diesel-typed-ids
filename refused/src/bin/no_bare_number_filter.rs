//! error[E0277]: the trait bound `{integer}: AsExpression<diesel_typed_ids::id::IdSql<BookId, Integer>>` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(7)) // refused
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
