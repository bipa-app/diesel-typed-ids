//! This library's ids, in tables as `typed-schema` writes them.

/// A table whose columns have the type of their ids.
macro_rules! schema {
    ($table:ident $id:ident $first:ident $second:ident $third:ident $fourth:ident) => {
        diesel::table! {
            use diesel::sql_types::*;

            $table (id) {
                id -> crate::sql::$id<Int4>,
                first_id -> crate::sql::$first<Int4>,
                second_id -> crate::sql::$second<Int4>,
                third_id -> crate::sql::$third<Int4>,
                fourth_id -> Nullable<crate::sql::$fourth<Int4>>,
                created_at -> Timestamp,
                name -> Text,
                note -> Nullable<Text>,
                amount -> Int8,
                done -> Bool,
                kind -> Int2,
                pages -> Nullable<Int4>,
            }
        }
        crate::sql::columns! { $table { id, first_id, second_id, third_id, fourth_id } }
    };
}

#[path = "../tables.rs"]
pub mod tables;

diesel_typed_ids::ids! { AuthorId, BookId, CopyId, LoanId, ReaderId, ShelfId }
