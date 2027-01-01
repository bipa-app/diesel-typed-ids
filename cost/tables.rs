//! Six tables with four foreign keys each, and five queries on each table. `schema!` declares a table.

use crate::{AuthorId, BookId, CopyId, LoanId, ReaderId, ShelfId};
use diesel::{prelude::*, result::QueryResult};
use diesel_async::{AsyncPgConnection, RunQueryDsl};

/// A table and its queries: by a number from outside, by a list of them, by another table's id, an
/// update and an insert. Each table reads other columns, as no two queries of a project are alike.
macro_rules! table {
    (
        $table:ident $queries:ident $id:ident [$first:ident $second:ident $third:ident $fourth:ident]
        $($read:ident: $type:ty),+
    ) => {
        schema! { $table $id $first $second $third $fourth }

        pub mod $queries {
            use super::*;

            pub async fn by_number(
                db: &mut AsyncPgConnection,
                number: i32,
            ) -> QueryResult<($id, $first, $($type),+)> {
                $table::table
                    .find(number)
                    .select(($table::id, $table::first_id, $($table::$read),+))
                    .first(db)
                    .await
            }

            pub async fn by_numbers(
                db: &mut AsyncPgConnection,
                numbers: Vec<i32>,
            ) -> QueryResult<Vec<($id, Option<$fourth>)>> {
                $table::table
                    .filter($table::id.eq_any(numbers))
                    .filter($table::done.eq(true))
                    .select(($table::id, $table::fourth_id))
                    .load(db)
                    .await
            }

            pub async fn by_first(
                db: &mut AsyncPgConnection,
                first: $first,
            ) -> QueryResult<Vec<($($type,)+ $id)>> {
                $table::table
                    .filter($table::first_id.eq(first))
                    .order($table::id.desc())
                    .select(($($table::$read,)+ $table::id))
                    .load(db)
                    .await
            }

            pub async fn finish(
                db: &mut AsyncPgConnection,
                id: $id,
                fourth: $fourth,
            ) -> QueryResult<usize> {
                diesel::update($table::table.filter($table::id.eq(id)))
                    .set(($table::done.eq(true), $table::fourth_id.eq(Some(fourth))))
                    .execute(db)
                    .await
            }

            pub async fn add(
                db: &mut AsyncPgConnection,
                first: $first,
                second: $second,
            ) -> QueryResult<$id> {
                diesel::insert_into($table::table)
                    .values((
                        $table::first_id.eq(first),
                        $table::second_id.eq(second),
                        $table::name.eq("new"),
                    ))
                    .returning($table::id)
                    .get_result(db)
                    .await
            }
        }
    };
}

table! { authors author_queries AuthorId [BookId CopyId LoanId ReaderId] name: String, amount: i64 }
table! { books book_queries BookId [AuthorId ShelfId CopyId LoanId] note: Option<String>, kind: i16 }
table! { copies copy_queries CopyId [BookId ShelfId ReaderId LoanId] done: bool, name: String }
table! { loans loan_queries LoanId [CopyId ReaderId BookId ShelfId] amount: i64, pages: Option<i32> }
table! { readers reader_queries ReaderId [LoanId BookId AuthorId CopyId] kind: i16, done: bool }
table! { shelves shelf_queries ShelfId [ReaderId AuthorId BookId CopyId] pages: Option<i32>, note: Option<String> }
