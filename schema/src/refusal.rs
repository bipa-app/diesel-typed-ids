//! Why a schema is not typed.

use crate::names::{Column, Table};
use std::fmt;

/// One thing the tool will not guess at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// `id`, a table's own id, holds the same value as `of`'s id: one row with two names.
    SharedId {
        /// The other table's id.
        id: Column,
        /// The table the config lists.
        of: Table,
    },
    /// The column holds a typed id, and its type `is` holds more than one value, or is no type.
    NotOneValue {
        /// The column.
        column: Column,
        /// Its type, as the schema has it.
        is: String,
    },
    /// `[owners]` lists the table, and no key from outside would ask for the owner: its own id and the
    /// ids it points to belong to nobody.
    NothingOwned(Table),
    /// The config or a foreign key names a column that the schema lacks.
    Missing(Column),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SharedId { id, of } => {
                write!(
                    f,
                    "{id} holds an id of {of} and is an id itself: one row, two names"
                )
            }
            Self::NotOneValue { column, is } => {
                write!(f, "{column} is {is}, and an id is one value")
            }
            Self::NothingOwned(table) => write!(
                f,
                "[owners] lists {table}, which holds no typed id of a table with an owner"
            ),
            Self::Missing(column) => write!(f, "the schema has no column {column}"),
        }
    }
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
