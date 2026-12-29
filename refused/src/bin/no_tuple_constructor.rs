//! error[E0423]: cannot initialize a tuple struct which contains private fields

use refused::BookId;

fn from_wire(raw: i32) -> BookId {
    diesel_typed_ids::Id(raw, std::marker::PhantomData) // refused
}

fn main() {}
