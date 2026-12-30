//! Whose rows a key from outside may find.

use crate::Compare;
use diesel::{
    Insertable,
    associations::HasTable,
    backend::Backend,
    dsl,
    expression::{AppearsOnTable, Expression, ValidGrouping, is_aggregate},
    query_builder::{AstPass, QueryFragment, QueryId},
    query_dsl::methods::FilterDsl,
    result::QueryResult,
    sql_types::{Bool, BoolOrNullableBool, Nullable},
};
use std::marker::PhantomData;

/// A column that `sql::columns!` lists.
pub trait IdColumn {
    /// Its table or view.
    type Table;

    /// Whether the rows whose ids it holds are [`Owned`] or [`Shared`].
    type Rows: Rows;
}

/// A table whose rows belong to someone, `of` whom `sql::columns!` says.
pub trait HasOwner {
    /// The column that says whose a row is.
    type Owner: Default;
}

type OwnerOf<C> = <<C as IdColumn>::Table as HasOwner>::Owner;
type OwnerIs<C, T, How> = <OwnerOf<C> as Compare<T, How>>::Compared<
    dsl::Eq<OwnerOf<C>, <OwnerOf<C> as Compare<T, How>>::Bound>,
>;
type Owners<C, F, T, How> = OfOwner<F, OwnerIs<C, T, How>>;

/// What a comparison with a key from outside makes, `F` being the filter that it is.
pub trait Rows {
    /// In a column `C`.
    type Compared<C, F>;

    /// In the primary key `C` of `Tab`, for its `find`.
    type Found<Tab: FilterDsl<F>, C, F>;

    #[doc(hidden)]
    fn compared<C, F>(filter: F) -> Self::Compared<C, F>;

    #[doc(hidden)]
    fn found<Tab: FilterDsl<F>, C, F>(table: Tab, filter: F) -> Self::Found<Tab, C, F>;
}

/// Rows that a key alone finds.
#[derive(Debug)]
pub enum Shared {}

/// Rows with an owner: a key finds one once the query says whose, or that anyone's will do.
#[derive(Debug)]
pub enum Owned {}

impl Rows for Shared {
    type Compared<C, F> = F;
    type Found<Tab: FilterDsl<F>, C, F> = dsl::Filter<Tab, F>;

    fn compared<C, F>(filter: F) -> F {
        filter
    }

    fn found<Tab: FilterDsl<F>, C, F>(table: Tab, filter: F) -> dsl::Filter<Tab, F> {
        FilterDsl::filter(table, filter)
    }
}

impl Rows for Owned {
    type Compared<C, F> = OwnerNeeded<C, F>;
    type Found<Tab: FilterDsl<F>, C, F> = FindOwned<Tab, C, F>;

    fn compared<C, F>(filter: F) -> OwnerNeeded<C, F> {
        OwnerNeeded(filter, PhantomData)
    }

    fn found<Tab: FilterDsl<F>, C, F>(table: Tab, filter: F) -> FindOwned<Tab, C, F> {
        FindOwned(table, Self::compared(filter))
    }
}

/// A key from outside, compared with a column `C` whose rows have an owner. It filters once the query
/// says whose rows it wants.
#[derive(Debug, Clone, Copy)]
#[must_use = "say whose: `.of(owner)` or `.any_owner()`"]
pub struct OwnerNeeded<C, F>(F, PhantomData<fn() -> C>);

impl<C: IdColumn, F> OwnerNeeded<C, F> {
    /// Only this owner's rows: an id, or a key, of the column that the table says they are `of`.
    pub fn of<T, How>(self, owner: T) -> Owners<C, F, T, How>
    where
        C::Table: HasOwner,
        OwnerOf<C>: Compare<T, How>,
        OwnerIs<C, T, How>: Expression,
    {
        OfOwner(self.0, Compare::eq(OwnerOf::<C>::default(), owner))
    }

    /// The rows, whoever they belong to.
    pub fn any_owner(self) -> F {
        self.0
    }
}

/// Why an [`OwnerNeeded`] is no filter, and a [`FindOwned`] no query. No column implements it, and none
/// can: it would no longer ask for the owner.
#[diagnostic::on_unimplemented(
    message = "a key of `{Self}` does not say whose row it is",
    label = "needs `.of(owner)` or `.any_owner()`",
    note = "add `.of(owner)` after the key, or `.any_owner()` where the row may be anyone's"
)]
pub trait SaysWhose<Next = ()>: sealed::Nobody {}

