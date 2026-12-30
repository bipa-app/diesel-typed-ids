//! Which id each column holds.

use crate::{
    config::Config,
    links::Links,
    names::{Column, IdName, Table},
    refusal::{Refusal, Refusals},
};
use std::collections::{BTreeMap, BTreeSet};

/// The id that each column holds, for the tables the config lists.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Assignment {
    ids: BTreeMap<Column, IdName>,
    /// The columns whose ids are of a table with an owner.
    owned: BTreeSet<Column>,
    /// For each table with an owner, the column that says who it is.
    owners: BTreeMap<Table, Column>,
    /// The columns that the config names, which the schema has to have.
    required: Vec<Column>,
}

impl Assignment {
    /// Gives a listed table's id to all the columns linked to it. An `id` of another table is one of
    /// them only if the config says so.
    pub fn new(config: &Config, links: &Links) -> Result<Self, Refusals> {
        let mut ids = BTreeMap::new();
        let mut owned = BTreeSet::new();
        let mut refusals = Vec::new();
        for (table, id) in config.tables() {
            for column in links.group(table.id()) {
                let own = column.table == *table;
                if column.is_id() && !own && !config.says(&column, table) {
                    refusals.push(Refusal::SharedId {
                        id: column,
                        of: table.clone(),
                    });
                } else {
                    if config.is_owned(table) {
                        owned.insert(column.clone());
                    }
                    ids.insert(column, id.clone());
                }
            }
        }
        let owners: BTreeMap<_, _> = config
            .owners()
            .map(|owner| (owner.table.clone(), owner))
            .collect();
        let asking: BTreeSet<_> = owned.iter().map(|column| &column.table).collect();
        let idle = owners.keys().filter(|table| !asking.contains(table));
        refusals.extend(idle.cloned().map(Refusal::NothingOwned));
        let assignment = Self {
            ids,
            owned,
            owners,
            required: config.named_columns().collect(),
        };
        Refusals::unless_any(refusals, assignment)
    }

    /// The id the column holds, if it is typed.
    #[must_use]
    pub fn get(&self, column: &Column) -> Option<&IdName> {
        self.ids.get(column)
    }

    /// Whether the column holds ids of a table with an owner.
    #[must_use]
    pub fn is_owned(&self, column: &Column) -> bool {
        self.owned.contains(column)
    }

    /// The column that says whose a row of the table is, if they belong to someone.
    #[must_use]
    pub fn owner(&self, table: &Table) -> Option<&Column> {
        self.owners.get(table)
    }

    /// The columns that hold a typed id.
    pub fn columns(&self) -> impl Iterator<Item = &Column> {
        self.ids.keys()
    }

    /// The columns that the schema has to have, because the config names them.
    pub fn required(&self) -> impl Iterator<Item = &Column> {
        self.required.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assign(tables: &str, links: &[(&str, &str)]) -> Result<Vec<String>, Vec<String>> {
        let config: Config = format!("types = \"sql\"\n[tables]\n{tables}")
            .parse()
            .expect("a config");
        let links: Links = links
            .iter()
            .map(|(a, b)| (a.parse().expect("a column"), b.parse().expect("a column")))
            .chain(config.links())
            .collect();
        match Assignment::new(&config, &links) {
            Ok(ids) => Ok(ids
                .columns()
                .map(|column| format!("{column}: {}", ids.get(column).expect("its id")))
                .collect()),
            Err(refusals) => Err(refusals.all().iter().map(ToString::to_string).collect()),
        }
    }

    #[test]
    fn a_table_gives_its_id_to_every_linked_column() {
        assert_eq!(
            assign(
                "books = \"BookId\"\nauthors = \"AuthorId\"",
                &[
                    ("books.author_id", "authors.id"),
                    ("loans.book_id", "books.id"),
                    ("returns.book_id", "loans.book_id"),
                    ("shelves.room_id", "rooms.id"),
                ],
            ),
            Ok([
                "authors.id: AuthorId",
                "books.author_id: AuthorId",
                "books.id: BookId",
                "loans.book_id: BookId",
                "returns.book_id: BookId",
            ]
            .map(str::to_owned)
            .to_vec())
        );
    }

    #[test]
    fn the_config_may_say_that_another_id_is_the_same() {
        assert_eq!(
            assign(
                "books = \"BookId\"\n[columns]\n\"novels.id\" = \"books\"",
                &[("novels.id", "books.id"), ("prizes.novel_id", "novels.id")],
            ),
            Ok([
                "books.id: BookId",
                "novels.id: BookId",
                "prizes.novel_id: BookId"
            ]
            .map(str::to_owned)
            .to_vec())
        );
    }

    #[test]
    fn every_id_with_two_names_is_refused_at_once() {
        assert_eq!(
            assign(
                "books = \"BookId\"\nrooms = \"RoomId\"",
                &[("novels.id", "books.id"), ("rooms.id", "places.id")],
            ),
            Err([
                "novels.id holds an id of books and is an id itself: one row, two names",
                "places.id holds an id of rooms and is an id itself: one row, two names",
            ]
            .map(str::to_owned)
            .to_vec())
        );
    }
}
