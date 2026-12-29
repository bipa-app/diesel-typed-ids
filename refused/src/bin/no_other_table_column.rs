//! error[E0277]: cannot deserialize a value of the database type `diesel_typed_ids::id::IdSql<AuthorId, Integer>` as `diesel_typed_ids::id::Id<BookId>`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table.select(books::author_id).first(conn) // refused
}

fn main() {}
