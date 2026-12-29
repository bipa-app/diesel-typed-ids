//! Row ids that only a Diesel read creates, with a SQL type per table.
//!
//! [`Id<R>`](Id) proves that a row was read: its field is private and the crate has no constructor.
//! [`IdSql<R>`](IdSql) is an `int4` in the database and a type of its own in Rust, so a column of
//! one table neither reads into another table's id nor compares with it.
//!
//! A number from outside (a request field, a message payload) filters through [`raw`] or
//! [`EqAnyRaw::eq_any_raw`], which have no way into a `SELECT` list; the query returns the id.
//!
//! ```
//! diesel_typed_ids::ids! { AuthorId, BookId }
//!
//! diesel::table! {
//!     use diesel::sql_types::*;
//!     use super::sql;
//!     books (id) { id -> sql::BookId, author_id -> sql::AuthorId, }
//! }
//! # fn main() {}
//! ```

mod id;
mod raw;

#[cfg(feature = "serde")]
pub use id::SerializedRow;
pub use id::{Id, IdSql, Row};
pub use raw::{AnyRaw, EqAnyRaw, IdColumn, Raw, RawBind, raw};

/// Declares ids: for each name, the alias `Name` of its [`Id`], the row `row::Name` and the column
/// type `sql::Name`.
#[macro_export]
macro_rules! ids {
    ($($id:ident),+ $(,)?) => {
        /// The row each id belongs to: a type parameter, never a value.
        pub mod row {
            $(
                #[allow(missing_docs, missing_debug_implementations)]
                pub enum $id {}

                impl $crate::Row for $id {
                    const ID: &'static str = stringify!($id);
                }
            )+
        }

        /// The SQL type of each id's columns.
        pub mod sql {
            $(
                #[allow(missing_docs)]
                pub type $id = $crate::IdSql<super::row::$id>;
            )+
        }

        $(
            #[allow(missing_docs)]
            pub type $id = $crate::Id<row::$id>;
        )+
    };
}
