//! Which id each column holds.

use crate::{
    config::Config,
    generated::Generated,
    links::Links,
    names::{Column, IdName},
    own_ids::OwnIds,
    refusal::{Refusal, Refusals},
};
use std::collections::{BTreeMap, BTreeSet};

/// The id that each column holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Assignment {
    ids: BTreeMap<Column, IdName>,
    /// The columns that the config names, which the schema has to have.
    required: Vec<Column>,
}

impl Assignment {
    /// Gives a table's id to all the columns linked to it, another table's `id` too if that follows
    /// it.
    pub fn new(
        config: &Config,
        schema: &Generated<'_>,
        own: &OwnIds,
        links: &Links,
    ) -> Result<Self, Refusals> {
        let is_first =
            |id: &Column| id.is_id() && schema.has(&id.table) && !schema.follows(id, links);
        let mut ids = BTreeMap::new();
        let mut shared = BTreeSet::new();
        for (table, id) in own.iter() {
            let columns = links.group(table.id());
            let firsts: BTreeSet<_> = columns.iter().filter(|at| is_first(at)).cloned().collect();
            if firsts.len() > 1 {
                shared.insert(firsts);
            }
            ids.extend(columns.into_iter().map(|column| (column, id.clone())));
        }
        let mut circles = BTreeSet::new();
        for id in schema.row_keys().map(|key| key.column) {
            if !id.is_id() {
                continue;
            }
            let mut circle = links.other_ids(id);
            circle.retain(|to| schema.has(&to.table) && links.other_ids(to).contains(id));
            let leads_on = links.other_ids(id).iter().any(is_first);
            if !circle.is_empty() && !leads_on {
                circle.insert(id.clone());
                if !circle.iter().all(|id| config.is_untyped(&id.table)) {
                    circles.insert(circle);
                }
            }
        }
        let listed = config
            .untyped()
            .filter(|table| schema.follows(&table.id(), links));
        let listed = listed.filter_map(|table| {
            let id = ids.get(&table.id())?;
            Some(Refusal::StillListed(table.clone(), id.clone()))
        });
        let refusals = shared
            .into_iter()
            .map(Refusal::SharedId)
            .chain(circles.into_iter().map(Refusal::Circle))
            .chain(listed)
            .collect();
        let required = config.columns().cloned().collect();
        Refusals::unless_any(refusals, Self { ids, required })
    }

