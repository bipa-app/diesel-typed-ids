//! The queries an id takes part in, against Postgres: `TEST_DATABASE_URL`, temporary tables only.
#![allow(missing_docs)] // of the table! here

use diesel::{
    dsl::{self, max},
    pg::Pg,
    prelude::*,
    result::QueryResult,
};
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection as _};
use diesel_typed_ids::UuidV7;
use refused::{
    AuthorId, BookId, DraftId, EventId, NoteId, SessionId, authors, books, drafts, events, notes,
    sessions, sql, stars,
};
use uuid::Uuid;

// Not in the crate of the ids, and of an owner whose own id has no type yet.
diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    bookmarks (id) {
        id -> Int4,
        note_id -> sql::NoteId<Int4>,
        reader -> Int4,
    }
}
sql::columns! { bookmarks of reader { note_id: owned } }

struct World {
    conn: AsyncPgConnection,
    author: AuthorId,
    first: BookId,
    second: BookId,
}

async fn book(
    conn: &mut AsyncPgConnection,
    author: AuthorId,
    sequel_of: Option<BookId>,
) -> QueryResult<BookId> {
    diesel::insert_into(books::table)
        .values((
            books::author_id.eq(author),
            books::sequel_of.eq(sequel_of),
            books::pages.eq(300),
        ))
        .returning(books::id)
        .get_result(conn)
        .await
}

/// An author with id 41 and two books, 7 and 8, the second the sequel of the first.
async fn world() -> World {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL names a Postgres");
    let mut conn = AsyncPgConnection::establish(&url).await.expect("connect");
    conn.batch_execute(
        "CREATE TEMP TABLE authors (id int GENERATED ALWAYS AS IDENTITY (START 41) PRIMARY KEY, \
         name text NOT NULL); \
         CREATE TEMP TABLE books (id int GENERATED ALWAYS AS IDENTITY (START 7) PRIMARY KEY, \
         author_id int NOT NULL REFERENCES authors, sequel_of int REFERENCES books, \
         pages int NOT NULL); \
         CREATE TEMP TABLE events (id bigint GENERATED ALWAYS AS IDENTITY (START 5000000000) \
         PRIMARY KEY, caused_by bigint REFERENCES events, book_id int NOT NULL REFERENCES books); \
         CREATE DOMAIN pg_temp.uuidv7 AS uuid CHECK (substring(VALUE::text, 15, 1) = '7'); \
         CREATE TEMP TABLE sessions (id pg_temp.uuidv7 PRIMARY KEY, \
         parent pg_temp.uuidv7 REFERENCES sessions);",
    )
    .await
    .expect("tables");
    let author = diesel::insert_into(authors::table)
        .values(authors::name.eq("Clarice"))
        .returning(authors::id)
        .get_result(&mut conn)
        .await
        .expect("author");
    let first = book(&mut conn, author, None).await.expect("first");
    let second = book(&mut conn, author, Some(first)).await.expect("second");
    World {
        conn,
        author,
        first,
        second,
    }
}

#[tokio::test]
async fn a_read_returns_ids_that_print_their_name() {
    let world = world().await;
    assert_eq!((*world.author, *world.first, *world.second), (41, 7, 8));
    assert_eq!(format!("{:?}", world.first), "BookId(7)");
    assert!(world.first < world.second);
}

#[tokio::test]
async fn a_number_filters_and_returns_the_id() {
    let mut world = world().await;
    let find = |id| books::table.filter(books::id.eq(id)).select(books::id);
    let found: Option<BookId> = find(7)
        .first(&mut world.conn)
        .await
        .optional()
        .expect("find");
    assert_eq!(found, Some(world.first));
    for missing in [0, -1, 9] {
        let found: Option<BookId> = find(missing)
            .first(&mut world.conn)
            .await
            .optional()
            .expect("find");
        assert_eq!(found, None);
    }
    let by_key: BookId = books::table
        .find(8)
        .select(books::id)
        .first(&mut world.conn)
        .await
        .expect("find by key");
    assert_eq!(by_key, world.second);
    let sequel: BookId = books::table
        .filter(books::sequel_of.eq(7))
        .select(books::id)
        .first(&mut world.conn)
        .await
        .expect("a nullable column");
    assert_eq!(sequel, world.second);
}

