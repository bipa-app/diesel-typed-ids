//! Which tables have an id of their own, and the `ids!` that declares them.

use crate::{
    config::Config,
    generated::Generated,
    links::Links,
    names::{IdName, KeyType, Table},
    refusal::{Refusal, Refusals},
};
use std::collections::{BTreeMap, BTreeSet};

/// The id of each table that has one of its own: its primary key is `id` and no foreign key to another
/// table's, and the config doesn't leave it as it is.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OwnIds(BTreeMap<Table, OwnId>);

/// Types of a key that is a word of its own.
const TEXT: [&str; 4] = ["Text", "Varchar", "Bpchar", "Citext"];

#[derive(Debug, PartialEq, Eq)]
struct OwnId {
    name: IdName,
    key: KeyType,
}

impl OwnIds {
    /// Calls each id after its table, unless the config has a name for it.
    pub fn new(config: &Config, schema: &Generated<'_>, links: &Links) -> Result<Self, Refusals> {
        let mut refusals = Vec::new();
        let mut unclear = BTreeSet::new();
        let mut ids = BTreeMap::new();
        let mut called: BTreeMap<IdName, Table> = BTreeMap::new();
        for key in schema.row_keys() {
            let table = &key.column.table;
            // A `Bool` tells two rows apart: it is there to keep a table at one, and names nothing.
            let names_nothing = key.sql_type == Some("Bool");
            let done = names_nothing || config.is_untyped(table) || unclear.contains(table);
            if done || schema.follows(key.column, links) {
                continue;
            }
            let holds = key.sql_type.and_then(|sql_type| config.key(sql_type));
            // Of another name, a key is text, or a time that nothing points to, or it could be an id.
            let is_text = key
                .sql_type
                .is_some_and(|sql_type| TEXT.contains(&sql_type));
            let names_rows = holds.is_some() || (links.is_target(key.column) && !is_text);
            if !key.column.is_id() && !names_rows {
                continue;
            }
            let name = config.name(table).cloned().or_else(|| IdName::of(table));
            let id = match (holds, name) {
                _ if !key.column.is_id() => Err(Refusal::NotCalledId(key.column.clone())),
                _ if !key.is_primary => Err(Refusal::NotTheKey(table.clone())),
                (None, _) => Err(Refusal::NoKey {
                    id: key.column.clone(),
                    is: key.written.to_owned(),
                }),
                (_, None) => Err(Refusal::NoName(table.clone())),
                (Some(key), Some(name)) => Ok(OwnId { name, key }),
            };
            match id {
                Ok(id) => {
                    if let Some(other) = called.insert(id.name.clone(), table.clone()) {
                        refusals.push(Refusal::OneName {
                            id: id.name.clone(),
                            tables: [other, table.clone()],
                        });
                    }
                    ids.insert(table.clone(), id);
                }
                Err(refusal) => {
                    refusals.push(refusal);
                    unclear.insert(table);
                }
            }
        }
        let unknown = config.untyped().filter(|table| !schema.has(table));
        refusals.extend(unknown.cloned().map(Refusal::NoTable));

        let has_one = |table: &Table| ids.contains_key(table) || unclear.contains(table);
        // A name may wait for its table to move, if it then gets an id of its own.
        let waits = |table: &Table| config.is_untyped(table) && !schema.follows(&table.id(), links);
        let idle = config
            .named()
            .filter(|table| !has_one(table) && !waits(table));
        // Its `id` may be typed as another table's.
        let is_typed = |table: &Table| {
            let same = links.group(table.id());
            same.iter().any(|at| at.is_id() && has_one(&at.table))
        };
        let plain = config.linked().filter(|table| !is_typed(table));
        let without: BTreeSet<_> = idle.chain(plain).collect();
        refusals.extend(without.into_iter().cloned().map(Refusal::NoId));
        Refusals::unless_any(refusals, Self(ids))
    }

    /// Each table and what its id is called.
    pub fn iter(&self) -> impl Iterator<Item = (&Table, &IdName)> {
        self.0.iter().map(|(table, id)| (table, &id.name))
    }

