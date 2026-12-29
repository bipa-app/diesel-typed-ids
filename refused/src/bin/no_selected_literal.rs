//! error[E0277]: cannot deserialize a value of the database type `Integer` as `diesel_typed_ids::id::Id<BookId>`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::BookId;

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    diesel::select(7.into_sql::<diesel::sql_types::Integer>()).first(conn) // refused
}

fn main() {}