#[tokio::test]
async fn numbers_filter_a_column_as_one_array() {
    let mut world = world().await;
    for (numbers, expected) in [
        (&[7, 8, 9][..], vec![world.first, world.second]),
        (&[8], vec![world.second]),
        (&[], vec![]),
    ] {
        let found: Vec<BookId> = books::table
            .filter(books::id.eq_any(numbers))
            .order(books::id)
            .select(books::id)
            .load(&mut world.conn)
            .await
            .expect("numbers");
        assert_eq!(found, expected);
    }
    let sequels: Vec<BookId> = books::table
        .filter(books::sequel_of.eq_any(&[7, 8]))
        .select(books::id)
        .load(&mut world.conn)
        .await
        .expect("a nullable column");
    assert_eq!(sequels, [world.second]);
}

#[tokio::test]
async fn a_list_filter_is_an_operand_on_either_side() {
    use diesel::sql_types::Bool;

    let mut world = world().await;
    let found: Vec<BookId> = books::table
        .filter(books::id.eq_any(&[7]).eq(false))
        .filter(false.into_sql::<Bool>().eq(books::id.eq_any(&[7])))
        .filter(books::sequel_of.eq_any(&[7]).is_not_null())
        .select(books::id)
        .load(&mut world.conn)
        .await
        .expect("comparisons of comparisons");
    assert_eq!(found, [world.second]);
}

#[tokio::test]
async fn ids_filter_join_order_and_aggregate() {
    let mut world = world().await;
    let joined: Vec<(BookId, AuthorId, Option<BookId>)> = books::table
        .inner_join(authors::table)
        .filter(books::author_id.eq(world.author))
        .filter(books::id.eq_any(vec![world.first, world.second]))
        .order(books::id.desc())
        .select((books::id, authors::id, books::sequel_of))
        .load(&mut world.conn)
        .await
        .expect("join");
    assert_eq!(
        joined,
        [
            (world.second, world.author, Some(world.first)),
            (world.first, world.author, None),
        ]
    );
    let after: Vec<BookId> = books::table
        .filter(books::id.gt(world.first))
        .select(books::id)
        .load(&mut world.conn)
        .await
        .expect("keyset");
    assert_eq!(after, [world.second]);
    let newest: Option<BookId> = books::table
        .select(max(books::id))
        .first(&mut world.conn)
        .await
        .expect("max");
    assert_eq!(newest, Some(world.second));
    let originals = diesel::alias!(books as originals);
    let pairs: Vec<(BookId, Option<BookId>)> = books::table
        .left_join(originals.on(books::sequel_of.eq(originals.field(books::id).nullable())))
        .order(books::id)
        .select((books::id, originals.field(books::id).nullable()))
        .load(&mut world.conn)
        .await
        .expect("alias");
    assert_eq!(
        pairs,
        [(world.first, None), (world.second, Some(world.first))]
    );
}

#[tokio::test]
async fn an_update_by_number_returns_the_id() {
    let mut world = world().await;
    let updated: BookId = diesel::update(books::table.find(7))
        .set(books::pages.eq(301))
        .returning(books::id)
        .get_result(&mut world.conn)
        .await
        .expect("update");
    assert_eq!(updated, world.first);
}

#[tokio::test]
async fn every_comparison_takes_a_number() {
    let mut world = world().await;
    let (first, second) = (world.first, world.second);
    let mut found = async |only: books::BoxedQuery<'static, Pg>| {
        only.order(books::id)
            .select(books::id)
            .load::<BookId>(&mut world.conn)
            .await
            .expect("books")
    };
    let all = || books::table.into_boxed();
    assert_eq!(found(all().filter(books::id.gt(7))).await, [second]);
    assert_eq!(found(all().filter(books::id.ge(7))).await, [first, second]);
    assert_eq!(found(all().filter(books::id.lt(8))).await, [first]);
    assert_eq!(found(all().filter(books::id.le(8))).await, [first, second]);
    assert_eq!(found(all().filter(books::id.ne(7))).await, [second]);
    assert_eq!(found(all().filter(books::id.ne_all([7]))).await, [second]);
    assert_eq!(
        found(all().filter(books::id.ne_all::<[i32; 0], _>([]))).await,
        [first, second]
    );
    let borrowed = &7;
    assert_eq!(found(all().filter(books::id.eq(borrowed))).await, [first]);
    assert_eq!(
        found(books::table.find(borrowed).into_boxed()).await,
        [first]
    );
    let sum = [3, 4].into_iter().sum::<i32>();
    assert_eq!(
        found(all().filter(books::id.eq_any(7..=sum))).await,
        [first]
    );
}

