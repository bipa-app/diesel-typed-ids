//! error[E0277]: the trait bound `refused::books::id: AsExpression<

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, authors, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .inner_join(authors::table.on(authors::id.eq(books::id)))
        .select(books::id)
        .first(conn)
}

fn main() {}
