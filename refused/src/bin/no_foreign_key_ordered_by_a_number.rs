//! error[E0277]: the trait bound `{integer}: AsExpression<diesel_typed_ids::id::IdSql<AuthorId, Integer>>` is not satisfied

use diesel::prelude::*;
use refused::books;

fn main() {
    let _ = books::table.filter(books::author_id.gt(41)); // refused
}
