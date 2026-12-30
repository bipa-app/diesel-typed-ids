//! error[E0277]: the trait bound `Filter<Grouped<Eq<author_id, Unread<One<AuthorId>, _>>>>: AsChangeset` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{BookId, books};

fn write(conn: &mut impl LoadConnection<Backend = Pg>, id: BookId) -> QueryResult<usize> {
    diesel::update(books::table.find(id))
        .set(books::author_id.eq(41)) // refused
        .execute(conn)
}

fn main() {}
