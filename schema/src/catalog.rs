//! What the database knows.

use crate::names::{Column, Namespace};
use anyhow::{Context as _, Result};

/// Each column of a foreign key and the one it points to, column by column. Of any type: a link
/// through a wider column is then refused by name, and not lost.
const FOREIGN_KEYS: &str = "\
    SELECT source.relname::text, from_column.attname::text, \
           target.relname::text, to_column.attname::text \
    FROM pg_constraint \
    JOIN pg_namespace namespace ON namespace.oid = pg_constraint.connamespace \
    JOIN pg_class source ON source.oid = pg_constraint.conrelid \
    JOIN pg_class target ON target.oid = pg_constraint.confrelid \
    CROSS JOIN LATERAL unnest(conkey, confkey) AS pair (from_key, to_key) \
    JOIN pg_attribute from_column \
      ON from_column.attrelid = source.oid AND from_column.attnum = pair.from_key \
    JOIN pg_attribute to_column \
      ON to_column.attrelid = target.oid AND to_column.attnum = pair.to_key \
    WHERE pg_constraint.contype = 'f' \
      AND namespace.nspname = $1 \
      AND target.relnamespace = namespace.oid \
    ORDER BY 1, 2, 3, 4";

/// The foreign keys between tables of the namespace, as pairs of columns.
pub fn foreign_keys(
    client: &mut impl postgres::GenericClient,
    namespace: &Namespace,
) -> Result<Vec<(Column, Column)>> {
    let column = |row: &postgres::Row, at: usize| Column {
        table: row.get::<_, String>(at).into(),
        name: row.get(at + 1),
    };
    let rows = client
        .query(FOREIGN_KEYS, &[&namespace.to_string()])
        .context("read the foreign keys")?;
    Ok(rows
        .iter()
        .map(|row| (column(row, 0), column(row, 2)))
        .collect())
}
