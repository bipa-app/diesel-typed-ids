use crate::key::{BaseType, ColumnType, Key};
#[cfg(feature = "plain-columns")]
use diesel::sql_types::{BigInt, Integer};
use diesel::{
    backend::Backend,
    deserialize::{self, FromSql, FromSqlRow},
    expression::{AsExpression, CastsTo, FallibleCastsTo},
    internal::derives::as_expression::Bound,
    pg::{Pg, PgTypeMetadata},
    query_builder::QueryId,
    serialize::{self, Output, ToSql},
    sql_types::{HasSqlType, Nullable, SingleValue, SqlOrd, SqlType, Text, is_nullable},
};
use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
    ops::Deref,
};

/// The table an [`Id`] is a row of. [`ids!`](crate::ids) implements it.
pub trait Row: 'static {
    /// What the id holds.
    type Key: Key;

    /// The id's name in `Debug` output.
    const ID: &'static str;
}

/// A [`Row`] whose id serializes, as its key does.
#[cfg(feature = "serde")]
pub trait SerializedRow: Row<Key: serde::Serialize> {}

/// The SQL type of an id's key.
pub type KeySql<R> = <<R as Row>::Key as Key>::Sql;

/// A column type that can hold ids of `R`: the SQL type of their key, or a domain over it.
#[diagnostic::on_unimplemented(
    message = "a column of the type `{Self}` cannot hold an id of `{R}`"
)]
pub trait Holds<R: Row>: 'static {}

#[diagnostic::do_not_recommend]
impl<R: Row, C: ColumnType<Base = KeySql<R>> + 'static> Holds<R> for C {}

/// The SQL type of a column that holds ids of `R`, and that is a `C` in the database.
///
/// It is a SQL type only if a `C` can hold them, so a schema and its `ids!` that disagree on a key
/// don't compile.
pub struct IdSql<R: Row, C = KeySql<R>>(PhantomData<fn() -> (R, C)>);

/// As Diesel's SQL types are, so that a query with an id in it is `Copy` and prints where one with a
/// number is. No value of it exists.
impl<R: Row, C> Clone for IdSql<R, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row, C> Copy for IdSql<R, C> {}

impl<R: Row, C> fmt::Debug for IdSql<R, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(R::ID)
    }
}

impl<R: Row, C: Holds<R>> SqlType for IdSql<R, C> {
    type IsNull = is_nullable::NotNull;

    const IS_ARRAY: bool = false;
}

impl<R: Row, C: Holds<R>> SingleValue for IdSql<R, C> {}

/// For `min` and `max`, and so only for a key whose type has them. Postgres has them for UUIDs from 18
/// on, and Diesel for none.
impl<R: Row<Key: Key<Sql: SqlOrd>>, C: Holds<R>> SqlOrd for IdSql<R, C> {}

/// For a table that names a row of any other by the text of its key, as an outbox or a log does.
impl<R: Row, C: Holds<R>> CastsTo<Text> for IdSql<R, C> where KeySql<R>: CastsTo<Text> {}

impl<R: Row, C: Holds<R>> FallibleCastsTo<Text> for IdSql<R, C> where KeySql<R>: CastsTo<Text> {}

impl<R: Row, C: Holds<R>> QueryId for IdSql<R, C> {
    type QueryId = Self;

    const HAS_STATIC_QUERY_ID: bool = true;
}

impl<R: Row, C: Holds<R>> HasSqlType<IdSql<R, C>> for Pg {
    fn metadata(lookup: &mut Self::MetadataLookup) -> PgTypeMetadata {
        <KeySql<R> as BaseType>::metadata(lookup)
    }
}

/// The id of a row of `R` that a query read.
#[derive(FromSqlRow)]
#[cfg_attr(feature = "plain-columns", derive(AsExpression))]
#[cfg_attr(
    feature = "plain-columns",
    diesel(sql_type = Integer),
    diesel(sql_type = BigInt)
)]
#[cfg_attr(
    all(feature = "plain-columns", feature = "uuid"),
    diesel(sql_type = diesel::sql_types::Uuid)
)]
pub struct Id<R: Row>(R::Key, PhantomData<fn() -> R>);

impl<R: Row> Clone for Id<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for Id<R> {}

impl<R: Row> PartialEq for Id<R> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<R: Row> Eq for Id<R> {}

impl<R: Row> PartialOrd for Id<R> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<R: Row> Ord for Id<R> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl<R: Row> Hash for Id<R> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl<R: Row> fmt::Debug for Id<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(R::ID).field(&self.0).finish()
    }
}

impl<R: Row> Deref for Id<R> {
    type Target = R::Key;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<R: Row, C: Holds<R>> FromSql<IdSql<R, C>, Pg> for Id<R> {
    fn from_sql(bytes: <Pg as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        <R::Key as FromSql<KeySql<R>, Pg>>::from_sql(bytes).map(|key| Self(key, PhantomData))
    }
}

impl<R: Row, C: Holds<R>> ToSql<IdSql<R, C>, Pg> for Id<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        <R::Key as ToSql<KeySql<R>, Pg>>::to_sql(&self.0, out)
    }
}

impl<R: Row, C: Holds<R>> ToSql<Nullable<IdSql<R, C>>, Pg> for Id<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        ToSql::<IdSql<R, C>, Pg>::to_sql(self, out)
    }
}

/// What `derive(AsExpression)` writes, which takes no SQL type with a parameter of its own.
macro_rules! bound_as {
    ($($sql:ty),+) => {$(
        impl<R: Row, C: Holds<R>> AsExpression<$sql> for Id<R> {
            type Expression = Bound<$sql, Self>;

            fn as_expression(self) -> Self::Expression {
                Bound::new(self)
            }
        }

        impl<R: Row, C: Holds<R>> AsExpression<$sql> for &Id<R> {
            type Expression = Bound<$sql, Self>;

            fn as_expression(self) -> Self::Expression {
                Bound::new(self)
            }
        }

        impl<R: Row, C: Holds<R>> AsExpression<$sql> for &&Id<R> {
            type Expression = Bound<$sql, Self>;

            fn as_expression(self) -> Self::Expression {
                Bound::new(self)
            }
        }
    )+};
}

bound_as!(IdSql<R, C>, Nullable<IdSql<R, C>>);

/// The plain types of the keys, for the columns that have not moved.
#[cfg(feature = "plain-columns")]
macro_rules! plain_columns {
    ($($(#[$when:meta])? $sql:ty),+) => {$(
        $(#[$when])?
        impl<R: Row<Key: FromSql<$sql, Pg>>> FromSql<$sql, Pg> for Id<R> {
            fn from_sql(bytes: <Pg as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
                <R::Key as FromSql<$sql, Pg>>::from_sql(bytes).map(|key| Self(key, PhantomData))
            }
        }

        $(#[$when])?
        impl<R: Row<Key: ToSql<$sql, Pg>>> ToSql<$sql, Pg> for Id<R> {
            fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
                <R::Key as ToSql<$sql, Pg>>::to_sql(&self.0, out)
            }
        }
    )+};
}

#[cfg(feature = "plain-columns")]
plain_columns!(
    Integer,
    BigInt,
    #[cfg(feature = "uuid")]
    diesel::sql_types::Uuid
);

#[cfg(feature = "serde")]
impl<R: SerializedRow> serde::Serialize for Id<R> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
