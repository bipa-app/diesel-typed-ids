//! error[E0277]: the trait bound `Filter<Grouped<Eq<author_id, AsId<Cast<_, _>, _>>>>: Insertable<table>` is not satisfied

use diesel::{
    connection::LoadConnection,
    pg::Pg,
    prelude::*,
    sql_types::{Integer, Text},
};
use refused::books;

fn write(conn: &mut impl LoadConnection<Backend = Pg>) -> QueryResult<usize> {
    let author = "41".into_sql::<Text>().fallible_cast::<Integer>();
    diesel::insert_into(books::table)
        .values(books::author_id.eq(author)) // refused
        .execute(conn)
}

fn main() {}
