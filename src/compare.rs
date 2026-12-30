//! What the comparisons of an id column take: Diesel's, and keys from outside.

use crate::{ChosenKey, Holds, IdSql, Key, KeySql, Row};
use diesel::{
    Column, ExpressionMethods, Insertable, Table,
    backend::Backend,
    dsl,
    expression::{
        AppearsOnTable, AsExpression, Expression, TypedExpressionType, ValidGrouping, is_aggregate,
    },
    internal::derives::multiconnection::array_comparison::{AsInExpression, InExpression},
    pg::Pg,
    query_builder::{AstPass, QueryFragment, QueryId},
    query_dsl::methods::{FilterDsl, FindDsl},
    result::QueryResult,
    serialize::{self, Output, ToSql},
    sql_types::{Array, Nullable, SqlType},
};
use std::{borrow::Borrow, fmt, marker::PhantomData};

/// The SQL type of an id column: an [`IdSql`], or a `Nullable` one.
pub trait IdColumnSql: SqlType + TypedExpressionType {
    /// Whose ids it holds.
    type Row: Row;
}

impl<R: Row, C: Holds<R>> IdColumnSql for IdSql<R, C> {
    type Row = R;
}

impl<R: Row, C: Holds<R>> IdColumnSql for Nullable<IdSql<R, C>> {
    type Row = R;
}

type RowOf<ST> = <ST as IdColumnSql>::Row;
type KeyOf<ST> = <RowOf<ST> as Row>::Key;
type KeyOfColumn<ST> = Unread<One<RowOf<ST>>, ST>;

/// How an [`Operand`] compares: as Diesel does, with an id or an expression.
#[derive(Debug)]
pub enum Typed {}

/// How an [`Operand`] compares: as a key that no query read.
#[derive(Debug)]
pub enum Outside {}

/// What a column of the SQL type `ST` compares with. `How` follows from the type, [`Typed`] or
/// [`Outside`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` is neither an id nor a key of `{ST}`",
    label = "not an id of this column"
)]
pub trait Operand<ST: SqlType + TypedExpressionType, How> {
    /// The right side.
    type Bound: AsExpression<ST>;

    /// The comparison, given what Diesel makes of it.
    type Compared<E>;

    #[doc(hidden)]
    fn bound(self) -> Self::Bound;

    #[doc(hidden)]
    fn compared<E>(comparison: E) -> Self::Compared<E>;
}

impl<ST: SqlType + TypedExpressionType, T: AsExpression<ST>> Operand<ST, Typed> for T {
    type Bound = T;
    type Compared<E> = E;

    fn bound(self) -> T {
        self
    }

    fn compared<E>(comparison: E) -> E {
        comparison
    }
}

impl<ST: IdColumnSql<Row: Row<Key = K>>, K: Key> Operand<ST, Outside> for K {
    type Bound = KeyOfColumn<ST>;
    type Compared<E> = Filter<E>;

    fn bound(self) -> Self::Bound {
        Unread(One(self), PhantomData)
    }

    fn compared<E>(comparison: E) -> Filter<E> {
        Filter(comparison)
    }
}

/// [`Operand`], for `eq_any` and `ne_all`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is neither a list of ids nor of keys of `{ST}`",
    label = "not ids of this column"
)]
pub trait Operands<ST: SqlType + TypedExpressionType, How> {
    /// The right side.
    type Bound: AsInExpression<ST>;

    /// The comparison, given what Diesel makes of it.
    type Compared<E>;

    #[doc(hidden)]
    fn bound(self) -> Self::Bound;

    #[doc(hidden)]
    fn compared<E>(comparison: E) -> Self::Compared<E>;
}

impl<ST: SqlType + TypedExpressionType, T: AsInExpression<ST>> Operands<ST, Typed> for T {
    type Bound = T;
    type Compared<E> = E;

    fn bound(self) -> T {
        self
    }

    fn compared<E>(comparison: E) -> E {
        comparison
    }
}

impl<ST: IdColumnSql, L: IntoIterator<Item: Borrow<KeyOf<ST>>>> Operands<ST, Outside> for L {
    type Bound = Unread<Vec<One<RowOf<ST>>>, ST>;
    type Compared<E> = Filter<E>;

    fn bound(self) -> Self::Bound {
        let keys = self.into_iter().map(|key| One(*key.borrow())).collect();
        Unread(keys, PhantomData)
    }

    fn compared<E>(comparison: E) -> Filter<E> {
        Filter(comparison)
    }
}

/// One key, bound as an id of `R`.
pub struct One<R: Row>(R::Key);

impl<R: Row> Clone for One<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for One<R> {}

impl<R: Row> fmt::Debug for One<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<R: Row> ToSql<IdSql<R>, Pg> for One<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        <R::Key as ToSql<KeySql<R>, Pg>>::to_sql(&self.0, out)
    }
}

/// Keys as the right side of a comparison with a column of the SQL type `ST`. It is no
/// `SelectableExpression`, so nothing reads it into an id.
#[derive(Debug, Clone, Copy)]
pub struct Unread<Keys, ST>(Keys, PhantomData<fn() -> ST>);

impl<Keys, ST: SqlType + TypedExpressionType> Expression for Unread<Keys, ST> {
    type SqlType = ST;
}

impl<R: Row, ST: SqlType + TypedExpressionType> AsInExpression<ST> for Unread<Vec<One<R>>, ST> {
    type InExpression = Self;

    fn as_in_expression(self) -> Self {
        self
    }
}

impl<R: Row, ST: SqlType> InExpression for Unread<Vec<One<R>>, ST> {
    type SqlType = ST;

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    // Whether each key is an array.
    fn is_array(&self) -> bool {
        false
    }
}

