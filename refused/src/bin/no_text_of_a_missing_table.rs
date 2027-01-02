//! error[E0271]: type mismatch resolving `<table as AppearsInFromClause<table>>::Count == Once`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*, sql_types::Integer};
use refused::{BookId, authors, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .filter(books::id.eq(authors::name.fallible_cast::<Integer>()))
        .select(books::id)
        .first(conn) // refused
}

fn main() {}
