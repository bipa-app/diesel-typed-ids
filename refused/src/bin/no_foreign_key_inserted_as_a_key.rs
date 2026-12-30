//! error[E0271]: type mismatch resolving `<table as Table>::PrimaryKey == parent`

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use diesel_typed_ids::UuidV7;
use refused::sessions;

fn write(conn: &mut impl LoadConnection<Backend = Pg>, parent: UuidV7) -> QueryResult<usize> {
    diesel::insert_into(sessions::table)
        .values(sessions::parent.eq(parent)) // refused
        .execute(conn)
}

fn main() {}
