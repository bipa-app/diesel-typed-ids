use crate::{Holds, IdSql, Key, KeySql, Row};
use diesel::{
    expression::{
        AppearsOnTable, AsExpression, Expression, SelectableExpression, TypedExpressionType,
        ValidGrouping, is_aggregate,
    },
    pg::Pg,
    query_builder::{AstPass, QueryFragment, QueryId},
    result::QueryResult,
    serialize::{self, Output, ToSql},
    sql_types::{Array, Bool, BoolOrNullableBool, Nullable, SqlType},
};
use std::{fmt, marker::PhantomData};

/// A key that may be an id's, to filter a column by.
#[derive(Debug, Clone, Copy)]
pub struct Raw<K>(K);

/// `contracts::id.eq(raw(request.contract_id))`
#[must_use]
pub const fn raw<K: Key>(key: K) -> Raw<K> {
    Raw(key)
}

/// A key bound as an id of `R` that no query read. It leaves this module only in a filter.
struct Unread<R: Row>(R::Key);

impl<R: Row> Clone for Unread<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for Unread<R> {}

impl<R: Row> fmt::Debug for Unread<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<R: Row> ToSql<IdSql<R>, Pg> for Unread<R> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        <R::Key as ToSql<KeySql<R>, Pg>>::to_sql(&self.0, out)
    }
}

/// [`Raw`] beside a column of the SQL type `ST` that holds ids of `R`. It is no
/// `SelectableExpression`, so nothing reads it into an id.
#[derive(Debug, Clone, Copy)]
pub struct RawBind<R: Row, ST>(Unread<R>, PhantomData<fn() -> ST>);

impl<R: Row, C: Holds<R>> AsExpression<IdSql<R, C>> for Raw<R::Key> {
    type Expression = RawBind<R, IdSql<R, C>>;

    fn as_expression(self) -> Self::Expression {
        RawBind(Unread(self.0), PhantomData)
    }
}

impl<R: Row, C: Holds<R>> AsExpression<Nullable<IdSql<R, C>>> for Raw<R::Key> {
    type Expression = RawBind<R, Nullable<IdSql<R, C>>>;

    fn as_expression(self) -> Self::Expression {
        RawBind(Unread(self.0), PhantomData)
    }
}

impl<R: Row, ST: SqlType + TypedExpressionType> Expression for RawBind<R, ST> {
    type SqlType = ST;
}

impl<R: Row, ST, QS: ?Sized> AppearsOnTable<QS> for RawBind<R, ST> where Self: Expression {}

impl<R: Row, ST, G> ValidGrouping<G> for RawBind<R, ST> {
    type IsAggregate = is_aggregate::Never;
}

impl<R: Row, ST: 'static> QueryId for RawBind<R, ST> {
    type QueryId = Self;

    const HAS_STATIC_QUERY_ID: bool = true;
}

impl<R: Row, ST> QueryFragment<Pg> for RawBind<R, ST> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        out.push_bind_param::<IdSql<R>, Unread<R>>(&self.0)
    }
}

/// The SQL type of an id column, nullable or not.
pub trait IdColumn: SqlType {
    /// The table whose ids it holds.
    type Row: Row;
    /// What comparing the column answers.
    type Compared: SqlType + BoolOrNullableBool + TypedExpressionType;
}

impl<R: Row, C: Holds<R>> IdColumn for IdSql<R, C> {
    type Row = R;
    type Compared = Bool;
}

impl<R: Row, C: Holds<R>> IdColumn for Nullable<IdSql<R, C>> {
    type Row = R;
    type Compared = Nullable<Bool>;
}

/// The table whose ids a column holds.
type RowOf<C> = <<C as Expression>::SqlType as IdColumn>::Row;

/// Filters an id column by keys that may be ids.
pub trait EqAnyRaw: Expression<SqlType: IdColumn> + Sized {
    /// `contracts::id.eq_any_raw(&request.contract_ids)`: `= ANY` over one array bind.
    fn eq_any_raw(self, keys: &[<RowOf<Self> as Row>::Key]) -> AnyRaw<Self, RowOf<Self>> {
        AnyRaw(self, keys.iter().copied().map(Unread).collect())
    }
}

impl<C: Expression<SqlType: IdColumn>> EqAnyRaw for C {}

/// What [`EqAnyRaw::eq_any_raw`] returns.
#[derive(Debug, Clone)]
pub struct AnyRaw<C, R: Row>(C, Vec<Unread<R>>);

impl<C: Expression<SqlType: IdColumn>, R: Row> Expression for AnyRaw<C, R> {
    type SqlType = <C::SqlType as IdColumn>::Compared;
}

impl<C: AppearsOnTable<QS>, R: Row, QS: ?Sized> AppearsOnTable<QS> for AnyRaw<C, R> where
    Self: Expression
{
}

impl<C: SelectableExpression<QS>, R: Row, QS: ?Sized> SelectableExpression<QS> for AnyRaw<C, R> where
    Self: AppearsOnTable<QS>
{
}

impl<C: ValidGrouping<G>, R: Row, G> ValidGrouping<G> for AnyRaw<C, R> {
    type IsAggregate = C::IsAggregate;
}

impl<C: QueryId, R: Row> QueryId for AnyRaw<C, R> {
    type QueryId = AnyRaw<C::QueryId, R>;

    const HAS_STATIC_QUERY_ID: bool = C::HAS_STATIC_QUERY_ID;
}

impl<C: QueryFragment<Pg>, R: Row> QueryFragment<Pg> for AnyRaw<C, R> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        // In parentheses, as Diesel writes a comparison: `x = a = ANY(b)` is a syntax error.
        out.push_sql("(");
        self.0.walk_ast(out.reborrow())?;
        out.push_sql(" = ANY(");
        out.push_bind_param::<Array<IdSql<R>>, Vec<Unread<R>>>(&self.1)?;
        out.push_sql("))");
        Ok(())
    }
}
