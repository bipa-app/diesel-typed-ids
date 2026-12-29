//! Gives the id columns of `diesel print-schema` the SQL types of `diesel_typed_ids::ids!`.
//!
//! A foreign key says which table's id a column holds, so the keys type a table's `id` and every
//! column that leads to it, at once: Diesel compares and joins only columns of one type.

use anyhow::{Context as _, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};

/// `typed-ids.toml`: the tables whose ids have moved.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The path of the `sql` module that `ids!` declares, as `schema.rs` names it.
    pub types: String,
    /// Each table that moved, and the name of its id in `ids!`.
    pub tables: BTreeMap<String, String>,
    /// Columns that hold a moved table's id without a foreign key: `"table.column" = "table"`.
    #[serde(default)]
    pub columns: BTreeMap<String, String>,
}

/// A column by its names in the database.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Column {
    /// Its table.
    pub table: String,
    /// Its name.
    pub name: String,
}

impl Column {
    /// The column `name` of `table`.
    #[must_use]
    pub fn new(table: &str, name: &str) -> Self {
        Self {
            table: table.to_owned(),
            name: name.to_owned(),
        }
    }
}

impl Config {
    /// The `[columns]`, each with the `id` it holds.
    fn unkeyed(&self) -> Result<Vec<(Column, Column)>> {
        self.columns
            .iter()
            .map(|(column, table)| {
                ensure!(
                    self.tables.contains_key(table),
                    "[columns] {column} names {table}, which [tables] does not list"
                );
                let (from, name) = column
                    .split_once('.')
                    .with_context(|| format!("[columns] {column} is not \"table.column\""))?;
                Ok((Column::new(from, name), Column::new(table, "id")))
            })
            .collect()
    }
}

impl std::fmt::Display for Column {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.table, self.name)
    }
}

/// The foreign keys within the namespace, column by column: which column points to which. Of any
/// type, so a link through a wider column is refused by name and not lost.
pub fn foreign_keys(
    client: &mut impl postgres::GenericClient,
    namespace: &str,
) -> Result<Vec<(Column, Column)>> {
    let rows = client.query(
        "SELECT source.relname::text, from_column.attname::text, \
                target.relname::text, to_column.attname::text \
         FROM pg_constraint \
         JOIN pg_namespace ON pg_namespace.oid = pg_constraint.connamespace \
         JOIN pg_class source ON source.oid = pg_constraint.conrelid \
         JOIN pg_class target ON target.oid = pg_constraint.confrelid \
         CROSS JOIN LATERAL unnest(conkey, confkey) AS pair (from_key, to_key) \
         JOIN pg_attribute from_column \
           ON from_column.attrelid = source.oid AND from_column.attnum = pair.from_key \
         JOIN pg_attribute to_column \
           ON to_column.attrelid = target.oid AND to_column.attnum = pair.to_key \
         WHERE pg_constraint.contype = 'f' AND pg_namespace.nspname = $1 \
           AND target.relnamespace = pg_namespace.oid \
         ORDER BY 1, 2, 3, 4",
        &[&namespace],
    )?;
    Ok(rows
        .iter()
        .map(|row| {
            (
                Column::new(row.get(0), row.get(1)),
                Column::new(row.get(2), row.get(3)),
            )
        })
        .collect())
}

/// The id each column holds, for the tables the config lists.
pub fn typed_columns(
    config: &Config,
    foreign_keys: &[(Column, Column)],
) -> Result<BTreeMap<Column, String>> {
    let mut links = BTreeMap::<Column, BTreeSet<Column>>::new();
    let mut link = |a: &Column, b: &Column| {
        links.entry(a.clone()).or_default().insert(b.clone());
        links.entry(b.clone()).or_default().insert(a.clone());
    };
    for (from, to) in foreign_keys {
        link(from, to);
    }
    for (column, id) in config.unkeyed()? {
        link(&column, &id);
    }

    let mut typed = BTreeMap::<Column, (String, String)>::new();
    for (table, id) in &config.tables {
        let mut found = BTreeSet::new();
        let mut next = vec![Column::new(table, "id")];
        while let Some(column) = next.pop() {
            if found.insert(column.clone()) {
                next.extend(links.get(&column).into_iter().flatten().cloned());
            }
        }
        for column in found {
            if let Some((_, other)) = typed.get(&column) {
                bail!("{column} holds the ids of both {other} and {table}: list one of them");
            }
            if column.name == "id" && column.table != *table {
                bail!("{column} holds an id of {table} and is an id itself: one row, two names");
            }
            typed.insert(column, (id.clone(), table.clone()));
        }
    }
    Ok(typed
        .into_iter()
        .map(|(column, (id, _))| (column, id))
        .collect())
}

