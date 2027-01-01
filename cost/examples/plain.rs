//! Ids as Diesel has them: numbers.

#[path = "../numbers.rs"]
#[macro_use]
mod numbers;
#[path = "../tables.rs"]
pub mod tables;

pub type AuthorId = i32;
pub type BookId = i32;
pub type CopyId = i32;
pub type LoanId = i32;
pub type ReaderId = i32;
pub type ShelfId = i32;
