//! Gives the id columns of `diesel print-schema` the SQL types of `diesel_typed_ids::ids!`, and writes
//! the `columns!` that lets them compare with keys from outside.
//!
//! A foreign key says that two columns hold the same value. So a table's `id` and every column
//! linked to it hold the same id, and they change type together: Diesel compares and joins only
//! columns of one type.
//!
//! ```text
//! foreign keys, [columns] ──> Links ─┐
//!                                    ├─> Assignment ─┐
//! [tables] ──────────────────────────┘               ├─> the schema, typed
//! print-schema ──────────────────────> Generated ────┘
//! ```

mod assignment;
mod catalog;
mod config;
mod generated;
mod links;
mod names;
mod refusal;

pub use assignment::Assignment;
pub use catalog::foreign_keys;
pub use config::Config;
pub use generated::Generated;
pub use links::Links;
pub use names::{Column, IdName, Namespace, SqlModule, Table};
pub use refusal::{Refusal, Refusals};

/// `print_schema`, the output of `diesel print-schema`, with the ids of the config's tables typed.
///
/// `foreign_keys` pairs each column with the one it points to.
pub fn typed_schema(
    config: &Config,
    foreign_keys: impl IntoIterator<Item = (Column, Column)>,
    print_schema: &str,
) -> anyhow::Result<String> {
    let links: Links = foreign_keys.into_iter().chain(config.links()).collect();
    let ids = Assignment::new(config, &links)?;
    let generated = Generated::parse(print_schema, config.namespace())?;
    Ok(generated.with(&ids, config.types())?)
}
