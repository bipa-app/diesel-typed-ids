# diesel-typed-ids

Row ids that only a Diesel read creates, with a SQL type per table. It works beside Diesel, which needs no patch.

An id type proves something: that a query read the row. `struct ContractId(i32)` proves nothing, because anyone who can edit its module can write a constructor, and because every `int4` column has the same SQL type, so any of them reads into any id. Here both are compile errors.

```rust
use diesel_typed_ids::UuidV7;

diesel_typed_ids::ids! { AuthorId, BookId, EventId: i64, SessionId: UuidV7 }

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    books (id) {
        id -> sql::BookId<Int4>,
        author_id -> sql::AuthorId<Int4>,
        sequel_of -> Nullable<sql::BookId<Int4>>,
    }
}
sql::columns! { books { id, author_id, sequel_of } }
```

`BookId` is the id, and `sql::BookId<Int4>` the type of an `int4` column that holds one. The database keeps its types: no migration. `sql::columns!` lets the columns compare with plain keys. [`typed-schema`](#generating-it-all) writes all three.

## What an id can hold

| In `ids!` | In the database |
|---|---|
| `BookId` or `BookId: i32` | `int4` |
| `EventId: i64` | `int8` |
| `SessionId: UuidV7`, `UuidV4` or `uuid::Uuid`, with the feature `uuid` | `uuid` |

A `UuidV7` checks its version when it is made, read from the database or, with the feature `serde`, read from a request. An id itself never deserializes. A schema that disagrees with `ids!`, such as `sql::EventId<Int4>`, doesn't compile: *a column of the type `Integer` cannot hold an id of `EventId`*.

For a column of a domain, say what the domain is over:

```rust
impl diesel_typed_ids::ColumnType for schema::sql_types::Uuidv7 {
    type Base = diesel::sql_types::Uuid;
}
```

A project can bring a key type of its own by implementing `Key`.

## What stops compiling

| Code | Why |
|---|---|
| `impl BookId { fn from_wire(…) }`, `impl From<i32> for BookId`, `Id(7, …)` | the type and its private field are in this crate |
| `diesel::select(7.into_sql::<Integer>())` read as a `BookId` | an `Integer` is no `sql::BookId<Int4>` |
| `books::author_id` read as a `BookId`, or joined with `books::id` | the columns have different types |
| `books::id.eq(author)`, `books::table.find(author)` | the same |
| `diesel::select(7.into_sql::<sql::BookId<Int4>>())` | a key filters, and nothing selects it |
| `books::author_id.eq(7)` in `set` or `values` | a key filters, and writes nothing |
| `7.into_sql::<Int4>().cast::<sql::BookId<Int4>>()` | nothing casts to an id |
| `books::id.cast::<BigInt>()` | an id casts only to [text](#as-text) |
| `books::id.eq(total.fallible_cast::<Int4>())`, `total` a `BigInt` | of the casts, only that of a [text](#as-text) compares with an id |
| `books::id.eq(key.fallible_cast::<BigInt>())`, `key` a `Text` | the id holds an `Int4` |
| `books::author_id.eq(key.fallible_cast::<Int4>())` in `set` or `values` | such a comparison only filters, as one with a key does |
| `events::id.eq(7_i32)`, `sql::EventId<Int4>` | an `EventId` holds an `i64` |
| `books::author_id.gt(7)` | only a column called `id` orders by a key from outside; [`Compare::gt`](#keys-from-outside) does it for another |
| `min` and `max` of `sessions::id` | Postgres has them for UUIDs only from 18 on |

Each row is a case in [`refused/src/bin`](refused/src/bin). CI compiles them and checks that each stops on the error it names, on the lines it marks.

## Keys from outside

A request field or a message payload is a plain `i32`, `i64` or `UuidV7` until a query returns the id:

```rust
let id: Option<BookId> = books::table
    .filter(books::id.eq(request.book_id))
    .select(books::id)
    .first(conn).await.optional()?;

books::table.filter(books::id.eq_any(&request.book_ids))
```

A column of `sql::columns!` compares with a key in `eq`, `ne`, `eq_any` and `ne_all`, and its table's `find` takes one. The column called `id` does in `gt`, `ge`, `lt` and `le` as well. That goes by the name alone: another column doesn't, even when it is its table's primary key. To page by such a column from a number, call `diesel_typed_ids::Compare::gt(books::author_id, after)`, by that path: an import of `Compare` would clash with Diesel's own methods. The comparison is a filter and nothing else: a query can't select it, and `set` and `values` refuse it, because the row of another table is one to read first. Only a new row's own UUID can go in `values`.

A nullable column takes a key as well, and no `Option` of one: `= NULL` matches no row. With an id or an expression, these methods return exactly what Diesel's do. Anything but a column that `sql::columns!` lists keeps Diesel's comparisons, which refuse a plain key: `books::id.nullable()`, a field of an alias, and a query in a function with `#[auto_type]`.

## As text

An outbox or a log that names rows of several tables keeps their keys as text. To compare with one, cast the id:

```rust
outbox::table.filter(outbox::key.eq_any(books::table.select(books::id.cast::<Text>())))
```

Cast the id when the query looks for rows of the outbox, as above. Cast the text when it looks for books: Postgres then finds each by its primary key, where with the id cast it would read them all.

```rust
use diesel::{dsl::exists, sql_types::Int4};

outbox::table.filter(exists(
    books::table.filter(books::id.eq(outbox::key.fallible_cast::<Int4>())),
))
```

- Cast to the SQL type that the id holds: `Int4` for `sql::BookId<Int4>`, `Uuid` for a UUID. Diesel calls a cast that can fail `fallible_cast`. The columns take it in `eq` and `ne`, and `id` in `gt`, `ge`, `lt` and `le`. A nullable text goes through `assume_not_null()` first.
- **Every text that the query may read has to be such a key.** Postgres fails the query at one that isn't, and may cast a row before it checks another condition, such as the kind of the row. Whether the text names a book and not another table's row is for the query to say.
- The comparison only filters, as one with a [key from outside](#keys-from-outside) does.

Every key in the [first table](#what-an-id-can-hold) casts, and so does a key of your own if Diesel casts its SQL type. A nullable column casts to `Nullable<Text>`.

## What it does not stop

- Hand-written SQL: `sql::<sql::BookId<Int4>>("7")` and `sql_query` with `QueryableByName` say what type they return, and Diesel believes them.
- An id that becomes a number again. `books::id.eq(*author)` compares a book with an author's `i32`, and compiles as any other number does. The query then finds another book or none, and returns an id of that. Pass the id on, not its number.
- Bytes written by hand: `BookId::from_sql(PgValue::new(…))`. Diesel keeps `PgValue::new` behind a feature, and `diesel-async` turns that feature on. No types can close this, because decoding is how an id is read; refuse `PgValue::new` in review or with a lint.

## Generating it all

`typed-schema` writes the ids and their types from the output of `diesel print-schema`, so a new table needs nothing written by hand:

```sh
diesel print-schema | DATABASE_URL=… typed-schema typed-ids.toml src/ids.rs > schema.new
mv schema.new src/schema.rs
```

```sql
CREATE TABLE agent_memories (
    id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    replaced_by_id int REFERENCES agent_memories
);
```

```rust
// src/ids.rs
diesel_typed_ids::ids! {
    AgentMemoryId,
}

// src/schema.rs
diesel::table! {
    agent_memories (id) {
        id -> crate::ids::sql::AgentMemoryId<Int4>,
        replaced_by_id -> Nullable<crate::ids::sql::AgentMemoryId<Int4>>,
    }
}

crate::ids::sql::columns! {
    agent_memories { id, replaced_by_id }
}
```

- **Every table whose primary key is `id` has an id of its own**, called after the table: the singular of its name, and `Id`. An `int4` holds an `i32` and an `int8` an `i64`. A `bool` is no id, and is left alone: it keeps a table at one row.
- **Every column that a foreign key links to it holds that id too**, because Diesel compares and joins only equal types.
- **A table whose `id` is a foreign key to another table's `id` has that table's id**, and none of its own: it is one value. With `covers.id` a key to `books.id`, `covers::table.find(7)` reads a `BookId`.
- **A primary key made of foreign keys holds their ids.** A key of one column works as an `id` does, except that [no number orders it](#keys-from-outside). A key of several is found by their ids, `pins::table.find((note, author))`, and by numbers in a filter on each column.

The config says what the database doesn't. Only `types` is required:

```toml
# The `sql` module that `ids!` declares, as schema.rs names it.
types = "crate::ids::sql"

# The tables whose ids stay as Diesel wrote them, and with them every column that
# leads there, the `id` of another table too.
untyped = ["accounts"]

# The ids that are not called after their table. A name may wait here for a
# table in `untyped`.
[names]
oauth_clients = "OAuthClientId"

# What an id holds, for a type that doesn't say it: a domain, or `Uuid`, which
# has versions.
[keys]
Uuidv7 = "diesel_typed_ids::UuidV7"

# Columns that hold a table's id by the word of this file, where the database
# has no key that says so.
[columns]
"loans.legacy_book" = "books"
"shelves.book_ids" = "books" # An Array: each item is an id.
```

The tool puts the id around the type Diesel wrote, `Int8` to `sql::EventId<Int8>`, writes the table's `sql::columns!` after it, and changes nothing else in the schema. An `Array` of ids is not in the `sql::columns!`: it takes ids, and no keys from outside. Whether that type can hold the id is for the compiler to say. Diesel's own parser of `table!` and `view!` reads the file, so any layout will do, a hand-written one too.

It refuses what is unclear. Then it fails, prints no schema and leaves `ids.rs` as it was:

- a table or a column that the config names and the schema doesn't have, and a name in `[names]` for a table that gets no id of its own;
- a table in `untyped` whose `id` is another table's, once that one is typed: they change type together;
- a table with an `id` that isn't its primary key, or only a part of it, and one whose primary key could be an id but isn't called `id` and is no foreign key. It could be one if it is an integer, if `[keys]` has its type, or if it isn't text and another table points to it;
- an `id` of a type that has no key, such as `Text`;
- a table whose name makes no Rust name, and two tables whose ids get the same one;
- ids of two tables that hold the same value, because foreign keys join them through a third column: one row, two names. If they are the same on purpose, say in `[columns]` which is the other's;
- ids that are keys to each other in a circle, so that none comes first;
- a column that holds a typed id and more than one value, such as a `Range<Int4>`. An `Array` is no such column: each of its items gets the type of the id.

It reads `public`. For another schema of the database, add `namespace = "audit"` to the file.

### A schema that exists already

List all its tables in `untyped`, and take them off as the code follows. A table and the columns that point to it change type together. New tables are typed from their first day, and the list only gets shorter.

The `plain-columns` feature lets an id also read and bind columns of its key's plain type, for one whose columns can't all move at once. While it is on, `select(7)` reads into an id again. Cargo turns a feature on for the whole build when any crate in it asks, so check with `cargo tree --edges features --invert diesel-typed-ids`.

## Compile time

`cost` has six tables with four foreign keys each and five queries on each table, with three kinds of id. This is what rustc takes to check them, in millions of instructions, without generating code:

| Ids | `cargo check` | |
|---|---|---|
| plain numbers | 3,620 | |
| a newtype per table, written by hand | 3,780 | +4.4% |
| this library | 3,616 | −0.1% |

The tables cost less than plain ones, and less with each foreign key: a typed column takes keys from outside, and has none of the `+`, `-`, `*` and `/` that Diesel gives a number. The queries cost a little more, because rustc answers for each id what it answers once for `i32`.

CI fails if a typed id costs over 1% more than a number, or more than a newtype. To count on your machine, with valgrind:

```sh
cargo test --test compile_time -- --ignored --nocapture
```

## Tests

```sh
TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/postgres cargo test
```

They create temporary tables only.
