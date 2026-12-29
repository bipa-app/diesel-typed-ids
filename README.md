# diesel-typed-ids

Row ids that only a Diesel read creates, with a SQL type per table. It works beside Diesel, which needs no patch.

An id type proves something: that a query read the row. `struct ContractId(i32)` proves nothing, because anyone who can edit its module can write a constructor, and because every `int4` column has the same SQL type, so any of them reads into any id. Here both are compile errors.

```rust
diesel_typed_ids::ids! { AuthorId, BookId }

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    books (id) {
        id -> sql::BookId,
        author_id -> sql::AuthorId,
        sequel_of -> Nullable<sql::BookId>,
    }
}
```

`BookId` is the id, `sql::BookId` the type of its columns. In the database they stay `int4`: no migration.

## What stops compiling

| Code | Why |
|---|---|
| `impl BookId { fn from_wire(…) }`, `impl From<i32> for BookId`, `Id(7, …)` | the type and its private field are in this crate |
| `diesel::select(7.into_sql::<Integer>())` read as a `BookId` | an `Integer` is no `sql::BookId` |
| `books::author_id` read as a `BookId`, or joined with `books::id` | the columns have different types |
| `books::id.eq(author)` | the same |
| `books::id.eq(7)` | a number has to say it is unread: `raw(7)` |

Each row is a case in [`refused/src/bin`](refused/src/bin). CI compiles them and checks that each stops on the error it names, on the lines it marks.

## Numbers from outside

A request field or a message payload is an `i32` until a query returns the id:

```rust
use diesel_typed_ids::{EqAnyRaw as _, raw};

let id: Option<BookId> = books::table
    .filter(books::id.eq(raw(request.book_id)))
    .select(books::id)
    .first(conn).await.optional()?;

books::table.filter(books::id.eq_any_raw(&request.book_ids))
```

`raw` can filter, but nothing selects it.

## What it does not stop

- Hand-written SQL: `sql::<sql::BookId>("7")` and `sql_query` with `QueryableByName` say what type they return, and Diesel believes them.
- `raw` as the value of an insert or an update. The foreign key checks the row there.
- Bytes written by hand: `BookId::from_sql(PgValue::new(…))`. Diesel keeps `PgValue::new` behind a feature, and `diesel-async` turns that feature on. No types can close this, because decoding is how an id is read; refuse `PgValue::new` in review or with a lint.

## Moving a schema over

A table's `id` and the columns that point to it change type together, because Diesel compares and joins only equal types. `typed-schema` finds those columns through the foreign keys and types them in the output of `diesel print-schema`:

```sh
diesel print-schema | DATABASE_URL=… typed-schema typed-ids.toml > src/schema.rs
```

```toml
# The `sql` module that `ids!` declares, as schema.rs names it.
types = "crate::ids::sql"

# The tables that moved, and their ids. The rest stay as Diesel wrote them.
[tables]
books = "BookId"

# Columns that hold a moved table's id by the word of this file, where the
# database has no key that says so.
[columns]
"loans.legacy_book" = "books"
```

It changes the ids' `Int4`s and nothing else. Diesel's own parser of `table!` and `view!` reads the file, so any layout will do, a hand-written one too.

It refuses what is unclear, and lists every refusal at once:

- a listed table, or a column that holds its id, which the schema doesn't have;
- a column that holds a typed id and isn't an `Int4`;
- an `id` that is also another table's id: one row, two names. If they are the same on purpose, as a view's is, say so in `[columns]`.

It reads `public`. For another schema of the database, add `namespace = "audit"` to the file.

The `integer-columns` feature lets an id also read and bind plain `Integer` columns, for one whose columns can't all move at once. While it is on, `select(7)` reads into an id again. Cargo turns a feature on for the whole build when any crate in it asks, so check with `cargo tree --edges features --invert diesel-typed-ids`.

## Tests

```sh
TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/postgres cargo test
```

They create temporary tables only.
