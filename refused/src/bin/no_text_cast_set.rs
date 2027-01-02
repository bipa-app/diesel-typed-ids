//! error[E0277]: the trait bound `Filter<Grouped<Eq<author_id, AsId<Cast<_, _>, _>>>>: AsChangeset` is not satisfied

use diesel::{
    connection::LoadConnection,
    pg::Pg,
    prelude::*,
    sql_types::{Integer, Text},
};
use refused::{BookId, books};

fn write(conn: &mut impl LoadConnection<Backend = Pg>, id: BookId) -> QueryResult<usize> {
    let author = "41".into_sql::<Text>().fallible_cast::<Integer>();
    diesel::update(books::table.find(id))
        .set(books::author_id.eq(author)) // refused
        .execute(conn)
}

fn main() {}
