//! error[E0277]: the trait bound `OfOwner<Filter<Grouped<Eq<reply_to, _>>>, _>: AsChangeset` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{AuthorId, NoteId, notes};

fn write(
    conn: &mut impl LoadConnection<Backend = Pg>,
    id: NoteId,
    of: AuthorId,
) -> QueryResult<usize> {
    diesel::update(notes::table.find(id))
        .set(notes::reply_to.eq(90).of(of)) // refused
        .execute(conn)
}

fn main() {}
