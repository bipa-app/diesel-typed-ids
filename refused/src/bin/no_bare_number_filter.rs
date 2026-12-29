//! error[E0277]: the trait bound `{integer}: AsExpression<

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(7))
        .select(books::id)
        .first(conn)
}

fn main() {}