    /// The id the column holds, if it is typed.
    #[must_use]
    pub fn get(&self, column: &Column) -> Option<&IdName> {
        self.ids.get(column)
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

    const SOURCE: &str = "\
        diesel::table! { authors (id) { id -> Int4, } }\
        diesel::table! { books (id) { id -> Int4, author_id -> Int4, } }\
        diesel::table! { loans (book_id) { book_id -> Int4, } }\
        diesel::table! { novels (id) { id -> Int4, } }\
        diesel::table! { notes (id) { id -> Int4, } }";

    const LINKS: [(&str, &str); 3] = [
        ("books.author_id", "authors.id"),
        ("loans.book_id", "books.id"),
        ("returns.book_id", "loans.book_id"),
    ];

    fn assign(config: &str, links: &[(&str, &str)]) -> Result<Assignment, String> {
        let config: Config = format!("types = \"sql\"\n{config}")
            .parse()
            .expect("a config");
        let schema = Generated::parse(SOURCE, config.namespace()).expect("a schema");
        let links: Links = LINKS
            .iter()
            .chain(links)
            .map(|(a, b)| (a.parse().expect("a column"), b.parse().expect("a column")))
            .chain(config.links())
            .collect();
        let own = OwnIds::new(&config, &schema, &links).expect("ids");
        Assignment::new(&config, &schema, &own, &links).map_err(|refusals| refusals.to_string())
    }

    fn ids(assignment: &Assignment) -> Vec<String> {
        let columns = assignment.columns();
        columns
            .map(|column| format!("{column}: {}", assignment.get(column).expect("its id")))
            .collect()
    }

    #[test]
    fn a_table_gives_its_id_to_every_linked_column() {
        let assignment = assign("untyped = [\"novels\", \"notes\"]", &[]).expect("ids");
        assert_eq!(
            ids(&assignment),
            [
                "authors.id: AuthorId",
                "books.author_id: AuthorId",
                "books.id: BookId",
                "loans.book_id: BookId",
                "returns.book_id: BookId",
            ]
        );
    }

    #[test]
    fn an_untyped_table_and_the_columns_that_lead_to_it_stay() {
        let assignment = assign("untyped = [\"authors\", \"books\", \"notes\"]", &[]);
        assert_eq!(ids(&assignment.expect("ids")), ["novels.id: NovelId"]);
    }

    #[test]
    fn an_id_that_is_another_tables_id_takes_its_type() {
        let own = [
            "books.id: BookId",
            "loans.book_id: BookId",
            "novels.id: BookId",
            "prizes.novel_id: BookId",
            "returns.book_id: BookId",
        ];
        let says = "[columns]\n\"novels.id\" = \"books\"";
        for (config, key) in [
            ("", ("novels.id", "books.id")),
            ("", ("novels.id", "returns.book_id")),
            (says, ("novels.id", "novels.id")),
        ] {
            let config = format!("untyped = [\"authors\", \"notes\"]\n{config}");
            let assignment = assign(&config, &[key, ("prizes.novel_id", "novels.id")]);
            assert_eq!(ids(&assignment.expect("ids")), own, "{config} {key:?}");
        }
        let stay = |listed: &str| {
            let config = format!("untyped = [\"authors\", \"notes\", {listed}]");
            assign(&config, &[("novels.id", "books.id")])
        };
        for listed in ["\"books\"", "\"books\", \"novels\""] {
            assert_eq!(
                ids(&stay(listed).expect("ids")),
                [""; 0],
                "and stays as it is with that table"
            );
        }
        assert_eq!(
            stay("\"novels\""),
            Err("`untyped` lists novels, whose id is another table's and a BookId by now: take it off"
                .to_owned())
        );
    }

    #[test]
    fn an_id_that_only_its_own_rows_point_to_is_the_tables_own() {
        let links = [
            ("novels.id", "covers.novel_id"),
            ("covers.novel_id", "novels.id"),
        ];
        let config = "untyped = [\"authors\", \"books\", \"notes\"]";
        assert_eq!(
            ids(&assign(config, &links).expect("ids")),
            ["covers.novel_id: NovelId", "novels.id: NovelId"]
        );
    }

    #[test]
    fn ids_that_point_to_each_other_are_refused() {
        let links = [("novels.id", "notes.id"), ("notes.id", "novels.id")];
        let refused = "notes.id and novels.id point to each other, and none comes first: list all of \
                       them in `untyped`";
        for config in ["", "untyped = [\"novels\"]"] {
            assert_eq!(assign(config, &links), Err(refused.to_owned()));
        }
        let sale = [
            ("sales.item_id", "novels.id"),
            ("sales.item_id", "books.id"),
        ];
        assert_eq!(
            assign("", &[links, sale].concat()),
            Err(refused.to_owned()),
            "a book that is sold as one of them is no first of theirs"
        );
        let listed = assign("untyped = [\"notes\", \"novels\"]", &links).expect("ids");
        assert_eq!(listed.get(&"notes.id".parse().expect("a column")), None);
    }

    #[test]
    fn an_id_with_two_names_is_refused_once() {
        let links = [
            ("sales.item_id", "books.id"),
            ("sales.item_id", "novels.id"),
            ("prizes.id", "books.id"),
        ];
        let refused = "books.id and novels.id hold the same value, one row with 2 names: say in \
                       [columns] whose id it is, or list all of them in `untyped`";
        for config in ["", "untyped = [\"novels\"]"] {
            assert_eq!(
                assign(config, &links),
                Err(refused.to_owned()),
                "and prizes, which the schema leaves out, is no part of it"
            );
        }
        assert!(
            assign("[columns]\n\"novels.id\" = \"books\"", &links).is_ok(),
            "with one name"
        );
    }
}
