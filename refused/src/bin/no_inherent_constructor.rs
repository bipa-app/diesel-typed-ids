//! error[E0116]: cannot define inherent `impl`

use refused::BookId;

impl BookId {
    pub fn from_wire(raw: i32) -> Self {
        Self(raw, std::marker::PhantomData)
    }
}

fn main() {}
