//! error[E0277]: the trait bound `i32: Expression` is not satisfied

use diesel::prelude::*;
use refused::{AuthorId, pins};

fn read(book: i32, author: AuthorId) {
    let _ = pins::table.find((book, author)).select(pins::book_id); // refused
}

fn main() {}
