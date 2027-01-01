//! Gives the id columns of `diesel print-schema` the SQL types of `diesel_typed_ids::ids!`, and writes
//! the `columns!` that lets them compare with keys from outside.
//!
//! A foreign key says that two columns hold the same value. So a table's `id` and every column
//! linked to it hold the same id, and they change type together: Diesel compares and joins only
//! columns of one type.
//!
//! ```text
//! foreign keys, [columns] ──> Links ──┬────────────┐
//! print-schema ──> Generated ─────────┤            ├─> Assignment ──> schema.rs
//!                                     ├─> OwnIds ──┘
//! untyped, [names], [keys] ───────────┘      └───────────────────> ids.rs
//! ```

mod assignment;
mod catalog;
mod config;
mod generated;
mod links;
mod names;
mod own_ids;
mod refusal;
mod singular;

pub use assignment::Assignment;
pub use catalog::foreign_keys;
pub use config::Config;
pub use generated::Generated;
pub use links::Links;
pub use names::{Column, IdName, KeyType, Namespace, SqlModule, Table};
pub use own_ids::OwnIds;
pub use refusal::{Refusal, Refusals};

/// The two files that the tool writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The output of `diesel print-schema` with the ids' types in it.
    pub schema: String,
    /// The `ids!` that declares them.
    pub ids: String,
}

/// Types the ids of `print_schema`, the output of `diesel print-schema`.
///
/// `foreign_keys` pairs each column with the one it points to.
pub fn typed_schema(
    config: &Config,
    foreign_keys: impl IntoIterator<Item = (Column, Column)>,
    print_schema: &str,
) -> anyhow::Result<Typed> {
    let schema = Generated::parse(print_schema, config.namespace())?;
    let links: Links = foreign_keys.into_iter().chain(config.links()).collect();
    let own = OwnIds::new(config, &schema, &links)?;
    let ids = Assignment::new(config, &schema, &own, &links)?;
    Ok(Typed {
        schema: schema.with(&ids, config.types())?,
        ids: own.declaration(),
    })
}
