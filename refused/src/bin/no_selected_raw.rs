//! error[E0277]: cannot select `RawBind<

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::BookId;

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    diesel::select(diesel_typed_ids::raw(7).into_sql::<refused::sql::BookId>()).first(conn)
}

fn main() {}
