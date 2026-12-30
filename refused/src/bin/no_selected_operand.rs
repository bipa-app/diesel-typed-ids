//! error[E0277]: cannot select `Unread<One<BookId>, IdSql<BookId, Integer>>` from `diesel::internal::table_macro::NoFromClause`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*, sql_types::Integer};
use diesel_typed_ids::{Operand, Outside};
use refused::{BookId, sql};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    let seven = Operand::<sql::BookId<Integer>, Outside>::bound(7);
    diesel::select(seven).first(conn) // refused
}

fn main() {}
