//! error[E0116]: cannot define inherent `impl` for a type outside of the crate where the type is defined

use refused::BookId;

impl BookId {
    // refused

    pub fn from_wire(raw: i32) -> Self {
        Self(raw, std::marker::PhantomData) // refused
    }
}

fn main() {}
