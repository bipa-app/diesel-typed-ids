//! error[E0277]: the trait bound `Raw<{integer}>: AsExpression<Integer>` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use diesel_typed_ids::raw;
use refused::{BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .filter(books::pages.eq(raw(7))) // refused
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
