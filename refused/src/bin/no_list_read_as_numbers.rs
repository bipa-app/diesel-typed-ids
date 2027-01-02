//! error[E0277]: cannot deserialize a value of the database type `diesel_typed_ids::id::IdSql<BookId, Integer>` as `i32`
//! A list of ids reads into ids, and not into their numbers.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::shelves;

fn held(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<Vec<Option<i32>>> {
    shelves::table.select(shelves::book_ids).first(conn) // refused
}

fn main() {}
