//! error[E0277]: cannot select `RawBind<BookId, IdSql<BookId, Integer>>` from `diesel::internal::table_macro::NoFromClause`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*, sql_types::Integer};
use refused::BookId;

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    diesel::select(diesel_typed_ids::raw(7).into_sql::<refused::sql::BookId<Integer>>()).first(conn) // refused
}

fn main() {}
