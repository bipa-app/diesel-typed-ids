//! error[E0117]: only traits defined in the current crate can be implemented

use refused::BookId;

impl From<i32> for BookId {
    fn from(_: i32) -> Self {
        unreachable!()
    }
}

fn main() {}
