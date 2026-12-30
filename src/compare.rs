//! What the comparisons of an id column take: Diesel's, and keys from outside.

use crate::{ChosenKey, Holds, IdColumn, IdSql, KeySql, Row, Rows};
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

/// How a column compares: as Diesel does, with an id or an expression.
#[derive(Debug)]
pub enum Typed {}

/// How a column compares: with a key that no query read.
#[derive(Debug)]
pub enum Outside {}

/// Declares a trait of the columns that compare with a `T`. The column is its `Self`, because where
/// the id is, rustc suggests to dereference one that it refuses. The comparisons are its methods,
/// because an [`Unread`] that left this module bare could be written.
macro_rules! comparisons {
    (
        $(#[$about:meta])*
        $compare:ident: $typed:ident [$($name:ident $made:ident),+]
        Outside where [$($outside:tt)*] => $unread:ty, $bind:expr
    ) => {
        $(#[$about])*
        pub trait $compare<T, How>: ExpressionMethods<SqlType: SqlType + TypedExpressionType> {
            /// The right side.
            type Bound: $typed<Self::SqlType>;

            /// The comparison, given what Diesel makes of it.
            type Compared<E>;

            $(#[doc(hidden)]
            fn $name(self, other: T) -> Self::Compared<dsl::$made<Self, Self::Bound>>;)+
        }

        impl<C, ST, T> $compare<T, Typed> for C
        where
            C: ExpressionMethods<SqlType = ST>,
            ST: SqlType + TypedExpressionType,
            T: $typed<ST>,
        {
            type Bound = T;
            type Compared<E> = E;

            $(fn $name(self, other: T) -> dsl::$made<C, T> {
                ExpressionMethods::$name(self, other)
            })+
        }

        impl<C, ST, T> $compare<T, Outside> for C
        where
            C: ExpressionMethods<SqlType = ST> + IdColumn,
            $($outside)*
        {
            type Bound = $unread;
            type Compared<E> = <C::Rows as Rows>::Compared<C, Filter<E>>;

            $(fn $name(self, other: T) -> Self::Compared<dsl::$made<C, Self::Bound>> {
                let other = Unread($bind(other), PhantomData);
                C::Rows::compared(Filter(ExpressionMethods::$name(self, other)))
            })+
        }
    };
}

comparisons! {
    /// A column that compares with a `T`. `How` follows from the type, [`Typed`] or [`Outside`].
    #[diagnostic::on_unimplemented(
        message = "`{T}` is neither an id nor a key of the column `{Self}`",
        label = "takes its own ids and their keys",
        note = "another table's id finds the wrong row, and so does its number: read this one's id"
    )]
    Compare: AsExpression [eq Eq, ne NotEq, gt Gt, ge GtEq, lt Lt, le LtEq]
    Outside where [ST: IdColumnSql, T: Borrow<KeyOf<ST>>] => KeyOfColumn<ST>, one
}

comparisons! {
    /// [`Compare`], for `eq_any` and `ne_all`.
    #[diagnostic::on_unimplemented(
        message = "`{T}` is neither a list of ids nor of keys of the column `{Self}`",
        label = "takes its own ids and their keys",
        note = "another table's id finds the wrong row, and so does its number: read this one's id"
    )]
    CompareAny: AsInExpression [eq_any EqAny, ne_all NeAll]
    Outside where [ST: IdColumnSql, T: IntoIterator<Item: Borrow<KeyOf<ST>>>]
        => Unread<Vec<One<RowOf<ST>>>, ST>, each
}

fn one<R: Row>(key: impl Borrow<R::Key>) -> One<R> {
    One(*key.borrow())
}

fn each<R: Row>(keys: impl IntoIterator<Item: Borrow<R::Key>>) -> Vec<One<R>> {
    keys.into_iter().map(one).collect()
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

/// A table that finds a row by a `T`.
#[diagnostic::on_unimplemented(
    message = "`{T}` is neither an id nor a key of `{Self}`",
    label = "takes its own id and its key",
    note = "another table's id finds the wrong row, and so does its number: read this one's id"
)]
pub trait Find<T, How>: Sized {
    /// The query.
    type Found;

    #[doc(hidden)]
    fn find(self, id: T) -> Self::Found;
}

impl<Tab: FindDsl<T>, T> Find<T, Typed> for Tab {
    type Found = dsl::Find<Tab, T>;

    fn find(self, id: T) -> Self::Found {
        FindDsl::find(self, id)
    }
}

impl<Tab, C, ST, T> Find<T, Outside> for Tab
where
    Tab: Table<PrimaryKey = C> + FilterDsl<Filter<dsl::Eq<C, KeyOfColumn<ST>>>>,
    C: ExpressionMethods<SqlType = ST> + IdColumn,
    ST: IdColumnSql,
    T: Borrow<KeyOf<ST>>,
{
    type Found = <C::Rows as Rows>::Found<Tab, C, Filter<dsl::Eq<C, KeyOfColumn<ST>>>>;

    fn find(self, id: T) -> Self::Found {
        let column = self.primary_key();
        let id = Unread(one(id), PhantomData);
        C::Rows::found(self, Filter(ExpressionMethods::eq(column, id)))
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
///
/// `books of author_id { id: owned, author_id }` says that a book belongs to its author. A key of an
/// `owned` column is no filter by itself: an [`OwnerNeeded`](crate::OwnerNeeded) has `of` and
/// `any_owner`. The mark goes on every column that holds such an id, in any table.
#[macro_export]
macro_rules! id_columns {
    ($table:ident $(of $owner:ident)? { $($column:ident $(: $rows:ident)?),+ $(,)? }) => {
        $(impl $crate::HasOwner for $table::table {
            type Owner = $table::$owner;
        })?

        impl $table::table {
            /// Diesel's, and with a key from outside too.
            pub fn find<T, How>(self, id: T) -> <Self as $crate::Find<T, How>>::Found
            where
                Self: $crate::Find<T, How>,
            {
                $crate::Find::find(self, id)
            }
        }

        $(impl $crate::IdColumn for $table::$column {
            type Table = $table::table;
            type Rows = $crate::id_columns!(@rows $($rows)?);
        }

        impl $table::$column {
            $crate::id_columns! { @compare Compare eq Eq, ne NotEq, gt Gt, ge GtEq, lt Lt, le LtEq }
            $crate::id_columns! { @compare CompareAny eq_any EqAny, ne_all NeAll }
        })+
    };
    (@rows) => { $crate::Shared };
    (@rows owned) => { $crate::Owned };
    (@compare $compare:ident $($name:ident $made:ident),+) => {$(
        /// Diesel's, and with a key from outside too.
        pub fn $name<T, How>(
            self,
            other: T,
        ) -> <Self as $crate::$compare<T, How>>::Compared<
            $crate::diesel::dsl::$made<Self, <Self as $crate::$compare<T, How>>::Bound>,
        >
        where
            Self: $crate::$compare<T, How>,
        {
            $crate::$compare::$name(self, other)
        }
    )+};
}
