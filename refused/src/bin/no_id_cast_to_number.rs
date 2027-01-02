//! error[E0277]: the trait bound `diesel_typed_ids::id::IdSql<BookId, Integer>: CastsTo<BigInt>` is not satisfied

use diesel::{prelude::*, sql_types::BigInt};
use refused::books;

fn main() {
    let _ = books::id.cast::<BigInt>(); // refused
}