/// Diesel's own types, so that `#[auto_type]` and every signature that names a query still fit.
#[tokio::test]
async fn a_comparison_with_an_id_is_diesels() {
    #[diesel::dsl::auto_type]
    fn by(author: AuthorId, book: BookId) -> _ {
        books::table
            .find(book)
            .filter(books::author_id.eq(author))
            .filter(books::id.eq_any(books::table.select(books::id)))
            .select(books::id)
    }
    fn named(book: BookId) -> dsl::Find<books::table, BookId> {
        books::table.find(book)
    }
    let mut world = world().await;
    let found: BookId = by(world.author, world.first)
        .first(&mut world.conn)
        .await
        .expect("the book");
    assert_eq!(found, world.first);
    let found: BookId = named(world.second)
        .select(books::id)
        .first(&mut world.conn)
        .await
        .expect("the book");
    assert_eq!(found, world.second);
}

#[tokio::test]
async fn a_comparison_is_a_plain_value_as_diesels_is() {
    fn plain(_: impl Copy + std::fmt::Debug + Send + Sync + 'static) {}
    plain(books::pages.eq(7));
    plain(books::id.eq(world().await.first));
    plain(books::id.eq(7));
    let list = books::id.eq_any([7]);
    assert_eq!(format!("{:?}", list.clone()), format!("{list:?}"));
}

struct Notes {
    conn: AsyncPgConnection,
    /// Whose `first` is.
    author: AuthorId,
    other: AuthorId,
    /// 90, and 91 is a reply to it by `other`.
    first: NoteId,
    reply: NoteId,
}

async fn notes() -> Notes {
    let World {
        mut conn, author, ..
    } = world().await;
    conn.batch_execute(
        "CREATE TEMP TABLE notes (id int GENERATED ALWAYS AS IDENTITY (START 90) PRIMARY KEY, \
         author_id int NOT NULL REFERENCES authors, reply_to int REFERENCES notes); \
         CREATE TEMP TABLE drafts (id uuid PRIMARY KEY, note_id int NOT NULL REFERENCES notes); \
         CREATE TEMP TABLE stars (note_id int PRIMARY KEY REFERENCES notes, count int NOT NULL); \
         CREATE TEMP TABLE bookmarks (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, \
         note_id int NOT NULL REFERENCES notes, reader int NOT NULL);",
    )
    .await
    .expect("tables");
    let other = diesel::insert_into(authors::table)
        .values(authors::name.eq("Machado"))
        .returning(authors::id)
        .get_result(&mut conn)
        .await
        .expect("another author");
    let first = diesel::insert_into(notes::table)
        .values(notes::author_id.eq(author))
        .returning(notes::id)
        .get_result(&mut conn)
        .await
        .expect("a note");
    let reply = diesel::insert_into(notes::table)
        .values((notes::author_id.eq(other), notes::reply_to.eq(first)))
        .returning(notes::id)
        .get_result(&mut conn)
        .await
        .expect("a reply");
    Notes {
        conn,
        author,
        other,
        first,
        reply,
    }
}

#[tokio::test]
async fn a_number_finds_a_row_of_its_owner_only() {
    let mut world = notes().await;
    let (author, other, first, reply) = (world.author, world.other, world.first, world.reply);
    assert_eq!((*first, *reply), (90, 91));
    let mut found = async |only: notes::BoxedQuery<'static, Pg>| {
        only.order(notes::id)
            .select(notes::id)
            .load::<NoteId>(&mut world.conn)
            .await
            .expect("notes")
    };
    let only = |filter| notes::table.filter(filter);
    assert_eq!(
        found(only(notes::id.eq(90).of(author)).into_boxed()).await,
        [first]
    );
    assert_eq!(
        found(only(notes::id.eq(90).of(other)).into_boxed()).await,
        []
    );
    assert_eq!(
        found(notes::table.find(90).of(author).into_boxed()).await,
        [first]
    );
    assert_eq!(
        found(notes::table.find(90).of(other).into_boxed()).await,
        []
    );
    let by_number = notes::table.filter(notes::id.eq(90).of(*author));
    assert_eq!(found(by_number.into_boxed()).await, [first]);
    let list = notes::table.filter(notes::id.eq_any([90, 91]).of(other));
    assert_eq!(found(list.into_boxed()).await, [reply]);
    let after = notes::table.filter(notes::id.gt(89).of(author));
    assert_eq!(found(after.into_boxed()).await, [first]);
    let either = notes::id.eq(90).of(other).or(notes::id.eq(91).of(other));
    assert_eq!(
        found(notes::table.filter(either).into_boxed()).await,
        [reply],
        "the owner belongs to its own key"
    );
    let replies = notes::table.filter(notes::reply_to.eq(90).of(other));
    assert_eq!(found(replies.into_boxed()).await, [reply]);
}