mod sealed {
    pub trait Nobody {}
}

// All that a query asks of a filter waits for `SaysWhose`, so that each step stops on its error.
impl<C: SaysWhose, F> Expression for OwnerNeeded<C, F> {
    type SqlType = Bool;
}

impl<C: SaysWhose, F, QS: ?Sized> AppearsOnTable<QS> for OwnerNeeded<C, F> {}

impl<C: SaysWhose, F, G> ValidGrouping<G> for OwnerNeeded<C, F> {
    type IsAggregate = is_aggregate::Never;
}

impl<C: SaysWhose, F> QueryId for OwnerNeeded<C, F> {
    type QueryId = ();

    const HAS_STATIC_QUERY_ID: bool = false;
}

impl<C: SaysWhose, F: QueryFragment<DB>, DB: Backend> QueryFragment<DB> for OwnerNeeded<C, F> {
    fn walk_ast<'b>(&'b self, out: AstPass<'_, 'b, DB>) -> QueryResult<()> {
        self.0.walk_ast(out)
    }
}

/// The key of a new row, which has its owner beside it.
impl<C, F: Insertable<Tab>, Tab> Insertable<Tab> for OwnerNeeded<C, F> {
    type Values = F::Values;

    fn values(self) -> F::Values {
        self.0.values()
    }
}

/// The `find` of a table whose rows have an owner, with a key from outside. It is a query once it
/// says whose row it wants.
#[derive(Debug, Clone, Copy)]
#[must_use = "say whose: `.of(owner)` or `.any_owner()`"]
pub struct FindOwned<Tab, C, F>(Tab, OwnerNeeded<C, F>);

impl<Tab, C: IdColumn, F> FindOwned<Tab, C, F> {
    /// The row, if it is this owner's.
    pub fn of<T, How>(self, owner: T) -> dsl::Filter<Tab, Owners<C, F, T, How>>
    where
        C::Table: HasOwner,
        OwnerOf<C>: Compare<T, How>,
        OwnerIs<C, T, How>: Expression,
        Tab: FilterDsl<Owners<C, F, T, How>>,
    {
        FilterDsl::filter(self.0, self.1.of(owner))
    }

    /// The row, whoever it belongs to.
    pub fn any_owner(self) -> dsl::Filter<Tab, F>
    where
        Tab: FilterDsl<F>,
    {
        FilterDsl::filter(self.0, self.1.any_owner())
    }
}

/// What a query calls next, for the error that it stops on without an owner.
impl<Tab, C, F> FindOwned<Tab, C, F> {
    #[doc(hidden)]
    pub fn select<S>(self, _: S) -> Self
    where
        C: SaysWhose<S>,
    {
        self
    }

    #[doc(hidden)]
    pub fn filter<P>(self, _: P) -> Self
    where
        C: SaysWhose<P>,
    {
        self
    }
}

impl<Tab: HasTable, C: SaysWhose, F> HasTable for FindOwned<Tab, C, F> {
    type Table = Tab::Table;

    fn table() -> Tab::Table {
        Tab::table()
    }
}

/// A row by its key `F`, if it is the owner's `O`.
#[derive(Debug, Clone, Copy, QueryId, ValidGrouping)]
pub struct OfOwner<F, O>(F, O);

impl<F: Expression, O: Expression<SqlType: BoolOrNullableBool>> Expression for OfOwner<F, O> {
    type SqlType = Nullable<Bool>;
}

impl<F: AppearsOnTable<QS>, O: AppearsOnTable<QS>, QS: ?Sized> AppearsOnTable<QS> for OfOwner<F, O> where
    Self: Expression
{
}

impl<F: QueryFragment<DB>, O: QueryFragment<DB>, DB: Backend> QueryFragment<DB> for OfOwner<F, O> {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, DB>) -> QueryResult<()> {
        out.push_sql("(");
        self.0.walk_ast(out.reborrow())?;
        out.push_sql(" AND ");
        self.1.walk_ast(out.reborrow())?;
        out.push_sql(")");
        Ok(())
    }
}
