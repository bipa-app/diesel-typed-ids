//! error[E0277]: `i32` is no key to insert: the database gives it, or another row's id has it

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::authors;

fn write(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<usize> {
    diesel::insert_into(authors::table)
        .values(authors::id.eq(41)) // refused
        .execute(conn)
}

fn main() {}
