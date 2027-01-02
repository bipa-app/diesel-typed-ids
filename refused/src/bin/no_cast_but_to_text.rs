//! error[E0277]: the trait bound `diesel::sql_types::Text: FallibleCastsTo<diesel_typed_ids::id::IdSql<BookId, Integer>>` is not satisfied

use diesel::{
    prelude::*,
    sql_types::{BigInt, Int4, Text},
};
use refused::{books, sql};

fn main() {
    let (text, number) = ("7".into_sql::<Text>(), 7.into_sql::<Int4>());
    let _ = text.fallible_cast::<sql::BookId<Int4>>(); // refused
    let _ = number.cast::<sql::BookId<Int4>>(); // refused
    let _ = books::id.cast::<BigInt>(); // refused
}
