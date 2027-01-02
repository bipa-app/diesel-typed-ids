//! Why a schema is not typed.

use crate::names::{Column, IdName, Table};
use std::{collections::BTreeSet, fmt};

/// One thing the tool will not guess at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// `untyped` lists a table that the schema lacks.
    NoTable(Table),
    /// `untyped` lists a table whose own `id` holds another table's typed id.
    StillListed(Table, IdName),
    /// `[names]` or `[columns]` names the id of a table that gets none.
    NoId(Table),
    /// The table has an `id` that is not its primary key, or not all of it.
    NotTheKey(Table),
    /// The table's primary key could be an id, and is not called that.
    NotCalledId(Column),
    /// Nothing says what an id of this type holds.
    NoKey {
        /// The table's id.
        id: Column,
        /// Its type, as the schema has it.
        is: String,
    },
    /// The table's name makes no Rust name.
    NoName(Table),
    /// Two tables' ids get one name.
    OneName {
        /// The name.
        id: IdName,
        /// The tables.
        tables: [Table; 2],
    },
    /// These ids of several tables hold the same value: one row with more than one name.
    SharedId(BTreeSet<Column>),
    /// These ids of several tables point to each other, so that none comes first.
    Circle(BTreeSet<Column>),
    /// The column holds a typed id, and its type `is` holds more than one value in another way than an
    /// `Array` does, or is no type.
    NotOneValue {
        /// The column.
        column: Column,
        /// Its type, as the schema has it.
        is: String,
    },
    /// The config or a foreign key names a column that the schema lacks.
    Missing(Column),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTable(table) => {
                write!(f, "`untyped` lists {table}, a table that the schema lacks")
            }
            Self::StillListed(table, id) => write!(
                f,
                "`untyped` lists {table}, whose id is another table's and a {id} by now: take it off"
            ),
            Self::NoId(table) => {
                write!(
                    f,
                    "the config names an id of {table}, which has none of its own"
                )
            }
            Self::NotTheKey(table) => write!(
                f,
                "{table} has an id that is not its primary key: list {table} in `untyped`"
            ),
            Self::NotCalledId(key) => write!(
                f,
                "{key} is a primary key that is not called id: list {} in `untyped`",
                key.table
            ),
            Self::NoKey { id, is } => write!(
                f,
                "{id} is {is}: say in [keys] what an id of that type holds, or list {} in `untyped`",
                id.table
            ),
            Self::NoName(table) => {
                write!(f, "{table} makes no Rust name: give its id one in [names]")
            }
            Self::OneName { id, tables: [a, b] } => write!(
                f,
                "the ids of {a} and {b} are both {id}: give one another name in [names]"
            ),
            Self::SharedId(ids) => write!(
                f,
                "{} hold the same value, one row with {} names: say in [columns] whose id it is, or \
                 list all of them in `untyped`",
                all(ids),
                ids.len()
            ),
            Self::Circle(ids) => write!(
                f,
                "{} point to each other, and none comes first: list all of them in `untyped`",
                all(ids)
            ),
            Self::NotOneValue { column, is } => {
                write!(
                    f,
                    "{column} is {is}, and an id is one value or one of an Array"
                )
            }
            Self::Missing(column) => write!(f, "the schema has no column {column}"),
        }
    }
}

fn all(columns: &BTreeSet<Column>) -> String {
    let columns: Vec<_> = columns.iter().map(ToString::to_string).collect();
    columns.join(" and ")
}

/// All the refusals of one step, so that one run shows them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusals(Vec<Refusal>);

impl Refusals {
    /// `value`, unless something was refused.
    pub(crate) fn unless_any<T>(refusals: Vec<Refusal>, value: T) -> Result<T, Self> {
        if refusals.is_empty() {
            Ok(value)
        } else {
            Err(Self(refusals))
        }
    }

    /// The refusals, of which there is at least one.
    #[must_use]
    pub fn all(&self) -> &[Refusal] {
        &self.0
    }
}

impl fmt::Display for Refusals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, refusal) in self.0.iter().enumerate() {
            let line = if index == 0 { "" } else { "\n" };
            write!(f, "{line}{refusal}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Refusals {}
