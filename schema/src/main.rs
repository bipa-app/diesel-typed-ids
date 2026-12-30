//! `diesel print-schema | typed-schema typed-ids.toml ids.rs > schema.rs`, with `DATABASE_URL` naming
//! the database the schema came from.

use anyhow::{Context as _, Result, bail};
use std::io::{Read as _, Write as _};
use typed_schema::{Config, foreign_keys, typed_schema};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(config), Some(ids), None) = (args.next(), args.next(), args.next()) else {
        bail!("usage: diesel print-schema | typed-schema typed-ids.toml ids.rs > schema.rs");
    };
    let text = std::fs::read_to_string(&config).with_context(|| format!("read {config}"))?;
    let config: Config = text.parse().with_context(|| format!("parse {config}"))?;
    let mut print_schema = String::new();
    std::io::stdin().read_to_string(&mut print_schema)?;

    let url = std::env::var("DATABASE_URL").context("DATABASE_URL names the schema's database")?;
    let mut client = postgres::Client::connect(&url, postgres::NoTls).context("connect")?;
    let keys = foreign_keys(&mut client, config.namespace())?;
    let typed = typed_schema(&config, keys, &print_schema)?;
    std::fs::write(&ids, typed.ids).with_context(|| format!("write {ids}"))?;
    std::io::stdout().write_all(typed.schema.as_bytes())?;
    Ok(())
}
