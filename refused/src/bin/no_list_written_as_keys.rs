//! error[E0277]: the trait bound `i32: ToSql<Nullable<diesel_typed_ids::id::IdSql<BookId, Integer>>, Pg>` is not satisfied
//! A list of ids holds what a query read, each of them.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::shelves;

fn shelve(conn: &mut impl LoadConnection<Backend = Pg>, book: i32) -> QueryResult<usize> {
    diesel::insert_into(shelves::table)
        .values(shelves::book_ids.eq(vec![book]))
        .execute(conn) // refused
}

fn main() {}