impl<Keys, ST, QS: ?Sized> AppearsOnTable<QS> for Unread<Keys, ST> where Self: Expression {}

impl<Keys, ST, G> ValidGrouping<G> for Unread<Keys, ST> {
    type IsAggregate = is_aggregate::Never;
}

impl<Keys: 'static, ST: 'static> QueryId for Unread<Keys, ST> {
    type QueryId = Self;

    const HAS_STATIC_QUERY_ID: bool = true;
}

impl<R: Row, ST> QueryFragment<Pg> for Unread<One<R>, ST> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        out.push_bind_param::<IdSql<R>, _>(&self.0)
    }
}

impl<R: Row, ST> QueryFragment<Pg> for Unread<Vec<One<R>>, ST> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        out.push_bind_param::<Array<IdSql<R>>, _>(&self.0)
    }
}

/// What a table's `find` takes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is neither an id nor a key of `{Tab}`",
    label = "not an id of this table"
)]
pub trait PrimaryKey<Tab, How> {
    /// The query.
    type Found;

    #[doc(hidden)]
    fn find_in(self, table: Tab) -> Self::Found;
}

impl<Tab: FindDsl<T>, T> PrimaryKey<Tab, Typed> for T {
    type Found = dsl::Find<Tab, T>;

    fn find_in(self, table: Tab) -> Self::Found {
        table.find(self)
    }
}

impl<Tab, C, ST, K> PrimaryKey<Tab, Outside> for K
where
    Tab: Table<PrimaryKey = C> + FilterDsl<Filter<dsl::Eq<C, KeyOfColumn<ST>>>>,
    C: ExpressionMethods<SqlType = ST>,
    ST: IdColumnSql<Row: Row<Key = K>>,
    K: Key,
{
    type Found = dsl::Filter<Tab, Filter<dsl::Eq<C, KeyOfColumn<ST>>>>;

    fn find_in(self, table: Tab) -> Self::Found {
        let id = table.primary_key();
        FilterDsl::filter(table, Filter(id.eq(self.bound())))
    }
}

/// A comparison with keys from outside. It filters and writes nothing: `set` and `values` take
/// Diesel's comparison, and this is one only for the key of a new row, a [`ChosenKey`].
#[derive(Debug, Clone, Copy, QueryId, ValidGrouping)]
pub struct Filter<E>(E);

impl<E: Expression> Expression for Filter<E> {
    type SqlType = E::SqlType;
}

impl<E: AppearsOnTable<QS>, QS: ?Sized> AppearsOnTable<QS> for Filter<E> {}

impl<E: QueryFragment<DB>, DB: Backend> QueryFragment<DB> for Filter<E> {
    fn walk_ast<'b>(&'b self, out: AstPass<'_, 'b, DB>) -> QueryResult<()> {
        self.0.walk_ast(out)
    }
}

impl<C, ST> Insertable<C::Table> for Filter<dsl::Eq<C, KeyOfColumn<ST>>>
where
    C: Column<SqlType = ST, Table: Table<PrimaryKey = C>> + ExpressionMethods,
    ST: IdColumnSql<Row: Row<Key: ChosenKey>>,
    dsl::Eq<C, KeyOfColumn<ST>>: Insertable<C::Table>,
{
    type Values = <dsl::Eq<C, KeyOfColumn<ST>> as Insertable<C::Table>>::Values;

    fn values(self) -> Self::Values {
        self.0.values()
    }
}

/// Lets a table's id columns compare with keys from outside, and its `find` take one.
///
/// It gives the columns comparisons of their own, which Rust prefers to those of Diesel's
/// `ExpressionMethods`. With an id or an expression, they return the same as Diesel's.
///
/// ```
/// diesel_typed_ids::ids! { AuthorId, BookId }
///
/// diesel::table! {
///     use diesel::sql_types::*;
///     use super::sql;
///     books (id) { id -> sql::BookId<Int4>, author_id -> sql::AuthorId<Int4>, title -> Text, }
/// }
/// sql::columns! { books { id, author_id } }
///
/// # use diesel::prelude::*;
/// # fn main() {
/// books::table.filter(books::id.eq(7)).select(books::id);
/// books::table.find(7).filter(books::author_id.eq_any([1, 2]));
/// # }
/// ```
#[macro_export]
macro_rules! id_columns {
    ($table:ident { $($column:ident),+ $(,)? }) => {
        impl $table::table {
            /// Diesel's, and with a key from outside too.
            pub fn find<T: $crate::PrimaryKey<Self, How>, How>(self, id: T) -> T::Found {
                id.find_in(self)
            }
        }

        $(impl $table::$column {
            $crate::id_columns! { @compare Operand eq Eq, ne NotEq, gt Gt, ge GtEq, lt Lt, le LtEq }
            $crate::id_columns! { @compare Operands eq_any EqAny, ne_all NeAll }
        })+
    };
    (@compare $operand:ident $($name:ident $made:ident),+) => {$(
        /// Diesel's, and with a key from outside too.
        pub fn $name<T, How>(self, other: T) -> T::Compared<$crate::diesel::dsl::$made<Self, T::Bound>>
        where
            T: $crate::$operand<$crate::diesel::dsl::SqlTypeOf<Self>, How>,
        {
            let other = $crate::$operand::<$crate::diesel::dsl::SqlTypeOf<Self>, How>::bound(other);
            <T as $crate::$operand<_, How>>::compared($crate::diesel::ExpressionMethods::$name(self, other))
        }
    )+};
}
