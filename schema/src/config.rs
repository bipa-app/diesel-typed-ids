//! `typed-ids.toml`.

use crate::names::{Column, IdName, Namespace, SqlModule, Table};
use std::{collections::BTreeMap, str::FromStr};

/// Which tables' ids have a SQL type of their own. One that exists is consistent.
#[derive(Debug, serde::Deserialize)]
#[serde(try_from = "File")]
pub struct Config(File);

/// The file as it is written.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// The `sql` module that `ids!` declares, as `schema.rs` names it.
    types: SqlModule,
    #[serde(default)]
    namespace: Namespace,
    /// Each table that moved, and its id.
    tables: BTreeMap<Table, IdName>,
    /// Columns that hold a moved table's id by the word of this file: the database has no key that
    /// says so, or the column is an `id` itself.
    #[serde(default)]
    columns: BTreeMap<Column, Table>,
    /// For each table whose rows belong to someone, its column that says to whom.
    #[serde(default)]
    owners: BTreeMap<Table, String>,
}

impl TryFrom<File> for Config {
    type Error = String;

    fn try_from(file: File) -> Result<Self, String> {
        for (column, table) in &file.columns {
            if !file.tables.contains_key(table) {
                return Err(format!(
                    "[columns] {column} names {table}, which [tables] does not list"
                ));
            }
            if column.is_id() && file.tables.contains_key(&column.table) {
                return Err(format!(
                    "[columns] {column} is the id of a table that [tables] lists"
                ));
            }
        }
        if let Some(owned) = file.owners.iter().find(|(_, column)| *column == Table::ID) {
            return Err(format!("[owners] {} names the row's own id", owned.0));
        }
        Ok(Self(file))
    }
}

impl FromStr for Config {
    type Err = toml::de::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        toml::from_str(text)
    }
}

impl Config {
    /// Where the ids' SQL types are.
    #[must_use]
    pub fn types(&self) -> &SqlModule {
        &self.0.types
    }

    /// The schema of the database whose tables move, `public` if the file names none.
    #[must_use]
    pub fn namespace(&self) -> &Namespace {
        &self.0.namespace
    }

    /// The tables that moved, each with its id.
    pub fn tables(&self) -> impl Iterator<Item = (&Table, &IdName)> {
        self.0.tables.iter()
    }

    /// Whether `[columns]` says that the column holds the table's id.
    pub(crate) fn says(&self, column: &Column, table: &Table) -> bool {
        self.0.columns.get(column) == Some(table)
    }

    /// The column that says whose a row of the table is, for each table that `[owners]` lists.
    pub fn owners(&self) -> impl Iterator<Item = Column> {
        self.0.owners.iter().map(|(table, name)| Column {
            table: table.clone(),
            name: name.clone(),
        })
    }

    /// Whether `[owners]` lists the table.
    pub(crate) fn is_owned(&self, table: &Table) -> bool {
        self.0.owners.contains_key(table)
    }

    /// The links that `[columns]` adds to the foreign keys.
    pub fn links(&self) -> impl Iterator<Item = (Column, Column)> {
        self.0
            .columns
            .iter()
            .map(|(column, table)| (column.clone(), table.id()))
    }

    /// The columns the file names, which the schema has to have.
    pub(crate) fn named_columns(&self) -> impl Iterator<Item = Column> {
        self.0
            .tables
            .keys()
            .map(Table::id)
            .chain(self.0.columns.keys().cloned())
            .chain(self.owners())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        text.parse::<Config>().expect_err("refused").to_string()
    }

    #[test]
    fn a_file_names_tables_and_columns() {
        let config: Config = "types = \"crate::ids::sql\"\n[tables]\nbooks = \"BookId\"\n\
                              [columns]\n\"loans.legacy\" = \"books\"\n[owners]\nloans = \"member\""
            .parse()
            .expect("a config");
        assert_eq!(config.namespace(), &Namespace::default());
        let named: Vec<_> = config.named_columns().map(|c| c.to_string()).collect();
        assert_eq!(named, ["books.id", "loans.legacy", "loans.member"]);
        let links: Vec<_> = config.links().map(|(a, b)| format!("{a} = {b}")).collect();
        assert_eq!(links, ["loans.legacy = books.id"]);
    }

    #[test]
    fn an_inconsistent_file_is_no_config() {
        let head = "types = \"ids::sql\"\n";
        assert!(
            error(&format!(
                "{head}[tables]\n[columns]\n\"loans.legacy\" = \"books\""
            ))
            .contains("loans.legacy names books, which [tables] does not list")
        );
        assert!(
            error(&format!("{head}[tables]\nbooks = \"Book Id\""))
                .contains("not a Rust type's name")
        );
        assert!(
            error(&format!("{head}[tables]\n[columns]\nlegacy = \"books\""))
                .contains("not \"table.column\"")
        );
        assert!(
            error(&format!(
                "{head}[tables]\nbooks = \"BookId\"\nnovels = \"NovelId\"\n\
                 [columns]\n\"novels.id\" = \"books\""
            ))
            .contains("novels.id is the id of a table that [tables] lists")
        );
        assert!(
            error(&format!("{head}[tables]\n[owners]\nbooks = \"id\""))
                .contains("[owners] books names the row's own id")
        );
        assert!(error(&format!("{head}table = {{}}")).contains("unknown field"));
    }
}