#[tokio::test]
async fn a_number_finds_anyones_row_if_the_query_says_so() {
    let mut world = notes().await;
    let found: NoteId = notes::table
        .filter(notes::id.eq(90).any_owner())
        .select(notes::id)
        .first(&mut world.conn)
        .await
        .expect("the note");
    assert_eq!(found, world.first);
    let moved: NoteId = diesel::update(notes::table.find(91).any_owner())
        .set(notes::author_id.eq(world.author))
        .returning(notes::id)
        .get_result(&mut world.conn)
        .await
        .expect("the reply");
    assert_eq!(moved, world.reply);
    let not_mine = diesel::update(notes::table.find(91).of(world.other))
        .set(notes::author_id.eq(world.other))
        .execute(&mut world.conn)
        .await;
    assert_eq!(not_mine, Ok(0));
    let not_theirs = diesel::delete(notes::table.find(91).of(world.other))
        .execute(&mut world.conn)
        .await;
    assert_eq!(not_theirs, Ok(0));
    let deleted: NoteId = diesel::delete(notes::table.find(91).of(world.author))
        .returning(notes::id)
        .get_result(&mut world.conn)
        .await
        .expect("the reply, which moved");
    assert_eq!(deleted, world.reply);
}

/// As Diesel has it: nobody asks whose row an id is, because a query returned it.
#[tokio::test]
async fn an_id_needs_no_owner() {
    #[dsl::auto_type]
    fn by(note: NoteId) -> _ {
        notes::table
            .find(note)
            .filter(notes::id.eq(note))
            .select(notes::id)
    }
    let mut world = notes().await;
    let found: NoteId = by(world.first)
        .first(&mut world.conn)
        .await
        .expect("the note");
    assert_eq!(found, world.first);
}

#[tokio::test]
async fn a_foreign_key_asks_for_the_owner_of_its_own_table() {
    let mut world = notes().await;
    diesel::insert_into(bookmarks::table)
        .values((bookmarks::note_id.eq(world.first), bookmarks::reader.eq(12)))
        .execute(&mut world.conn)
        .await
        .expect("a bookmark");
    diesel::insert_into(stars::table)
        .values((stars::note_id.eq(world.first), stars::count.eq(3)))
        .execute(&mut world.conn)
        .await
        .expect("stars");
    for (reader, expected) in [(12, Some(world.first)), (13, None)] {
        let found: Option<NoteId> = bookmarks::table
            .filter(bookmarks::note_id.eq(90).of(reader))
            .select(bookmarks::note_id)
            .first(&mut world.conn)
            .await
            .optional()
            .expect("bookmarks");
        assert_eq!(found, expected);
    }
    let count: i32 = stars::table
        .find(90)
        .any_owner()
        .select(stars::count)
        .first(&mut world.conn)
        .await
        .expect("stars");
    assert_eq!(count, 3);
}

#[tokio::test]
async fn a_new_row_takes_its_own_key_and_an_owner_that_is_read_first() {
    let mut world = notes().await;
    let key = UuidV7::try_from(Uuid::now_v7()).expect("a version 7");
    let draft: DraftId = diesel::insert_into(drafts::table)
        .values((drafts::id.eq(key), drafts::note_id.eq(world.first)))
        .returning(drafts::id)
        .get_result(&mut world.conn)
        .await
        .expect("a draft");
    let found: DraftId = drafts::table
        .find(key)
        .of(world.first)
        .select(drafts::id)
        .first(&mut world.conn)
        .await
        .expect("the draft");
    assert_eq!(found, draft);
}

