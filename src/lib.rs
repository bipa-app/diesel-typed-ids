//! Row ids that only a Diesel read creates, with a SQL type per table.
//!
//! [`Id<R>`](Id) proves that a row was read: its field is private and the crate has no constructor.
//! [`IdSql<R, C>`](IdSql) is the type of a column that holds one and that is a `C` in the database.
//! So a column of one table neither reads into another table's id nor compares with it.
//!
//! An id holds a [`Key`], an `i32` unless [`ids!`] says otherwise. A column says its own type, and a
//! domain says with [`ColumnType`] what it is over. If the two don't fit, the schema doesn't compile.
//!
//! A key from outside (a request field, a message payload) filters the columns of [`id_columns!`], and
//! has no way into a `SELECT` list; the query returns the id.
//!
//! ```
//! diesel_typed_ids::ids! { AuthorId, BookId }
//!
//! diesel::table! {
//!     use diesel::sql_types::*;
//!     use super::sql;
//!     books (id) { id -> sql::BookId<Int4>, author_id -> sql::AuthorId<Int4>, }
//! }
//! # fn main() {}
//! ```

mod compare;
mod id;
mod key;
#[cfg(feature = "uuid")]
mod uuid_key;

pub use compare::{
    AsId, Compare, CompareAny, Filter, Find, FromText, IdColumnSql, One, Outside, Typed, Unread,
};
/// What the comparisons of [`id_columns!`] return.
#[doc(hidden)]
pub mod compared {
    pub use crate::compare::{Eq, EqAny, Gt, GtEq, Lt, LtEq, NeAll, NotEq};
}
#[cfg(feature = "serde")]
pub use id::SerializedRow;
pub use id::{Holds, Id, IdSql, KeySql, Row};
pub use key::{BaseType, ChosenKey, ColumnType, Key};
#[cfg(feature = "uuid")]
pub use uuid_key::{NotAKey, UuidV4, UuidV7};

/// Declares ids: for each name, the alias `Name` of its [`Id`], the row `row::Name` and the column
/// type `sql::Name`. [`id_columns!`] is there too, as `sql::columns!`.
///
/// An id holds an `i32`, or the [`Key`] after its name:
///
/// ```
/// diesel_typed_ids::ids! { BookId, EventId: i64 }
/// # fn main() {}
/// ```
///
/// A column says what it is in the database as well, `sql::EventId<Int8>`. That is a SQL type only if
/// an `Int8` can hold the key, so a schema and its `ids!` that disagree don't compile.
#[macro_export]
macro_rules! ids {
    ($($id:ident $(: $key:ty)?),+ $(,)?) => {
        /// The row each id belongs to: a type parameter, never a value.
        pub mod row {
            $(
                #[allow(missing_docs, missing_debug_implementations)]
                pub enum $id {}
            )+
        }

        /// The SQL type of each id's columns.
        pub mod sql {
            pub use $crate::id_columns as columns;
            $(
                #[allow(missing_docs)]
                pub type $id<Column> = $crate::IdSql<super::row::$id, Column>;
            )+
        }

        $(
            impl $crate::Row for row::$id {
                type Key = $crate::ids!(@key $($key)?);

                const ID: &'static str = stringify!($id);
            }

            #[allow(missing_docs)]
            pub type $id = $crate::Id<row::$id>;
        )+
    };
    (@key) => { i32 };
    (@key $key:ty) => { $key };
}
