//! The names the tool passes around, each a type of its own.

use std::{fmt, str::FromStr};

/// Declares names that print as they were read.
macro_rules! names {
    ($($(#[$doc:meta])* $name:ident;)+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    )+};
}

names! {
    /// A table by its name in the database.
    Table;
    /// A schema of the database, such as `public`. The word schema is Diesel's here.
    Namespace;
    /// An id by its name in `ids!`.
    IdName;
    /// The path of the `sql` module that `ids!` declares, as `schema.rs` names it.
    SqlModule;
}

impl From<String> for Table {
    fn from(name: String) -> Self {
        Self(name)
    }
}

impl From<String> for Namespace {
    fn from(name: String) -> Self {
        Self(name)
    }
}

impl TryFrom<String> for IdName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        match syn::parse_str::<syn::Ident>(&name) {
            Ok(_) => Ok(Self(name)),
            Err(_) => Err(format!("{name:?} is not a Rust type's name")),
        }
    }
}

impl TryFrom<String> for SqlModule {
    type Error = String;

    fn try_from(path: String) -> Result<Self, String> {
        match syn::parse_str::<syn::Path>(&path) {
            Ok(_) => Ok(Self(path)),
            Err(_) => Err(format!("{path:?} is not a Rust path")),
        }
    }
}

impl Table {
    /// The name of the column that names a row.
    const ID: &str = "id";

    /// The table's `id`.
    #[must_use]
    pub fn id(&self) -> Column {
        Column {
            table: self.clone(),
            name: Self::ID.to_owned(),
        }
    }
}

impl Default for Namespace {
    fn default() -> Self {
        Self("public".to_owned())
    }
}

impl SqlModule {
    /// The SQL type of a column of the type `plain` that holds this id.
    pub(crate) fn sql_type(&self, id: &IdName, plain: &str) -> String {
        format!("{self}::{id}<{plain}>")
    }

    /// The `columns!` of a table, for after it.
    pub(crate) fn columns(&self, table: &str, columns: &[&str], indent: usize) -> String {
        let columns = columns.join(", ");
        let at = " ".repeat(indent);
        format!("\n\n{at}{self}::columns! {{\n{at}    {table} {{ {columns} }}\n{at}}}")
    }
}

/// A column by its names in the database.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Column {
    /// Its table.
    pub table: Table,
    /// Its name.
    pub name: String,
}

impl Column {
    /// Whether it is its table's `id`.
    #[must_use]
    pub fn is_id(&self) -> bool {
        self.name == Table::ID
    }
}

impl fmt::Display for Column {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.table, self.name)
    }
}

impl FromStr for Column {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.split('.').collect::<Vec<_>>()[..] {
            [table, name] if !table.is_empty() && !name.is_empty() => Ok(Self {
                table: table.to_owned().into(),
                name: name.to_owned(),
            }),
            _ => Err(format!("{text:?} is not \"table.column\"")),
        }
    }
}

impl TryFrom<String> for Column {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_becomes_rust_is_checked_when_it_is_read() {
        assert!(IdName::try_from("BookId".to_owned()).is_ok());
        assert_eq!(
            IdName::try_from("Book Id".to_owned()),
            Err("\"Book Id\" is not a Rust type's name".to_owned())
        );
        assert!(SqlModule::try_from("crate::ids::sql".to_owned()).is_ok());
        assert_eq!(
            SqlModule::try_from("crate::".to_owned()),
            Err("\"crate::\" is not a Rust path".to_owned())
        );
        for text in ["books", "books.", ".id", "audit.books.id"] {
            assert!(text.parse::<Column>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_column_reads_as_it_prints() {
        let column: Column = "books.author_id".parse().expect("a column");
        assert_eq!(column.to_string(), "books.author_id");
        assert!(!column.is_id());
        assert_eq!(column.table.id().to_string(), "books.id");
        assert!(column.table.id().is_id());
    }
}
