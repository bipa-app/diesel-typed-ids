//! error[E0599]: the method `eq_any_raw` exists for struct `pages`, but its trait bounds were not satisfied

use diesel::{connection::LoadConnection, pg::Pg, prelude::*};
use diesel_typed_ids::EqAnyRaw as _;
use refused::{BookId, books};

fn read(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<BookId> {
    books::table
        .filter(books::pages.eq_any_raw(&[7])) // refused
        .select(books::id)
        .first(conn)
}

fn main() {}
