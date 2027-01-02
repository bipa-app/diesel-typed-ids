//! error[E0277]: the trait bound `{integer}: AsExpression<diesel_typed_ids::id::IdSql<BookId, Integer>>` is not satisfied

use diesel::prelude::*;
use refused::pins;

fn main() {
    let _ = pins::table.filter(pins::book_id.gt(7)); // refused
}
