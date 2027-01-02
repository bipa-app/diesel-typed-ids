//! error[E0277]: the trait bound `diesel::sql_types::Text: FallibleCastsTo<diesel_typed_ids::id::IdSql<BookId, Integer>>` is not satisfied

use diesel::{
    prelude::*,
    sql_types::{Int4, Text},
};
use refused::sql;

fn main() {
    let text = "7".into_sql::<Text>();
    let _ = text.fallible_cast::<sql::BookId<Int4>>(); // refused
}
