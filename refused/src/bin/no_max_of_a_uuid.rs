//! error[E0277]: expressions of the type `Uuid` cannot be ordered by the database

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use refused::{SessionId, sessions};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<Option<SessionId>> {
    sessions::table
        .select(diesel::dsl::max(sessions::id)) // refused
        .first(conn) // refused
}

fn main() {}
