//! The output of `diesel print-schema`.

use crate::{
    assignment::Assignment,
    links::Links,
    names::{Column, Namespace, SqlModule, Table},
    refusal::{Refusal, Refusals},
};
use anyhow::{Result, anyhow};
use diesel_table_macro_syntax::{ColumnDef, TableDecl, ViewDecl};
use std::{collections::BTreeSet, ops::Range};
use syn::spanned::Spanned as _;

/// A schema as `diesel print-schema` wrote it, with the place of each column's type.
#[derive(Debug)]
pub struct Generated<'a> {
    source: &'a str,
    /// In the order of the file.
    tables: Vec<DeclaredTable>,
}

/// A table or view, and where in the file it ends.
#[derive(Debug)]
struct DeclaredTable {
    table: Table,
    /// Its name in Rust.
    ident: String,
    end: usize,
    /// How far its first line is indented, for a schema in a module.
    indent: usize,
    columns: Vec<Declared>,
    /// The columns of its primary key, by their names in Rust. A view has none.
    primary_key: Vec<String>,
}

/// A column and where in the file its type stands.
#[derive(Debug)]
struct Declared {
    column: Column,
    /// Its name in Rust.
    ident: String,
    sql_type: Range<usize>,
    /// The type of its value, or of each in its `Array`, unless it holds them in another way.
    value: Option<Value>,
}

/// The type of a value: where it stands and, without its path, what it is called.
#[derive(Debug)]
struct Value {
    at: Range<usize>,
    name: String,
    /// Whether the column holds an `Array` of them.
    listed: bool,
}

/// A column that could name a table's rows: its `id`, or the one column of its primary key.
pub(crate) struct RowKey<'a> {
    pub(crate) column: &'a Column,
    /// Whether it is the whole primary key.
    pub(crate) is_primary: bool,
    /// Its type, as the schema has it.
    pub(crate) written: &'a str,
    /// What its type is called without its path, unless that is no type of one value.
    pub(crate) sql_type: Option<&'a str>,
}

impl DeclaredTable {
    fn new(view: &ViewDecl, primary_key: Vec<String>, macro_: &syn::ItemMacro) -> Self {
        let table = Table::from(view.sql_name.clone());
        let columns = view.column_defs.iter();
        Self {
            ident: view.table_name.to_string(),
            end: macro_.span().byte_range().end,
            indent: macro_.span().start().column,
            columns: columns.map(|def| Declared::new(&table, def)).collect(),
            table,
            primary_key,
        }
    }
}

impl Declared {
    fn new(table: &Table, def: &ColumnDef) -> Self {
        Self {
            column: Column {
                table: table.clone(),
                name: def.sql_name.clone(),
            },
            ident: def.column_name.to_string(),
            sql_type: def.tpe.span().byte_range(),
            value: Value::of(&def.tpe),
        }
    }
}

impl Value {
    /// The `Int8` of an `Int8`, a `Nullable<Int8>` or an `Array<Nullable<Int8>>`, and nothing of a
    /// `Range<Int8>` or a list of lists.
    fn of(sql_type: &syn::TypePath) -> Option<Self> {
        let last = sql_type.path.segments.last()?;
        let inner = match &last.arguments {
            syn::PathArguments::None => {
                return Some(Self {
                    at: sql_type.span().byte_range(),
                    name: last.ident.to_string(),
                    listed: false,
                });
            }
            syn::PathArguments::AngleBracketed(inner) => inner.args.first()?,
            syn::PathArguments::Parenthesized(_) => return None,
        };
        let syn::GenericArgument::Type(syn::Type::Path(inner)) = inner else {
            return None;
        };
        let value = Self::of(inner)?;
        match last.ident.to_string().as_str() {
            "Nullable" => Some(value),
            "Array" if !value.listed => Some(Self {
                listed: true,
                ..value
            }),
            _ => None,
        }
    }
}

