//! The output of `diesel print-schema`.

use crate::{
    assignment::Assignment,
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
}

/// A column and where in the file its type stands.
#[derive(Debug)]
struct Declared {
    column: Column,
    /// Its name in Rust.
    ident: String,
    sql_type: Range<usize>,
    /// The type of its one value, inside its `Nullable`, unless it holds more than one.
    value: Option<Range<usize>>,
}

impl DeclaredTable {
    fn new(view: &ViewDecl, macro_: &syn::ItemMacro) -> Self {
        let table = Table::from(view.sql_name.clone());
        let columns = view.column_defs.iter();
        Self {
            ident: view.table_name.to_string(),
            end: macro_.span().byte_range().end,
            indent: macro_.span().start().column,
            columns: columns.map(|def| Declared::new(&table, def)).collect(),
            table,
        }
    }

    /// What `columns!` says of these columns: `books of author_id { id: owned, author_id }`.
    fn id_columns(&self, columns: &[&Declared], ids: &Assignment) -> String {
        let owner = ids.owner(&self.table);
        let owner = self.columns.iter().find(|at| Some(&at.column) == owner);
        let of = owner.map_or_else(String::new, |owner| format!(" of {}", owner.ident));
        let columns: Vec<_> = columns
            .iter()
            .map(|at| {
                let mark = if ids.is_owned(&at.column) {
                    ": owned"
                } else {
                    ""
                };
                format!("{}{mark}", at.ident)
            })
            .collect();
        format!("{}{of} {{ {} }}", self.ident, columns.join(", "))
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
            value: value(&def.tpe).map(|value| value.span().byte_range()),
        }
    }
}

/// The `Int8` of an `Int8` or a `Nullable<Int8>`, and nothing of an `Array<Int8>`.
fn value(sql_type: &syn::TypePath) -> Option<&syn::TypePath> {
    let last = sql_type.path.segments.last()?;
    match &last.arguments {
        syn::PathArguments::None => Some(sql_type),
        syn::PathArguments::AngleBracketed(inner) if last.ident == "Nullable" => {
            match inner.args.first()? {
                syn::GenericArgument::Type(syn::Type::Path(inner)) => value(inner),
                _ => None,
            }
        }
        _ => None,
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

    /// The schema with each assigned id around the type of its column, a `columns!` with these columns
    /// after their table, and nothing else changed.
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
                if let Some(value) = &declared.value {
                    out.push_str(&self.source[copied..value.start]);
                    out.push_str(&types.sql_type(id, &self.source[value.clone()]));
                    copied = value.end;
                    columns.push(declared);
                } else {
                    refusals.push(Refusal::NotOneValue {
                        column: declared.column.clone(),
                        is: self.source[declared.sql_type.clone()].to_owned(),
                    });
                }
            }
            if !columns.is_empty() {
                out.push_str(&self.source[copied..table.end]);
                out.push_str(&types.columns(&table.id_columns(&columns, ids), table.indent));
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
                let view = match name.as_deref() {
                    Some("table") => mac.parse_body::<TableDecl>()?.view,
                    Some("view") => mac.parse_body::<ViewDecl>()?,
                    _ => continue,
                };
                let within = view
                    .schema
                    .as_ref()
                    .map_or_else(|| module.clone(), namespace);
                found.push((within, DeclaredTable::new(&view, macro_)));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Links};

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
    }
}

pub mod audit {
    diesel::table! {
        audit.books (id) {
            id -> Int4,
        }
    }
    diesel::table! {
        books (id) { id -> Int4, }
    }
}

diesel::joinable!(books -> authors (author_id));
"#;

    const AFTER_BOOKS: &str = "\n\npub mod audit {";

    /// What follows the table `books` when these columns are ids.
    fn after_books(columns: &str) -> String {
        format!("\n\nids::sql::columns! {{\n    books {{ {columns} }}\n}}{AFTER_BOOKS}")
    }

    fn assignment(columns: &str) -> Assignment {
        let config: Config =
            format!("types = \"ids::sql\"\n[tables]\nbooks = \"BookId\"\n[columns]\n{columns}")
                .parse()
                .expect("a config");
        let links: Links = config.links().collect();
        Assignment::new(&config, &links).expect("ids")
    }

    fn with(source: &str, namespace: &str, columns: &str) -> Result<String, String> {
        Generated::parse(source, &namespace.to_owned().into())
            .map_err(|error| error.to_string())?
            .with(
                &assignment(columns),
                &"ids::sql".to_owned().try_into().expect("a path"),
            )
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
            with(SOURCE, "public", "\"books.type\" = \"books\""),
            Ok(expected)
        );
    }

    #[test]
    fn an_owner_goes_by_its_name_in_rust() {
        let out = with(SOURCE, "public", "[owners]\nbooks = \"type\"").expect("typed");
        assert!(out.contains(&after_books("id: owned").replace("books {", "books of type_ {")));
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
            with(&source, "public", ""),
            Ok(source
                .replacen("id -> Int4", "id -> ids::sql::BookId<Int4>", 1)
                .replace(AFTER_BOOKS, &after_books("id")))
        );
    }

    #[test]
    fn a_namespace_is_a_module_of_its_name() {
        let out = with(SOURCE, "audit", "").expect("typed");
        let (public, audit) = out.split_at(out.find("pub mod audit").expect("the module"));
        assert!(
            SOURCE.starts_with(public),
            "another namespace is left alone"
        );
        assert_eq!(audit.matches("id -> ids::sql::BookId<Int4>").count(), 2);
        let columns = "\n    }\n\n    ids::sql::columns! {\n        books { id }\n    }\n";
        assert_eq!(audit.matches(columns).count(), 2, "indented with its table");
    }

    #[test]
    fn a_view_and_any_layout_are_read() {
        let source = "view!{ latest_books{id->Uuidv7,\n\n title->Text} }\ntable!(books(id){id->diesel::sql_types::Uuid}); // the end";
        assert_eq!(
            with(source, "public", "\"latest_books.id\" = \"books\""),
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
                "public",
                "\"books.tags\" = \"books\"\n\"books.shelf\" = \"books\""
            ),
            Err("the schema has no column books.shelf\n\
                 books.tags is Array<Nullable<Int4>>, and an id is one value"
                .to_owned())
        );
    }

    #[test]
    fn what_diesel_cannot_read_is_refused_where_it_stands() {
        let error = |from: &str, to: &str| {
            assert!(SOURCE.contains(from));
            with(&SOURCE.replacen(from, to, 1), "public", "").expect_err("refused")
        };
        assert!(error("id -> Int4", "id: Int4").starts_with("line 13, column 11: "));
        assert!(error("books (id) {", "(id) {").starts_with("line 12, column 5: "));
    }
}
