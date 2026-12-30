//! `typed-ids.toml`.

use crate::names::{Column, IdName, KeyType, Namespace, SqlModule, Table};
use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};

/// What the database doesn't say about its ids. One that exists is consistent.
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
    /// The tables whose ids stay as Diesel wrote them.
    #[serde(default)]
    untyped: BTreeSet<Table>,
    /// The ids that are not called after their table.
    #[serde(default)]
    names: BTreeMap<Table, IdName>,
    /// What an id holds, for each SQL type that doesn't say it: a domain's, or `Uuid`.
    #[serde(default)]
    keys: BTreeMap<String, KeyType>,
    /// Columns that hold a table's id by the word of this file: the database has no key that says so,
    /// or the column is an `id` itself.
    #[serde(default)]
    columns: BTreeMap<Column, Table>,
}

impl TryFrom<File> for Config {
    type Error = String;

    fn try_from(file: File) -> Result<Self, String> {
        for (column, table) in &file.columns {
            if file.untyped.contains(table) {
                return Err(format!(
                    "[columns] {column} names {table}, which `untyped` lists"
                ));
            }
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

    /// The schema of the database that is typed, `public` if the file names none.
    #[must_use]
    pub fn namespace(&self) -> &Namespace {
        &self.0.namespace
    }

    /// Whether the table's id stays as Diesel wrote it.
    pub(crate) fn is_untyped(&self, table: &Table) -> bool {
        self.0.untyped.contains(table)
    }

    /// The id's name, for a table that it is not called after.
    pub(crate) fn name(&self, table: &Table) -> Option<&IdName> {
        self.0.names.get(table)
    }

    /// What an id holds whose column has this SQL type, if that is known.
    pub(crate) fn key(&self, sql_type: &str) -> Option<KeyType> {
        let named = self.0.keys.get(sql_type).cloned();
        named.or_else(|| KeyType::of(sql_type))
    }

    /// The tables that stay as Diesel wrote them, which the schema has to have.
    pub(crate) fn untyped(&self) -> impl Iterator<Item = &Table> {
        self.0.untyped.iter()
    }

    /// The tables whose ids `[names]` names.
    pub(crate) fn named(&self) -> impl Iterator<Item = &Table> {
        self.0.names.keys()
    }

    /// The tables whose ids `[columns]` gives to a column.
    pub(crate) fn linked(&self) -> impl Iterator<Item = &Table> {
        self.0.columns.values()
    }

    /// The columns that the file names, which the schema has to have.
    pub(crate) fn columns(&self) -> impl Iterator<Item = &Column> {
        self.0.columns.keys()
    }

    /// The links that `[columns]` adds to the foreign keys.
    pub fn links(&self) -> impl Iterator<Item = (Column, Column)> {
        let columns = self.0.columns.iter();
        columns.map(|(column, table)| (column.clone(), table.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        format!("types = \"ids::sql\"\n{text}")
            .parse::<Config>()
            .expect_err("refused")
            .to_string()
    }

    #[test]
    fn a_file_says_what_the_database_does_not() {
        let config: Config = "types = \"crate::ids::sql\"\n\
                              untyped = [\"books\"]\n[names]\nloans = \"LendingId\"\n\
                              [keys]\nUuidv7 = \"diesel_typed_ids::UuidV7\"\n\
                              [columns]\n\"fines.legacy\" = \"loans\""
            .parse()
            .expect("a config");
        assert_eq!(config.namespace(), &Namespace::default());
        let [books, loans]: [Table; 2] = ["books", "loans"].map(|name| name.to_owned().into());
        assert!(config.is_untyped(&books) && !config.is_untyped(&loans));
        assert_eq!(
            config.name(&loans).expect("a name").to_string(),
            "LendingId"
        );
        let key = |sql_type: &str| config.key(sql_type).map(|key| key.to_string());
        assert_eq!(key("Uuidv7").as_deref(), Some("diesel_typed_ids::UuidV7"));
        assert_eq!(key("Int8").as_deref(), Some("i64"));
        assert_eq!(key("Uuid"), None, "it does not say which version");
        let links: Vec<_> = config.links().map(|(a, b)| format!("{a} = {b}")).collect();
        assert_eq!(links, ["fines.legacy = loans.id"]);
    }

    #[test]
    fn an_inconsistent_file_is_no_config() {
        for (text, expected) in [
            (
                "untyped = [\"books\"]\n[columns]\n\"loans.legacy\" = \"books\"",
                "loans.legacy names books, which `untyped` lists",
            ),
            ("[names]\nbooks = \"Book Id\"", "not a Rust type's name"),
            ("[keys]\nUuid = \"uuid::\"", "not a Rust type"),
            ("[columns]\nlegacy = \"books\"", "not \"table.column\""),
            ("owners = [\"user_id\"]", "unknown field"),
            ("[tables]\nbooks = \"BookId\"", "unknown field"),
        ] {
            let error = error(text);
            assert!(error.contains(expected), "{error}");
        }
    }
}