/// A schema on its way: the tables of the ids are typed, and this one's columns are not yet.
#[cfg(feature = "plain-columns")]
#[tokio::test]
async fn an_id_still_reads_and_binds_a_plain_column() {
    diesel::table! {
        loans (id) {
            id -> Integer,
            book_id -> Integer,
            event_id -> Nullable<BigInt>,
            session_id -> Uuid,
        }
    }

    let mut world = world().await;
    let key = UuidV7::try_from(Uuid::now_v7()).expect("a version 7");
    let session: SessionId = diesel::insert_into(sessions::table)
        .values(sessions::id.eq(key))
        .returning(sessions::id)
        .get_result(&mut world.conn)
        .await
        .expect("session");
    world
        .conn
        .batch_execute(
            "CREATE TEMP TABLE loans (id int PRIMARY KEY, book_id int NOT NULL, \
             event_id bigint, session_id uuid NOT NULL)",
        )
        .await
        .expect("table");
    let lent: (BookId, Option<EventId>, SessionId) = diesel::insert_into(loans::table)
        .values((
            loans::id.eq(1),
            loans::book_id.eq(world.second),
            loans::event_id.eq(None::<EventId>),
            loans::session_id.eq(session),
        ))
        .returning((loans::book_id, loans::event_id, loans::session_id))
        .get_result(&mut world.conn)
        .await
        .expect("loan");
    assert_eq!(lent, (world.second, None, session));
}

#[tokio::test]
async fn a_bigint_id_reads_filters_joins_and_aggregates() {
    let mut world = world().await;
    let event = async |conn: &mut AsyncPgConnection, caused_by: Option<EventId>| {
        diesel::insert_into(events::table)
            .values((
                events::caused_by.eq(caused_by),
                events::book_id.eq(world.first),
            ))
            .returning(events::id)
            .get_result::<EventId>(conn)
            .await
            .expect("event")
    };
    let first = event(&mut world.conn, None).await;
    let second = event(&mut world.conn, Some(first)).await;
    assert_eq!(*first, 5_000_000_000_i64);
    assert_eq!(format!("{first:?}"), "EventId(5000000000)");

    let caused: Vec<(EventId, BookId)> = events::table
        .inner_join(books::table)
        .filter(events::caused_by.eq(5_000_000_000))
        .select((events::id, books::id))
        .load(&mut world.conn)
        .await
        .expect("a join by a number");
    assert_eq!(caused, [(second, world.first)]);
    let listed: Vec<EventId> = events::table
        .filter(events::id.eq_any(&[1, *second]))
        .select(events::id)
        .load(&mut world.conn)
        .await
        .expect("a list");
    assert_eq!(listed, [second]);
    let newest: Option<EventId> = events::table
        .select(max(events::id))
        .first(&mut world.conn)
        .await
        .expect("max");
    assert_eq!(newest, Some(second));
}

#[tokio::test]
async fn a_uuid_id_reads_and_filters_a_domain_column() {
    let mut world = world().await;
    let key = || UuidV7::try_from(Uuid::now_v7()).expect("a version 7");
    let session = async |conn: &mut AsyncPgConnection, key: UuidV7, parent: Option<SessionId>| {
        diesel::insert_into(sessions::table)
            .values((sessions::id.eq(key), sessions::parent.eq(parent)))
            .returning(sessions::id)
            .get_result::<SessionId>(conn)
            .await
            .expect("session")
    };
    let (one, two) = (key(), key());
    let first = session(&mut world.conn, one, None).await;
    let second = session(&mut world.conn, two, Some(first)).await;
    assert_eq!((*first, *second), (one, two));
    assert_eq!(format!("{first:?}"), format!("SessionId({one})"));

    let child: SessionId = sessions::table
        .filter(sessions::parent.eq(one))
        .select(sessions::id)
        .first(&mut world.conn)
        .await
        .expect("by a key");
    assert_eq!(child, second);
    let found: Vec<SessionId> = sessions::table
        .filter(sessions::id.eq_any(&[two, key()]))
        .select(sessions::id)
        .load(&mut world.conn)
        .await
        .expect("a list");
    assert_eq!(found, [second]);
    let both: Vec<SessionId> = sessions::table
        .filter(sessions::id.eq_any(vec![first, second]))
        .order(sessions::id)
        .select(sessions::id)
        .load(&mut world.conn)
        .await
        .expect("ids");
    assert_eq!(both, [first, second]);
}
