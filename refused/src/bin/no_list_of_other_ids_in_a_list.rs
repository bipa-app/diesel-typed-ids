//! error[E0277]: the trait bound `Id<AuthorId>: ToSql<Nullable<IdSql<BookId, Integer>>, Pg>` is not satisfied
//! A list of one table's ids holds none of another's.

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, shelves};

fn shelve(conn: &mut impl LoadConnection<Backend = Pg>, author: AuthorId) -> QueryResult<usize> {
    diesel::insert_into(shelves::table)
        .values(shelves::book_ids.eq(vec![author]))
        .execute(conn) // refused
}

fn main() {}
