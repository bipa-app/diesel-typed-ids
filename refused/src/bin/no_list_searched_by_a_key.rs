//! error[E0277]: the trait bound `i32: ToSql<Nullable<diesel_typed_ids::id::IdSql<BookId, Integer>>, Pg>` is not satisfied
//! A list of ids is searched by ids, and not by their keys.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::shelves;

fn clear(conn: &mut impl LoadConnection<Backend = Pg>, book: i32) -> QueryResult<usize> {
    diesel::delete(shelves::table.filter(shelves::book_ids.contains(vec![book]))).execute(conn) // refused
}

fn main() {}
