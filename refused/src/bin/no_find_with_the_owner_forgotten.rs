//! error[E0277]: a key of `refused::notes::id` does not say whose row it is

use diesel::prelude::*;
use refused::{AuthorId, notes};

fn read(author: AuthorId) {
    let _ = notes::table.find(90).filter(notes::author_id.eq(author)); // refused
}

fn main() {}
