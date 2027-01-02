//! error[E0277]: the trait bound `Integer: CastsTo<diesel_typed_ids::id::IdSql<BookId, Integer>>` is not satisfied

use diesel::{prelude::*, sql_types::Int4};
use refused::sql;

fn main() {
    let number = 7.into_sql::<Int4>();
    let _ = number.cast::<sql::BookId<Int4>>(); // refused
}
