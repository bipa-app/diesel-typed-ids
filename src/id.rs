use diesel::{
    backend::Backend,
    deserialize::{self, FromSql, FromSqlRow},
    expression::AsExpression,
    pg::{Pg, PgTypeMetadata},
    query_builder::QueryId,
    serialize::{self, Output, ToSql},
    sql_types::{HasSqlType, Integer, SingleValue, SqlOrd, SqlType, is_nullable},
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
    /// The id's name in `Debug` output.
    const ID: &'static str;
}

/// A [`Row`] whose id serializes, as a number.
#[cfg(feature = "serde")]
pub trait SerializedRow: Row {}

/// The SQL type of a column that holds an id of `R`: `int4` in the database.
pub struct IdSql<R>(PhantomData<fn() -> R>);

impl<R: Row> SqlType for IdSql<R> {
    type IsNull = is_nullable::NotNull;

    const IS_ARRAY: bool = false;
}

impl<R: Row> SingleValue for IdSql<R> {}

impl<R: Row> SqlOrd for IdSql<R> {}

impl<R: Row> QueryId for IdSql<R> {
    type QueryId = Self;

    const HAS_STATIC_QUERY_ID: bool = true;
}

impl<R: Row> HasSqlType<IdSql<R>> for Pg {
    fn metadata(lookup: &mut Self::MetadataLookup) -> PgTypeMetadata {
        <Pg as HasSqlType<Integer>>::metadata(lookup)
    }
}

/// The id of a row of `R` that a query read.
#[derive(FromSqlRow, AsExpression)]
#[diesel(sql_type = IdSql<R>)]
#[cfg_attr(feature = "integer-columns", diesel(sql_type = Integer))]
pub struct Id<R: Row>(i32, PhantomData<fn() -> R>);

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
    type Target = i32;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<R: Row> FromSql<IdSql<R>, Pg> for Id<R> {
    fn from_sql(bytes: <Pg as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        <i32 as FromSql<Integer, Pg>>::from_sql(bytes).map(|id| Self(id, PhantomData))
    }
}

impl<R: Row> ToSql<IdSql<R>, Pg> for Id<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        <i32 as ToSql<Integer, Pg>>::to_sql(&self.0, out)
    }
}

#[cfg(feature = "integer-columns")]
impl<R: Row> FromSql<Integer, Pg> for Id<R> {
    fn from_sql(bytes: <Pg as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        <i32 as FromSql<Integer, Pg>>::from_sql(bytes).map(|id| Self(id, PhantomData))
    }
}

#[cfg(feature = "integer-columns")]
impl<R: Row> ToSql<Integer, Pg> for Id<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        <i32 as ToSql<Integer, Pg>>::to_sql(&self.0, out)
    }
}

#[cfg(feature = "serde")]
impl<R: SerializedRow> serde::Serialize for Id<R> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.0)
    }
}
