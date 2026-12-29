//! `diesel print-schema | typed-schema typed-ids.toml > schema.rs`, with `DATABASE_URL` naming the
//! database the schema came from.

use anyhow::{Context as _, Result, bail};
use std::io::{Read as _, Write as _};
use typed_schema::{Config, foreign_keys, retype, typed_columns};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        bail!("usage: diesel print-schema | typed-schema typed-ids.toml > schema.rs");
    };
    let config = std::fs::read_to_string(&path).with_context(|| format!("read {path}"))?;
    let config: Config = toml::from_str(&config).with_context(|| format!("parse {path}"))?;
    let mut generated = String::new();
    std::io::stdin().read_to_string(&mut generated)?;

    let url = std::env::var("DATABASE_URL").context("DATABASE_URL names the schema's database")?;
    let mut client = postgres::Client::connect(&url, postgres::NoTls).context("connect")?;
    let keys = foreign_keys(&mut client, "public")?;
    let schema = retype(&config, &generated, &typed_columns(&config, &keys)?)?;
    std::io::stdout().write_all(schema.as_bytes())?;
    Ok(())
}
