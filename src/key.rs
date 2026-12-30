//! What an id can be: the key in Rust, and its type in the database.

use diesel::{
    deserialize::FromSql,
    pg::{Pg, PgTypeMetadata},
    serialize::ToSql,
    sql_types::{BigInt, HasSqlType, Integer, SqlType, TypeMetadata, is_nullable},
};
use std::{fmt::Debug, hash::Hash};

/// What an [`Id`](crate::Id) holds: an `i32`, an `i64` or, with the `uuid` feature, a UUID.
///
/// A project may implement it for a type of its own. If that has a SQL type of its own too, the SQL
/// type needs [`ColumnType`], with itself as the base.
pub trait Key:
    Copy + Ord + Hash + Debug + Send + Sync + 'static + FromSql<Self::Sql, Pg> + ToSql<Self::Sql, Pg>
{
    /// Its type in the database, a base type and no domain.
    type Sql: BaseType;
}

impl Key for i32 {
    type Sql = Integer;
}

impl Key for i64 {
    type Sql = BigInt;
}

/// A key that whoever inserts the row chooses, as a UUID is.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no key to insert: the database gives it, or another row's id has it"
)]
pub trait ChosenKey: Key {}

/// A bound only: a SQL type that Diesel can bind and that is over no other. Every [`ColumnType`] that
/// is its own base has it, and nobody implements it.
pub trait BaseType:
    SqlType<IsNull = is_nullable::NotNull> + ColumnType<Base = Self> + 'static
{
    #[doc(hidden)]
    fn metadata(lookup: &mut <Pg as TypeMetadata>::MetadataLookup) -> PgTypeMetadata;
}

impl<ST> BaseType for ST
where
    ST: SqlType<IsNull = is_nullable::NotNull> + ColumnType<Base = Self> + 'static,
    Pg: HasSqlType<ST>,
{
    fn metadata(lookup: &mut <Pg as TypeMetadata>::MetadataLookup) -> PgTypeMetadata {
        <Pg as HasSqlType<ST>>::metadata(lookup)
    }
}

/// The SQL type of a column that can hold keys: a base type, whose base is itself, or a domain over
/// one.
///
/// `Integer`, `BigInt` and `Uuid` have it. Implement it for a domain, with the type it is over:
///
/// ```
/// # use diesel::sql_types::{BigInt, SqlType};
/// #[derive(SqlType)]
/// #[diesel(postgres_type(name = "positive_bigint"))]
/// pub struct PositiveBigint;
///
/// impl diesel_typed_ids::ColumnType for PositiveBigint {
///     type Base = BigInt;
/// }
/// ```
pub trait ColumnType {
    /// The type itself, or the one the domain is over.
    type Base;
}

impl ColumnType for Integer {
    type Base = Self;
}

impl ColumnType for BigInt {
    type Base = Self;
}