    /// The file that declares the ids, in the order of their names.
    #[must_use]
    pub fn declaration(&self) -> String {
        let ids: BTreeMap<_, _> = self.0.values().map(|id| (&id.name, &id.key)).collect();
        let ids: String = ids
            .into_iter()
            .map(|(name, key)| {
                if key.is_default() {
                    format!("    {name},\n")
                } else {
                    format!("    {name}: {key},\n")
                }
            })
            .collect();
        let head = "// @generated automatically by typed-schema.\n";
        if ids.is_empty() {
            head.to_owned()
        } else {
            format!("{head}\ndiesel_typed_ids::ids! {{\n{ids}}}\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Namespace;

    const SOURCE: &str = "\
        diesel::table! { books (id) { id -> Int4, } }\
        diesel::table! { events (id) { id -> Int8, } }\
        diesel::table! { sessions (id) { id -> Uuidv7, } }\
        diesel::table! { loans (book_id, lent_at) { book_id -> Int4, lent_at -> Timestamptz, } }\
        diesel::table! { settings (id) { id -> Bool, } }\
        diesel::view! { latest_books { id -> Int4, } }";

    const KEYS: &str = "[keys]\nUuidv7 = \"diesel_typed_ids::UuidV7\"\n";

    fn own(config: &str, more: &str) -> Result<String, String> {
        let config: Config = format!("types = \"sql\"\n{config}")
            .parse()
            .expect("a config");
        let source = format!("{SOURCE}{more}");
        let schema = Generated::parse(&source, &Namespace::default()).expect("a schema");
        let links: Links = config.links().collect();
        match OwnIds::new(&config, &schema, &links) {
            Ok(ids) => Ok(ids.declaration()),
            Err(refusals) => Err(refusals.to_string()),
        }
    }

    fn declared(ids: &str) -> String {
        format!(
            "// @generated automatically by typed-schema.\n\ndiesel_typed_ids::ids! {{\n{ids}}}\n"
        )
    }

    #[test]
    fn a_table_keyed_by_its_id_has_one_and_it_is_called_after_the_table() {
        assert_eq!(
            own(KEYS, ""),
            Ok(declared(
                "    BookId,\n    EventId: i64,\n    SessionId: diesel_typed_ids::UuidV7,\n"
            ))
        );
    }

    #[test]
    fn the_config_leaves_a_table_or_gives_it_another_name() {
        assert_eq!(
            own(
                "untyped = [\"events\", \"sessions\"]\n\
                 [names]\nbooks = \"VolumeId\"\nevents = \"FactId\"",
                ""
            ),
            Ok(declared("    VolumeId,\n")),
            "a name may wait for its table to move"
        );
        assert_eq!(
            own(&format!("{KEYS}[columns]\n\"books.id\" = \"events\""), ""),
            Ok(declared(
                "    EventId: i64,\n    SessionId: diesel_typed_ids::UuidV7,\n"
            )),
            "a book has the id of its event"
        );
        let all = "untyped = [\"books\", \"events\", \"sessions\", \"loans\", \"settings\"]";
        assert_eq!(
            own(all, "").as_deref(),
            Ok("// @generated automatically by typed-schema.\n"),
            "a list of every table is one it takes"
        );
    }

    #[test]
    fn what_the_tool_cannot_tell_is_refused_at_once() {
        let more = "diesel::table! { book (id) { id -> Int4, } }\
                    diesel::table! { tags (id) { id -> Array<Int4>, } }\
                    diesel::table! { copies (id, book_id) { id -> Int4, book_id -> Int4, } }\
                    diesel::table! { members (code) { id -> Int4, code -> Int4, } }\
                    diesel::table! { #[sql_name = \"2fa_codes\"] codes (id) { id -> Int4, } }";
        let config = "untyped = [\"events\", \"shelves\"]\n[names]\nloans = \"LoanId\"\ncopies = \"CopyId\"\n\
                      [columns]\n\"books.set\" = \"settings\"";
        assert_eq!(
            own(config, more),
            Err([
                "sessions.id is Uuidv7: say in [keys] what an id of that type holds, or list sessions \
                 in `untyped`",
                "the ids of books and book are both BookId: give one another name in [names]",
                "tags.id is Array<Int4>: say in [keys] what an id of that type holds, or list tags in \
                 `untyped`",
                "copies has an id that is not its primary key: list copies in `untyped`",
                "members has an id that is not its primary key: list members in `untyped`",
                "2fa_codes makes no Rust name: give its id one in [names]",
                "`untyped` lists shelves, a table that the schema lacks",
                "the config names an id of loans, which has none of its own",
                "the config names an id of settings, which has none of its own",
            ]
            .join("\n"))
        );
    }

    #[test]
    fn a_table_with_another_tables_key_has_no_id_of_its_own() {
        let more = "diesel::table! { novels (id) { id -> Int4, } }\
                    diesel::table! { retired (book_id) { book_id -> Int4, } }\
                    diesel::table! { days (day) { day -> Date, } }\
                    diesel::table! { shelves (number) { id -> Int4, number -> Int4, } }";
        let columns = "[columns]\n\"novels.id\" = \"books\"\n\"retired.book_id\" = \"novels\"\n\
                       \"shelves.id\" = \"events\"\n";
        let ids = "    BookId,\n    EventId: i64,\n    SessionId: diesel_typed_ids::UuidV7,\n";
        assert_eq!(
            own(&format!("untyped = [\"shelves\"]\n{columns}{KEYS}"), more),
            Ok(declared(ids)),
            "a day names no row to other tables"
        );
        assert_eq!(
            own(&format!("{columns}{KEYS}"), more),
            Err(
                "shelves.number is a primary key that is not called id: list shelves in `untyped`"
                    .to_owned()
            )
        );
        for untyped in ["", "untyped = [\"novels\", \"shelves\"]\n"] {
            let config = format!(
                "{untyped}[columns]\n\"novels.id\" = \"books\"\n{KEYS}[names]\nnovels = \"NovelId\""
            );
            let refused = own(&config, more).expect_err("refused");
            let idle = "the config names an id of novels, which has none of its own";
            assert!(refused.lines().any(|line| line == idle), "{refused}");
        }
    }

    #[test]
    fn a_key_of_another_name_that_a_table_points_to_is_refused() {
        let more = "diesel::table! { accounts (reference) { reference -> Uuid, } }\
                    diesel::table! { crons (key) { key -> Text, } }";
        let links = |target: &str| -> Links {
            let key = "runs.key".parse().expect("a column");
            [(key, target.parse().expect("a column"))]
                .into_iter()
                .collect()
        };
        let config: Config = format!("types = \"sql\"\n{KEYS}")
            .parse()
            .expect("a config");
        let source = format!("{SOURCE}{more}");
        let schema = Generated::parse(&source, &Namespace::default()).expect("a schema");
        let refused = OwnIds::new(&config, &schema, &links("accounts.reference"));
        assert_eq!(
            refused.expect_err("refused").to_string(),
            "accounts.reference is a primary key that is not called id: list accounts in `untyped`"
        );
        assert!(
            OwnIds::new(&config, &schema, &links("crons.key")).is_ok(),
            "a word"
        );
        assert!(
            OwnIds::new(&config, &schema, &Links::default()).is_ok(),
            "nothing holds it"
        );
    }
}
