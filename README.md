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

`BookId` is the id, and `sql::BookId<Int4>` the type of an `int4` column that holds one. The database keeps its types: no migration. `sql::columns!` lets the columns compare with plain keys. [`typed-schema`](#moving-a-schema-over) writes both.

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
| `notes::id.eq(7)`, where a note [belongs to someone](#rows-that-belong-to-someone) | it does not say whose |
| `events::id.eq(7_i32)`, `sql::EventId<Int4>` | an `EventId` holds an `i64` |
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

A column of `sql::columns!` compares with a key in `eq`, `ne`, `gt`, `ge`, `lt`, `le`, `eq_any` and `ne_all`, and its table's `find` takes one. The comparison is a filter and nothing else: a query can't select it, and `set` and `values` refuse it, because the row of another table is one to read first. Only a new row's own UUID can go in `values`.

A nullable column takes a key as well, and no `Option` of one: `= NULL` matches no row. With an id or an expression, these methods return exactly what Diesel's do. Anything but a column that `sql::columns!` lists keeps Diesel's comparisons, which refuse a plain key: `books::id.nullable()`, a field of an alias, and a query in a function with `#[auto_type]`.

## Rows that belong to someone

A key from a request can be anyone's. For a table whose rows have an owner, a query that has only a key has to say whose row it wants:

```rust
sql::columns! { notes of author_id { id: owned, author_id } }

notes::table.filter(notes::id.eq(7).of(author))      // id = 7 AND author_id = 41
notes::table.find(7).of(author)                      // the same
notes::table.filter(notes::id.eq(7).any_owner())     // id = 7, said on purpose
notes::table.filter(notes::id.eq(7))                 // error: a key of `notes::id` does not say whose row it is
notes::table.filter(notes::id.eq(note))              // an id: a query returned it, so nobody asks
```

- **Every comparison asks**, `eq_any` and `gt` as well as `eq`, and so does a foreign key that holds the id, `bookmarks { note_id: owned }`.
- **`of` uses the owner of the table that the column is in**, `bookmarks of reader { note_id: owned }`. A table that names none has only `any_owner`.
- **The owner is an id or a key.** If it is itself a row that belongs to someone, as in `drafts of note_id { id: owned, note_id: owned }`, a key of it would leave the same question open, so `of` takes only its id.
- **A new row says it in its own columns**, so `values((sessions::id.eq(key), sessions::user_id.eq(user)))` needs neither.

`typed-schema` writes the `of` and each `owned` from the tables' owners in its config. By hand, mark every column that holds the id: one that is not marked takes a key without asking.

## What it does not stop

- Hand-written SQL: `sql::<sql::BookId<Int4>>("7")` and `sql_query` with `QueryableByName` say what type they return, and Diesel believes them.
- `any_owner()` where the row is someone's. It is there to be searched for and read in review.
- A UUID in `values` for a primary key that is also a foreign key. It passes for the new row's own key, and it is another row's.
- An id that becomes a number again. `books::id.eq(*author)` compares a book with an author's `i32`, and compiles as any other number does. The query then finds another book or none, and returns an id of that. Pass the id on, not its number.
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

# Whose a row is, for the tables whose rows belong to someone.
[owners]
notes = "author_id"
```

It puts the id around the type Diesel wrote, `Int8` to `sql::EventId<Int8>`, writes the table's `sql::columns!` after it, and changes nothing else. Whether that type can hold the id is for the compiler to say. Diesel's own parser of `table!` and `view!` reads the file, so any layout will do, a hand-written one too.

It refuses what is unclear, and lists every refusal at once:

- a listed table, or a column that holds its id, which the schema doesn't have;
- a column that holds a typed id and more than one value, such as an `Array<Int4>`;
- an `id` that is also another table's id: one row, two names. If they are the same on purpose, as a view's is, say so in `[columns]`;
- an owner of a table that holds no id of an owned table: nothing would ask for it.

It reads `public`. For another schema of the database, add `namespace = "audit"` to the file.

The `plain-columns` feature lets an id also read and bind columns of its key's plain type, for one whose columns can't all move at once. While it is on, `select(7)` reads into an id again. Cargo turns a feature on for the whole build when any crate in it asks, so check with `cargo tree --edges features --invert diesel-typed-ids`.

## Tests

```sh
TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/postgres cargo test
```

They create temporary tables only.
