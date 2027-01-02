//! The queries an id takes part in, against Postgres: `TEST_DATABASE_URL`, temporary tables only.

use diesel::{
    dsl::{self, max},
    pg::Pg,
    prelude::*,
    result::QueryResult,
};
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection as _};
use diesel_typed_ids::UuidV7;
use refused::{
    AuthorId, BookId, EventId, SessionId, ShelfId, authors, books, covers, events, pins, sessions,
    shelves,
};
use uuid::Uuid;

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
async fn an_id_casts_to_the_text_of_its_key() {
    use diesel::sql_types::{Nullable, Text};

    let mut world = world().await;
    let texts: Vec<(String, Option<String>)> = books::table
        .filter(
            "8".into_sql::<Text>()
                .eq_any(books::table.select(books::id.cast::<Text>())),
        )
        .filter(books::id.cast::<Text>().eq("8"))
        .select((
            books::id.cast::<Text>(),
            books::sequel_of.cast::<Nullable<Text>>(),
        ))
        .load(&mut world.conn)
        .await
        .expect("a number's text");
    assert_eq!(texts, [("8".to_owned(), Some("7".to_owned()))]);

    let event: String = diesel::insert_into(events::table)
        .values(events::book_id.eq(world.first))
        .returning(events::id.cast::<Text>())
        .get_result(&mut world.conn)
        .await
        .expect("a bigint's text");
    assert_eq!(event, "5000000000");

    let session = UuidV7::try_from(Uuid::now_v7()).expect("version 7");
    let text: String = diesel::insert_into(sessions::table)
        .values(sessions::id.eq(session))
        .returning(sessions::id.cast::<Text>())
        .get_result(&mut world.conn)
        .await
        .expect("a UUID's text");
    assert_eq!(text, session.to_string());
}

#[tokio::test]
async fn an_id_compares_with_a_text_cast_to_its_key() {
    use diesel::sql_types::{self, Int4, Int8, Text};

    let mut world = world().await;
    // The authors as an outbox: each one's name is the key of a book.
    let named = || {
        authors::table
            .filter(dsl::exists(
                books::table.filter(books::id.eq(authors::name.fallible_cast::<Int4>())),
            ))
            .select(authors::id)
    };
    let unnamed = named()
        .load::<AuthorId>(&mut world.conn)
        .await
        .expect_err("Clarice is no number");
    assert!(unnamed.to_string().contains("invalid input syntax"));

    diesel::update(authors::table.find(world.author))
        .set(authors::name.eq("70"))
        .execute(&mut world.conn)
        .await
        .expect("no book's key");
    let of_a_book: AuthorId = diesel::insert_into(authors::table)
        .values(authors::name.eq("7"))
        .returning(authors::id)
        .get_result(&mut world.conn)
        .await
        .expect("an author");
    let found: Vec<AuthorId> = named()
        .load(&mut world.conn)
        .await
        .expect("a book by the key that a text holds");
    assert_eq!(found, [of_a_book]);

    let nullable = authors::name.nullable();
    let found: BookId = books::table
        .inner_join(
            authors::table.on(books::id.eq(nullable.assume_not_null().fallible_cast::<Int4>())),
        )
        .select(books::id)
        .get_result(&mut world.conn)
        .await
        .expect("a nullable text");
    assert_eq!(found, world.first);

    let text = |key: &'static str| key.into_sql::<Text>();
    let sequel: BookId = books::table
        .filter(books::sequel_of.eq(text("7").fallible_cast::<Int4>()))
        .filter(books::id.gt(text("7").fallible_cast::<Int4>()))
        .select(books::id)
        .get_result(&mut world.conn)
        .await
        .expect("a nullable foreign key, and the order of an id");
    assert_eq!(sequel, world.second);

    let event: EventId = diesel::insert_into(events::table)
        .values(events::book_id.eq(world.first))
        .returning(events::id)
        .get_result(&mut world.conn)
        .await
        .expect("an event");
    let found: EventId = events::table
        .filter(events::id.eq(text("5000000000").fallible_cast::<Int8>()))
        .select(events::id)
        .get_result(&mut world.conn)
        .await
        .expect("a bigint");
    assert_eq!(found, event);

    let session = UuidV7::try_from(Uuid::now_v7()).expect("version 7");
    diesel::insert_into(sessions::table)
        .values(sessions::id.eq(session))
        .execute(&mut world.conn)
        .await
        .expect("a session");
    let found: SessionId = sessions::table
        .filter(
            sessions::id.eq(session
                .to_string()
                .into_sql::<Text>()
                .fallible_cast::<sql_types::Uuid>()),
        )
        .select(sessions::id)
        .get_result(&mut world.conn)
        .await
        .expect("a UUID behind a domain");
    assert_eq!(*found, session);
}

