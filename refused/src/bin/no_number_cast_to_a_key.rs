//! error[E0277]: `Cast<Bound<BigInt, i64>, Integer>` is neither an id nor a key of the column `refused::books::id`

use diesel::{
    prelude::*,
    sql_types::{BigInt, Integer},
};
use refused::books;

fn main() {
    let number = 7_i64.into_sql::<BigInt>().fallible_cast::<Integer>();
    let _ = books::id.eq(number); // refused
}
