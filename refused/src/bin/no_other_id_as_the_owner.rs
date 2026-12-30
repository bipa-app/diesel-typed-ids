//! error[E0277]: `diesel_typed_ids::id::Id<BookId>` is neither an id nor a key of the column `refused::notes::author_id`

use diesel::prelude::*;
use refused::{BookId, notes};

fn read(book: BookId) {
    let _ = notes::table.filter(notes::id.eq(90).of(book)); // refused
}

fn main() {}
