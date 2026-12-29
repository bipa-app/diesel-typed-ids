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
    columns: Vec<Declared>,
}

/// A column and where in the file its type stands.
#[derive(Debug)]
struct Declared {
    column: Column,
    sql_type: Range<usize>,
    /// The `Int4` of its type, if it has one.
    int4: Option<Range<usize>>,
}

impl Declared {
    fn new(table: &Table, def: &ColumnDef) -> Self {
        Self {
            column: Column {
                table: table.clone(),
                name: def.sql_name.clone(),
            },
            sql_type: def.tpe.span().byte_range(),
            int4: int4(&def.tpe).map(|int4| int4.span().byte_range()),
        }
    }
}

/// The `Int4` of an `Int4` or a `Nullable<Int4>`.
fn int4(sql_type: &syn::TypePath) -> Option<&syn::TypePath> {
    let last = sql_type.path.segments.last()?;
    match &last.arguments {
        syn::PathArguments::None if last.ident == "Int4" || last.ident == "Integer" => {
            Some(sql_type)
        }
        syn::PathArguments::AngleBracketed(inner) if last.ident == "Nullable" => {
            match inner.args.first()? {
                syn::GenericArgument::Type(syn::Type::Path(inner)) => int4(inner),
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

        let columns = declared
            .iter()
            .filter(|(within, _)| within == namespace)
            .flat_map(|(_, view)| {
                let table = Table::from(view.sql_name.clone());
                view.column_defs
                    .iter()
                    .map(move |def| Declared::new(&table, def))
            })
            .collect();
        Ok(Self { source, columns })
    }

    /// The schema with the assigned ids in the place of its `Int4`s, and nothing else changed.
    pub fn with(&self, ids: &Assignment, types: &SqlModule) -> Result<String, Refusals> {
        let mut out = String::with_capacity(self.source.len());
        let mut refusals = self.missing(ids);
        let mut copied = 0;
        for Declared {
            column,
            sql_type,
            int4,
        } in &self.columns
        {
            match (ids.get(column), int4) {
                (None, _) => {}
                (Some(id), Some(int4)) => {
                    out.push_str(&self.source[copied..int4.start]);
                    out.push_str(&types.sql_type(id));
                    copied = int4.end;
                }
                (Some(_), None) => refusals.push(Refusal::NotInt4 {
                    column: column.clone(),
                    is: self.source[sql_type.clone()].to_owned(),
                }),
            }
        }
        out.push_str(&self.source[copied..]);
        Refusals::unless_any(refusals, out)
    }

    /// Assigned columns that the schema lacks. That `print-schema` was told to leave out a whole
    /// table is no fault, unless the config names it.
    fn missing(&self, ids: &Assignment) -> Vec<Refusal> {
        let columns: BTreeSet<_> = self
            .columns
            .iter()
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
    found: &mut Vec<(Namespace, ViewDecl)>,
) -> syn::Result<()> {
    let namespace = |ident: &syn::Ident| Namespace::from(ident.to_string());
    for item in items {
        match item {
            syn::Item::Mod(inner) => {
                if let Some((_, items)) = &inner.content {
                    declarations(items, &namespace(&inner.ident), found)?;
                }
            }
            syn::Item::Macro(syn::ItemMacro { mac, .. }) => {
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
                found.push((within, view));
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
    fn only_the_types_of_the_ids_change() {
        let expected = SOURCE
            .replacen("id -> Int4", "id -> ids::sql::BookId", 1)
            .replacen("Nullable<Int4>", "Nullable<ids::sql::BookId>", 1);
        assert_eq!(
            with(SOURCE, "public", "\"books.type\" = \"books\""),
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
            with(&source, "public", ""),
            Ok(source.replacen("id -> Int4", "id -> ids::sql::BookId", 1))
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
        assert_eq!(audit.matches("id -> ids::sql::BookId").count(), 2);
    }

    #[test]
    fn a_view_and_any_layout_are_read() {
        let source = "view!{ latest_books{id->Integer,\n\n title->Text} }\ntable!{books(id){id->diesel::sql_types::Int4}}";
        assert_eq!(
            with(source, "public", "\"latest_books.id\" = \"books\""),
            Ok(source
                .replace("diesel::sql_types::Int4", "ids::sql::BookId")
                .replace("Integer", "ids::sql::BookId"))
        );
    }

    #[test]
    fn every_column_that_cannot_be_typed_is_refused_at_once() {
        assert_eq!(
            with(
                SOURCE,
                "public",
                "\"books.title\" = \"books\"\n\"books.tags\" = \"books\"\n\"books.shelf\" = \"books\""
            ),
            Err("the schema has no column books.shelf\n\
                 books.title is Varchar, and not an Int4\n\
                 books.tags is Array<Nullable<Int4>>, and not an Int4"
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
