use crate::{IdSql, Row};
use diesel::{
    expression::{
        AppearsOnTable, AsExpression, Expression, SelectableExpression, TypedExpressionType,
        ValidGrouping, is_aggregate,
    },
    pg::Pg,
    query_builder::{AstPass, QueryFragment, QueryId},
    result::QueryResult,
    sql_types::{Array, Bool, BoolOrNullableBool, Integer, Nullable, SqlType},
};
use std::marker::PhantomData;

/// A number that may be an id, to filter a column by.
#[derive(Debug, Clone, Copy)]
pub struct Raw(i32);

/// `contracts::id.eq(raw(request.contract_id))`
#[must_use]
pub const fn raw(id: i32) -> Raw {
    Raw(id)
}

/// [`Raw`] beside a column of the SQL type `ST`. It is no `SelectableExpression`, so nothing reads
/// it into an id.
#[derive(Debug, Clone, Copy)]
pub struct RawBind<ST>(i32, PhantomData<fn() -> ST>);

impl<R: Row> AsExpression<IdSql<R>> for Raw {
    type Expression = RawBind<IdSql<R>>;

    fn as_expression(self) -> Self::Expression {
        RawBind(self.0, PhantomData)
    }
}

impl<R: Row> AsExpression<Nullable<IdSql<R>>> for Raw {
    type Expression = RawBind<Nullable<IdSql<R>>>;

    fn as_expression(self) -> Self::Expression {
        RawBind(self.0, PhantomData)
    }
}

impl<ST: SqlType + TypedExpressionType> Expression for RawBind<ST> {
    type SqlType = ST;
}

impl<ST, QS: ?Sized> AppearsOnTable<QS> for RawBind<ST> where Self: Expression {}

impl<ST, G> ValidGrouping<G> for RawBind<ST> {
    type IsAggregate = is_aggregate::Never;
}

impl<ST: 'static> QueryId for RawBind<ST> {
    type QueryId = Self;

    const HAS_STATIC_QUERY_ID: bool = true;
}

impl<ST> QueryFragment<Pg> for RawBind<ST> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        out.push_bind_param::<Integer, i32>(&self.0)
    }
}

/// The SQL type of an id column, nullable or not.
pub trait IdColumn: SqlType {
    /// What comparing the column answers.
    type Compared: SqlType + BoolOrNullableBool + TypedExpressionType;
}

impl<R: Row> IdColumn for IdSql<R> {
    type Compared = Bool;
}

impl<R: Row> IdColumn for Nullable<IdSql<R>> {
    type Compared = Nullable<Bool>;
}

/// Filters an id column by numbers that may be ids.
pub trait EqAnyRaw: Expression<SqlType: IdColumn> + Sized {
    /// `contracts::id.eq_any_raw(&request.contract_ids)`: `= ANY` over one array bind.
    fn eq_any_raw(self, ids: &[i32]) -> AnyRaw<'_, Self> {
        AnyRaw(self, ids)
    }
}

impl<C: Expression<SqlType: IdColumn>> EqAnyRaw for C {}

/// What [`EqAnyRaw::eq_any_raw`] returns.
#[derive(Debug, Clone, Copy)]
pub struct AnyRaw<'a, C>(C, &'a [i32]);

impl<C: Expression<SqlType: IdColumn>> Expression for AnyRaw<'_, C> {
    type SqlType = <C::SqlType as IdColumn>::Compared;
}

impl<C: AppearsOnTable<QS>, QS: ?Sized> AppearsOnTable<QS> for AnyRaw<'_, C> where Self: Expression {}

impl<C: SelectableExpression<QS>, QS: ?Sized> SelectableExpression<QS> for AnyRaw<'_, C> where
    Self: AppearsOnTable<QS>
{
}

impl<C: ValidGrouping<G>, G> ValidGrouping<G> for AnyRaw<'_, C> {
    type IsAggregate = C::IsAggregate;
}

impl<C: QueryId> QueryId for AnyRaw<'_, C> {
    type QueryId = AnyRaw<'static, C::QueryId>;

    const HAS_STATIC_QUERY_ID: bool = C::HAS_STATIC_QUERY_ID;
}

impl<C: QueryFragment<Pg>> QueryFragment<Pg> for AnyRaw<'_, C> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Pg>) -> QueryResult<()> {
        // In parentheses, as Diesel writes a comparison: `x = a = ANY(b)` is a syntax error.
        out.push_sql("(");
        self.0.walk_ast(out.reborrow())?;
        out.push_sql(" = ANY(");
        out.push_bind_param::<Array<Integer>, &[i32]>(&self.1)?;
        out.push_sql("))");
        Ok(())
    }
}
