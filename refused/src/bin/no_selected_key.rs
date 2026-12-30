//! error[E0277]: cannot select `{integer}` from `diesel::internal::table_macro::NoFromClause`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*, sql_types::Integer};
use refused::{BookId, sql};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    diesel::select(7.into_sql::<sql::BookId<Integer>>()).first(conn) // refused
}

fn main() {}
