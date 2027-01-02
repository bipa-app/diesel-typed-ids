//! error[E0277]: `Cast<Bound<Text, &str>, BigInt>` is neither an id nor a key of the column `refused::books::id`

use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use refused::books;

fn main() {
    let text = "7".into_sql::<Text>();
    let _ = books::id.eq(text.fallible_cast::<BigInt>()); // refused
}