impl<'a> Generated<'a> {
    /// Reads the tables and views of the namespace. Diesel writes another namespace than `public`
    /// as a module of its name, and those of other namespaces are left as they are.
    pub fn parse(source: &'a str, namespace: &Namespace) -> Result<Self> {
        let unreadable = |error: syn::Error| {
            let at = error.span().start();
            anyhow!("line {}, column {}: {error}", at.line, at.column + 1)
        };
        let file = syn::parse_file(source).map_err(unreadable)?;
        let mut declared = Vec::new();
        declarations(&file.items, &Namespace::default(), &mut declared).map_err(unreadable)?;

        let tables = declared
            .into_iter()
            .filter(|(within, _)| within == namespace)
            .map(|(_, table)| table)
            .collect();
        Ok(Self { source, tables })
    }

    /// What could name the rows of each table. A view is left out: it has no primary key.
    pub(crate) fn row_keys(&self) -> impl Iterator<Item = RowKey<'_>> {
        let tables = self.tables.iter().filter(|at| !at.primary_key.is_empty());
        tables.flat_map(|table| {
            table.columns.iter().filter_map(|at| {
                let is_primary = table.primary_key == [at.ident.as_str()];
                (is_primary || at.column.is_id()).then(|| RowKey {
                    column: &at.column,
                    is_primary,
                    written: &self.source[at.sql_type.clone()],
                    sql_type: at
                        .value
                        .as_ref()
                        .filter(|value| !value.listed)
                        .map(|value| value.name.as_str()),
                })
            })
        })
    }

    /// Whether the schema has the table: `print-schema` may be told to leave one out.
    pub(crate) fn has(&self, table: &Table) -> bool {
        self.tables.iter().any(|declared| declared.table == *table)
    }

    /// Whether the column is another table's id, by a foreign key or by the word of the config.
    pub(crate) fn follows(&self, column: &Column, links: &Links) -> bool {
        links.other_ids(column).iter().any(|id| self.has(&id.table))
    }

    /// The schema with each assigned id around the type of its column, a `columns!` with these columns
    /// after their table, and nothing else changed. A list of ids gets the type and no place in the
    /// `columns!`: it compares as Diesel's lists do.
    ///
    /// Whether that type can hold the id is for the compiler to say, which knows the id's key.
    pub fn with(&self, ids: &Assignment, types: &SqlModule) -> Result<String, Refusals> {
        let mut out = String::with_capacity(self.source.len());
        let mut refusals = self.missing(ids);
        let mut copied = 0;
        for table in &self.tables {
            let mut columns = Vec::new();
            for declared in &table.columns {
                let Some(id) = ids.get(&declared.column) else {
                    continue;
                };
                if let Some(Value { at, listed, .. }) = &declared.value {
                    out.push_str(&self.source[copied..at.start]);
                    out.push_str(&types.sql_type(id, &self.source[at.clone()]));
                    copied = at.end;
                    if !listed {
                        columns.push(declared.ident.as_str());
                    }
                } else {
                    refusals.push(Refusal::NotOneValue {
                        column: declared.column.clone(),
                        is: self.source[declared.sql_type.clone()].to_owned(),
                    });
                }
            }
            if !columns.is_empty() {
                out.push_str(&self.source[copied..table.end]);
                out.push_str(&types.columns(&table.ident, &columns, table.indent));
                copied = table.end;
            }
        }
        out.push_str(&self.source[copied..]);
        Refusals::unless_any(refusals, out)
    }

    /// Assigned columns that the schema lacks. That `print-schema` was told to leave out a whole
    /// table is no fault, unless the config names it.
    fn missing(&self, ids: &Assignment) -> Vec<Refusal> {
        let columns: BTreeSet<_> = self
            .tables
            .iter()
            .flat_map(|table| &table.columns)
            .map(|declared| &declared.column)
            .collect();
        let tables: BTreeSet<_> = columns.iter().map(|column| &column.table).collect();
        let linked = ids
            .columns()
            .filter(|column| tables.contains(&column.table));
        let expected: BTreeSet<_> = ids.required().chain(linked).collect();
        expected
            .difference(&columns)
            .map(|column| Refusal::Missing((*column).clone()))
            .collect()
    }
}

