//! error[E0277]: `i32` is neither an id nor a key of `diesel_typed_ids::id::IdSql<EventId, BigInt>`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{EventId, events};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<EventId> {
    events::table
        .filter(events::id.eq(7_i32)) // refused
        .select(events::id)
        .first(conn)
}

fn main() {}