/// The reason to cast the text and not the id: the primary key finds the row.
#[tokio::test]
async fn a_text_cast_to_a_key_finds_the_row_by_the_primary_key() {
    use diesel::sql_types::{Int4, Text};

    #[derive(QueryableByName)]
    struct Line {
        #[diesel(sql_type = Text, column_name = "QUERY PLAN")]
        text: String,
    }

    let mut world = world().await;
    world
        .conn
        .batch_execute(
            "SET enable_seqscan = off; SET enable_hashjoin = off; SET enable_mergejoin = off",
        )
        .await
        .expect("no other plan");
    let mut plan = async |sql: String| {
        let lines: Vec<Line> = diesel::sql_query(format!("EXPLAIN (COSTS off) {sql}"))
            .load(&mut world.conn)
            .await
            .expect("a plan");
        lines
            .into_iter()
            .map(|line| line.text + "\n")
            .collect::<String>()
    };
    let by_text = authors::table
        .inner_join(books::table.on(books::id.eq(authors::name.fallible_cast::<Int4>())))
        .select(books::id);
    let by_text = plan(diesel::debug_query::<Pg, _>(&by_text).to_string()).await;
    assert!(
        by_text.contains("using books_pkey") && by_text.contains("Index Cond"),
        "{by_text}"
    );
    let by_id = authors::table
        .inner_join(books::table.on(books::id.cast::<Text>().eq(authors::name)))
        .select(books::id);
    let by_id = plan(diesel::debug_query::<Pg, _>(&by_id).to_string()).await;
    assert!(
        by_id.contains("books.id)::text") && !by_id.contains("Index Cond"),
        "{by_id}"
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

/// `id` stands alone in the list of `authors`, and between two others in that of `events`.
#[tokio::test]
async fn an_id_orders_by_a_number_wherever_it_stands() {
    let mut world = world().await;
    let authors: Vec<AuthorId> = authors::table
        .filter(authors::id.gt(40).and(authors::id.ge(41)))
        .filter(authors::id.lt(42).and(authors::id.le(41)))
        .select(authors::id)
        .load(&mut world.conn)
        .await
        .expect("authors");
    assert_eq!(authors, [world.author]);

    let about_first = events::book_id.eq(world.first);
    let events: Vec<EventId> = diesel::insert_into(events::table)
        .values(vec![about_first, about_first])
        .returning(events::id)
        .get_results(&mut world.conn)
        .await
        .expect("events");
    let (first, second) = (events[0], events[1]);
    let mut found = async |only: events::BoxedQuery<'static, Pg>| {
        only.order(events::id)
            .select(events::id)
            .load::<EventId>(&mut world.conn)
            .await
            .expect("events")
    };
    let all = || events::table.into_boxed();
    assert_eq!(found(all().filter(events::id.gt(*first))).await, [second]);
    assert_eq!(
        found(all().filter(events::id.ge(*first))).await,
        [first, second]
    );
    assert_eq!(found(all().filter(events::id.lt(*second))).await, [first]);
    assert_eq!(
        found(all().filter(events::id.le(*second))).await,
        [first, second]
    );
}

#[tokio::test]
async fn a_foreign_key_orders_by_an_id_and_by_path_by_a_number() {
    let mut world = world().await;
    let (author, first, second) = (world.author, world.first, world.second);
    let mut found = async |only: books::BoxedQuery<'static, Pg>| {
        only.order(books::id)
            .select(books::id)
            .load::<BookId>(&mut world.conn)
            .await
            .expect("books")
    };
    let all = || books::table.into_boxed();
    assert_eq!(found(all().filter(books::author_id.gt(author))).await, []);
    assert_eq!(
        found(all().filter(books::author_id.ge(author))).await,
        [first, second]
    );
    assert_eq!(
        found(all().filter(books::sequel_of.lt(Some(second)))).await,
        [second]
    );
    assert_eq!(
        found(all().filter(books::sequel_of.le(first))).await,
        [second]
    );
    assert_eq!(
        found(all().filter(books::sequel_of.lt(books::id.nullable()))).await,
        [second]
    );

    let after = |author| all().filter(diesel_typed_ids::Compare::gt(books::author_id, author));
    assert_eq!(found(after(40)).await, [first, second]);
    assert_eq!(found(after(41)).await, []);
    let sequels_after = |book| all().filter(diesel_typed_ids::Compare::gt(books::sequel_of, book));
    assert_eq!(found(sequels_after(6)).await, [second]);
    assert_eq!(found(sequels_after(7)).await, []);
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

/// The row of a cover is a book's: one value, and so one type.
#[tokio::test]
async fn a_table_keyed_by_another_tables_id_has_that_id() {
    let mut world = world().await;
    world
        .conn
        .batch_execute(
            "CREATE TEMP TABLE covers (id int PRIMARY KEY REFERENCES books, color text NOT NULL);",
        )
        .await
        .expect("covers");
    let cover: BookId = diesel::insert_into(covers::table)
        .values((covers::id.eq(world.second), covers::color.eq("red")))
        .returning(covers::id)
        .get_result(&mut world.conn)
        .await
        .expect("a cover");
    assert_eq!(cover, world.second);
    let by_number: BookId = covers::table
        .find(8)
        .select(covers::id)
        .first(&mut world.conn)
        .await
        .expect("the cover of book 8");
    assert_eq!(by_number, cover);
    let of_first: Option<String> = covers::table
        .find(world.first)
        .select(covers::color)
        .first(&mut world.conn)
        .await
        .optional()
        .expect("covers");
    assert_eq!(of_first, None);
    let joined: Vec<(BookId, String)> = books::table
        .inner_join(covers::table)
        .select((books::id, covers::color))
        .load(&mut world.conn)
        .await
        .expect("a join on both ids");
    assert_eq!(joined, [(cover, "red".to_owned())]);
}

#[tokio::test]
async fn a_key_of_two_foreign_keys_takes_both_ids() {
    let mut world = world().await;
    world
        .conn
        .batch_execute(
            "CREATE TEMP TABLE pins (book_id int REFERENCES books, author_id int REFERENCES authors, \
             PRIMARY KEY (book_id, author_id));",
        )
        .await
        .expect("pins");
    let pin: (BookId, AuthorId) = diesel::insert_into(pins::table)
        .values((
            pins::book_id.eq(world.second),
            pins::author_id.eq(world.author),
        ))
        .returning((pins::book_id, pins::author_id))
        .get_result(&mut world.conn)
        .await
        .expect("a pin");
    assert_eq!(pin, (world.second, world.author));
    for (book, expected) in [(world.second, Some(pin)), (world.first, None)] {
        let by_ids: Option<(BookId, AuthorId)> = pins::table
            .find((book, world.author))
            .first(&mut world.conn)
            .await
            .optional()
            .expect("by both ids");
        assert_eq!(by_ids, expected);
        let by_numbers: Option<(BookId, AuthorId)> = pins::table
            .filter(pins::book_id.eq(*book).and(pins::author_id.eq(41)))
            .first(&mut world.conn)
            .await
            .optional()
            .expect("by both numbers");
        assert_eq!(by_numbers, expected);
    }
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

/// An `Array` of a typed id's SQL type is Diesel's array, and its items are ids.
#[tokio::test]
async fn a_list_of_ids_holds_ids() {
    let mut world = world().await;
    world
        .conn
        .batch_execute(
            "CREATE TEMP TABLE shelves (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, \
             book_ids int[] NOT NULL);",
        )
        .await
        .expect("shelves");
    let shelf: ShelfId = diesel::insert_into(shelves::table)
        .values(shelves::book_ids.eq(vec![Some(world.second), None, Some(world.first)]))
        .returning(shelves::id)
        .get_result(&mut world.conn)
        .await
        .expect("a list of ids and a null");
    let both: ShelfId = diesel::insert_into(shelves::table)
        .values(shelves::book_ids.eq(vec![world.first, world.second]))
        .returning(shelves::id)
        .get_result(&mut world.conn)
        .await
        .expect("a list of ids");

    let held: Vec<Option<BookId>> = shelves::table
        .find(shelf)
        .select(shelves::book_ids)
        .first(&mut world.conn)
        .await
        .expect("the list");
    assert_eq!(held, [Some(world.second), None, Some(world.first)]);

    let holding: Vec<ShelfId> = shelves::table
        .filter(shelves::book_ids.contains(vec![world.first]))
        .order(shelves::id)
        .select(shelves::id)
        .load(&mut world.conn)
        .await
        .expect("the shelves of a book");
    assert_eq!(holding, [shelf, both]);
}
