//! error[E0277]: the trait bound `Raw<i32>: AsExpression<IdSql<EventId, BigInt>>` is not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use diesel_typed_ids::raw;
use refused::{EventId, events};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<EventId> {
    events::table
        .filter(events::id.eq(raw(7_i32))) // refused
        .select(events::id)
        .first(conn)
}

fn main() {}
