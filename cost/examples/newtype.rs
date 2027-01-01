//! Ids as a project writes them by hand: a struct per table, over a column of numbers.

#[path = "../numbers.rs"]
#[macro_use]
mod numbers;
#[path = "../tables.rs"]
pub mod tables;

use diesel::{
    deserialize::{self, FromSql, FromSqlRow},
    expression::AsExpression,
    pg::{Pg, PgValue},
    serialize::{self, Output, ToSql},
    sql_types::Integer,
};

macro_rules! ids {
    ($($id:ident),+) => {
        $(
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, AsExpression, FromSqlRow,
            )]
            #[diesel(sql_type = Integer)]
            pub struct $id(i32);

            impl FromSql<Integer, Pg> for $id {
                fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
                    <i32 as FromSql<Integer, Pg>>::from_sql(bytes).map(Self)
                }
            }

            impl ToSql<Integer, Pg> for $id {
                fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
                    <i32 as ToSql<Integer, Pg>>::to_sql(&self.0, out)
                }
            }
        )+
    };
}

ids! { AuthorId, BookId, CopyId, LoanId, ReaderId, ShelfId }
