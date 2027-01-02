//! What the comparisons of an id column take: Diesel's, and keys from outside.

use crate::{ChosenKey, Holds, IdSql, KeySql, Row};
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
    sql_types::{Array, Nullable, SqlType, Text},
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
type KeySqlOf<ST> = KeySql<RowOf<ST>>;
type KeyOfColumn<ST> = Unread<One<RowOf<ST>>, ST>;

/// How a column compares: as Diesel does, with an id or an expression.
#[derive(Debug)]
pub enum Typed {}

/// How a column compares: with a key that no query read.
#[derive(Debug)]
pub enum Outside {}

/// How a column compares: with a text that the query casts to its key.
#[derive(Debug)]
pub enum FromText {}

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
        pub trait $compare<T, How>: Sized {
            $(
                /// What the comparison returns.
                type $made;

                /// Diesel's, and with a key from outside too.
                fn $name(self, other: T) -> Self::$made;
            )+
        }

        $(
            /// What the comparison of the column `C` with a `T` returns.
            pub type $made<C, T, How> = <C as $compare<T, How>>::$made;
        )+

        impl<C, ST, T> $compare<T, Typed> for C
        where
            C: ExpressionMethods<SqlType = ST>,
            ST: SqlType + TypedExpressionType,
            T: $typed<ST>,
        {
            $(
                type $made = dsl::$made<C, T>;

                fn $name(self, other: T) -> Self::$made {
                    ExpressionMethods::$name(self, other)
                }
            )+
        }

        impl<C, ST, T> $compare<T, Outside> for C
        where
            C: ExpressionMethods<SqlType = ST>,
            $($outside)*
        {
            $(
                type $made = Filter<dsl::$made<C, $unread>>;

                fn $name(self, other: T) -> Self::$made {
                    Filter(ExpressionMethods::$name(self, Unread($bind(other), PhantomData)))
                }
            )+
        }
    };
}

comparisons! {
    /// A column that compares with a `T`. `How` follows from the type: [`Typed`], [`Outside`] or
    /// [`FromText`].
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

macro_rules! from_text {
    ($($name:ident $made:ident),+) => {
        impl<C, ST, E> Compare<dsl::Cast<E, KeySqlOf<ST>>, FromText> for C
        where
            C: ExpressionMethods<SqlType = ST>,
            ST: IdColumnSql,
            E: Expression<SqlType = Text>,
        {
            $(
                type $made = Filter<dsl::$made<C, AsId<dsl::Cast<E, KeySqlOf<ST>>, ST>>>;

                fn $name(self, text: dsl::Cast<E, KeySqlOf<ST>>) -> Self::$made {
                    Filter(ExpressionMethods::$name(self, AsId(text, PhantomData)))
                }
            )+
        }
    };
}

from_text! { eq Eq, ne NotEq, gt Gt, ge GtEq, lt Lt, le LtEq }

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

/// An expression of a key as one of the SQL type `ST`, for the right side of a comparison, which only
/// this module makes. It is no `SelectableExpression`, so nothing reads it into an id.
#[derive(Debug, Clone, Copy)]
pub struct AsId<E, ST>(E, PhantomData<fn() -> ST>);

impl<E, ST: SqlType + TypedExpressionType> Expression for AsId<E, ST> {
    type SqlType = ST;
}

impl<E: AppearsOnTable<QS>, ST, QS: ?Sized> AppearsOnTable<QS> for AsId<E, ST> where Self: Expression
{}

impl<E: ValidGrouping<G>, ST, G> ValidGrouping<G> for AsId<E, ST> {
    type IsAggregate = E::IsAggregate;
}

impl<E: QueryId, ST: 'static> QueryId for AsId<E, ST> {
    type QueryId = AsId<E::QueryId, ST>;

    const HAS_STATIC_QUERY_ID: bool = E::HAS_STATIC_QUERY_ID;
}

impl<E: QueryFragment<Pg>, ST> QueryFragment<Pg> for AsId<E, ST> {
    fn walk_ast<'b>(&'b self, out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        self.0.walk_ast(out)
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
    C: ExpressionMethods<SqlType = ST>,
    ST: IdColumnSql,
    T: Borrow<KeyOf<ST>>,
{
    type Found = dsl::Filter<Tab, Filter<dsl::Eq<C, KeyOfColumn<ST>>>>;

    fn find(self, id: T) -> Self::Found {
        let column = self.primary_key();
        FilterDsl::filter(self, Compare::<T, Outside>::eq(column, id))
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
/// Every column has `eq`, `ne`, `eq_any` and `ne_all`, and the one called `id` has `gt`, `ge`, `lt` and
/// `le` too. A column of another name doesn't, even when it is its table's primary key. Few queries
/// order such a column by a number, and each method of a column costs the compiler. One that does calls
/// [`Compare`]'s by its path, as an import clashes with Diesel's.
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
/// books::table.filter(diesel_typed_ids::Compare::gt(books::author_id, 7));
/// # }
/// ```
// A schema expands this once for each id column, foreign keys included, so the compiler pays for every
// word. It names `How` in each call: without it, rustc tries every impl. `tests/compile_time.rs` counts.
#[macro_export]
macro_rules! id_columns {
    ($table:ident { $($column:ident),+ $(,)? }) => {
        impl $table::table {
            /// Diesel's, and with a key from outside too.
            pub fn find<T, How>(self, id: T) -> <Self as $crate::Find<T, How>>::Found
            where
                Self: $crate::Find<T, How>,
            {
                <Self as $crate::Find<T, How>>::find(self, id)
            }
        }

        $(impl $table::$column {
            $crate::id_columns! { @compare Compare eq Eq, ne NotEq }
            $crate::id_columns! { @compare CompareAny eq_any EqAny, ne_all NeAll }
            $crate::id_columns! { @order $column }
        })+
    };
    (@order id) => {
        $crate::id_columns! { @compare Compare gt Gt, ge GtEq, lt Lt, le LtEq }
    };
    (@order $column:ident) => {};
    (@compare $compare:ident $($name:ident $made:ident),+) => {$(
        /// Diesel's, and with a key from outside too.
        pub fn $name<T, How>(self, other: T) -> $crate::compared::$made<Self, T, How>
        where
            Self: $crate::$compare<T, How>,
        {
            <Self as $crate::$compare<T, How>>::$name(self, other)
        }
    )+};
}