/// Where a line of `print-schema` stands, by the indent of its `table!`.
enum Place {
    Outside,
    /// In a `table!` whose name has not come yet.
    Opened(usize),
    /// Among the columns of a table; `None` for one of another namespace.
    Columns(usize, Option<String>),
}

/// `generated`, the output of `diesel print-schema`, with those columns typed.
pub fn retype(
    config: &Config,
    generated: &str,
    typed: &BTreeMap<Column, String>,
) -> Result<String> {
    let mut out = String::with_capacity(generated.len());
    let (mut tables, mut seen) = (BTreeSet::new(), BTreeSet::new());
    let mut place = Place::Outside;
    let mut sql_name = None::<String>;
    for (number, line) in generated.split_inclusive('\n').enumerate() {
        let trimmed = line.trim_end();
        let text = trimmed.trim_start();
        let indent = trimmed.len() - text.len();
        if text.starts_with("#[") || text.starts_with("//") {
            if let Some(name) = text
                .strip_prefix("#[sql_name = \"")
                .and_then(|rest| rest.strip_suffix("\"]"))
            {
                sql_name = Some(name.to_owned());
            }
            out.push_str(line);
            continue;
        }
        let renamed = sql_name.take();
        match &place {
            Place::Outside if text.ends_with("table! {") => place = Place::Opened(indent),
            Place::Opened(start) if indent == start + 4 && text.ends_with(") {") => {
                let name = text.split([' ', '(']).next().unwrap_or(text);
                // Diesel writes another namespace's tables as `audit.books`, in a `pub mod audit`.
                let table = (*start == 0 && !name.contains('.'))
                    .then(|| renamed.unwrap_or_else(|| name.to_owned()));
                tables.extend(table.clone());
                place = Place::Columns(*start, table);
            }
            Place::Opened(start) if indent <= *start && !text.is_empty() => {
                bail!(
                    "line {}: a table! without a table this can read",
                    number + 1
                );
            }
            Place::Columns(start, _) if indent == *start && text == "}" => place = Place::Outside,
            Place::Columns(start, Some(table)) if indent == start + 8 => {
                let (name, rest) = text.split_once(" -> ").with_context(|| {
                    format!("line {}: no column of {table}: {text}", number + 1)
                })?;
                let column = Column::new(table, &renamed.unwrap_or_else(|| name.to_owned()));
                if let Some(id) = typed.get(&column) {
                    let path = format!("{}::{id}", config.types);
                    let retyped = match rest {
                        "Int4," => format!("{path},"),
                        "Nullable<Int4>," => format!("Nullable<{path}>,"),
                        other => bail!("{column} is {other} and not an Int4"),
                    };
                    out.push_str(&line.replacen(rest, &retyped, 1));
                    seen.insert(column);
                    continue;
                }
            }
            Place::Columns(_, Some(table)) if !text.is_empty() && trimmed != "    }" => {
                bail!("line {}: no column of {table}: {text}", number + 1);
            }
            _ => {}
        }
        out.push_str(line);
    }

    let listed = config.tables.keys().map(|table| Column::new(table, "id"));
    let unkeyed = config.unkeyed()?.into_iter().map(|(column, _)| column);
    // A table that `print-schema` was told to leave out is no fault; a column of one it wrote is.
    let linked = typed
        .keys()
        .filter(|column| tables.contains(&column.table))
        .cloned();
    for column in listed.chain(unkeyed).chain(linked) {
        ensure!(seen.contains(&column), "the schema has no column {column}");
    }
    Ok(out)
}
