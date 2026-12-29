//! error[E0117]: only traits defined in the current crate can be implemented for types defined outside of the crate

use refused::BookId;

impl From<i32> for BookId {
    // refused

    fn from(_: i32) -> Self {
        unreachable!()
    }
}

fn main() {}