/// Every `table!` and `view!`, with the namespace it names or else stands in the module of.
fn declarations(
    items: &[syn::Item],
    module: &Namespace,
    found: &mut Vec<(Namespace, DeclaredTable)>,
) -> syn::Result<()> {
    let namespace = |ident: &syn::Ident| Namespace::from(ident.to_string());
    for item in items {
        match item {
            syn::Item::Mod(inner) => {
                if let Some((_, items)) = &inner.content {
                    declarations(items, &namespace(&inner.ident), found)?;
                }
            }
            syn::Item::Macro(macro_ @ syn::ItemMacro { mac, .. }) => {
                let name = mac.path.segments.last().map(|last| last.ident.to_string());
                let (view, primary_key) = match name.as_deref() {
                    Some("table") => {
                        let table = mac.parse_body::<TableDecl>()?;
                        let key = match table.primary_keys {
                            Some(key) => key.keys.iter().map(ToString::to_string).collect(),
                            // Diesel's default.
                            None => vec![Table::ID.to_owned()],
                        };
                        (table.view, key)
                    }
                    Some("view") => (mac.parse_body::<ViewDecl>()?, Vec::new()),
                    _ => continue,
                };
                let within = view
                    .schema
                    .as_ref()
                    .map_or_else(|| module.clone(), namespace);
                found.push((within, DeclaredTable::new(&view, primary_key, macro_)));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, OwnIds};

    const SOURCE: &str = r#"// @generated automatically by Diesel CLI.

pub mod sql_types {
    pub struct Colour;
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::Colour;

    /// Paper only.
    books (id) {
        id -> Int4,
        #[sql_name = "type"]
        type_ -> Nullable<Int4>,
        #[max_length = 20]
        title -> Varchar,
        tags -> Array<Nullable<Int4>>,
        shelves -> Range<Int4>,
        pages -> Array<Array<Int4>>,
        loans -> Nullable<Array<Int4>>,
    }
}

pub mod audit {
    diesel::table! {
        audit.books (id) {
            id -> Int4,
        }
    }
    diesel::table! {
        loans (id) { id -> Int4, }
    }
}

diesel::joinable!(books -> authors (author_id));
"#;

    const AFTER_BOOKS: &str = "\n\npub mod audit {";

    /// What follows the table `books` when these columns are ids.
    fn after_books(columns: &str) -> String {
        format!("\n\nids::sql::columns! {{\n    books {{ {columns} }}\n}}{AFTER_BOOKS}")
    }

    fn with(source: &str, config: &str) -> Result<String, String> {
        let config: Config = format!("types = \"ids::sql\"\n{config}")
            .parse()
            .expect("a config");
        let schema =
            Generated::parse(source, config.namespace()).map_err(|error| error.to_string())?;
        let links: Links = config.links().collect();
        let own = OwnIds::new(&config, &schema, &links).expect("ids");
        let ids = Assignment::new(&config, &schema, &own, &links).expect("ids");
        schema
            .with(&ids, config.types())
            .map_err(|refusals| refusals.to_string())
    }

    #[test]
    fn a_schema_without_ids_prints_as_it_was() {
        let generated = Generated::parse(SOURCE, &Namespace::default()).expect("a schema");
        let nothing = Assignment::default();
        let types = "ids::sql".to_owned().try_into().expect("a path");
        assert_eq!(generated.with(&nothing, &types), Ok(SOURCE.to_owned()));
    }

    #[test]
    fn the_ids_get_their_types_and_their_table_its_columns() {
        let expected = SOURCE
            .replacen("id -> Int4", "id -> ids::sql::BookId<Int4>", 1)
            .replacen("Nullable<Int4>", "Nullable<ids::sql::BookId<Int4>>", 1)
            .replace(AFTER_BOOKS, &after_books("id, type_"));
        assert_eq!(
            with(SOURCE, "[columns]\n\"books.type\" = \"books\""),
            Ok(expected)
        );
    }

    #[test]
    fn each_of_a_list_gets_the_type_and_the_list_no_comparison_of_an_id() {
        let expected = SOURCE
            .replacen("id -> Int4", "id -> ids::sql::BookId<Int4>", 1)
            .replace(
                "Array<Nullable<Int4>>",
                "Array<Nullable<ids::sql::BookId<Int4>>>",
            )
            .replace(
                "Nullable<Array<Int4>>",
                "Nullable<Array<ids::sql::BookId<Int4>>>",
            )
            .replace(AFTER_BOOKS, &after_books("id"));
        assert_eq!(
            with(
                SOURCE,
                "[columns]\n\"books.tags\" = \"books\"\n\"books.loans\" = \"books\""
            ),
            Ok(expected)
        );
    }

    #[test]
    fn a_place_counts_bytes_and_not_characters() {
        let source = SOURCE
            .replace("/// Paper only.", "/// Só em papel — 本 ✓")
            .replace(
                "id -> Int4,\n        #",
                "/* é */ id -> Int4, // número\n        #",
            );
        assert!(!source.is_ascii());
        assert_eq!(
            with(&source, ""),
            Ok(source
                .replacen("id -> Int4", "id -> ids::sql::BookId<Int4>", 1)
                .replace(AFTER_BOOKS, &after_books("id")))
        );
    }

    #[test]
    fn a_namespace_is_a_module_of_its_name() {
        let out = with(SOURCE, "namespace = \"audit\"").expect("typed");
        let (public, audit) = out.split_at(out.find("pub mod audit").expect("the module"));
        assert!(
            SOURCE.starts_with(public),
            "another namespace is left alone"
        );
        for (table, id) in [("books", "BookId"), ("loans", "LoanId")] {
            assert!(audit.contains(&format!("id -> ids::sql::{id}<Int4>")));
            let columns =
                format!("    }}\n\n    ids::sql::columns! {{\n        {table} {{ id }}\n    }}\n");
            assert!(audit.contains(&columns), "indented with its table");
        }
    }

    #[test]
    fn a_view_and_any_layout_are_read() {
        let source = "view!{ latest_books{id->Uuidv7,\n\n title->Text} }\ntable!(books(id){id->diesel::sql_types::Uuid}); // the end";
        assert_eq!(
            with(
                source,
                "[keys]\nUuid = \"UuidV7\"\n[columns]\n\"latest_books.id\" = \"books\""
            ),
            Ok(source
                .replace(
                    "diesel::sql_types::Uuid",
                    "ids::sql::BookId<diesel::sql_types::Uuid>"
                )
                .replace("Uuidv7", "ids::sql::BookId<Uuidv7>")
                .replace(
                    "Text} }",
                    "Text} }\n\nids::sql::columns! {\n    latest_books { id }\n}"
                )
                .replace("});", "});\n\nids::sql::columns! {\n    books { id }\n}"))
        );
    }

    #[test]
    fn every_column_that_cannot_be_typed_is_refused_at_once() {
        assert_eq!(
            with(
                SOURCE,
                "[columns]\n\"books.shelves\" = \"books\"\n\"books.pages\" = \"books\"\n\"books.shelf\" = \"books\""
            ),
            Err("the schema has no column books.shelf\n\
                 books.shelves is Range<Int4>, and a column holds one id or an Array of them\n\
                 books.pages is Array<Array<Int4>>, and a column holds one id or an Array of them"
                .to_owned())
        );
    }

    #[test]
    fn what_diesel_cannot_read_is_refused_where_it_stands() {
        let error = |from: &str, to: &str| {
            assert!(SOURCE.contains(from));
            with(&SOURCE.replacen(from, to, 1), "").expect_err("refused")
        };
        assert!(error("id -> Int4", "id: Int4").starts_with("line 13, column 11: "));
        assert!(error("books (id) {", "(id) {").starts_with("line 12, column 5: "));
    }
}
