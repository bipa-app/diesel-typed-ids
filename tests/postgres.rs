//! The queries an id takes part in, against Postgres: `TEST_DATABASE_URL`, temporary tables only.

use diesel::{dsl::max, prelude::*, result::QueryResult};
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection as _};
use diesel_typed_ids::{EqAnyRaw as _, raw};
use refused::{AuthorId, BookId, authors, books};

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
         pages int NOT NULL);",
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
async fn a_raw_number_filters_and_returns_the_id() {
    let mut world = world().await;
    let find = |id| books::table.filter(books::id.eq(raw(id))).select(books::id);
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
        .find(raw(8))
        .select(books::id)
        .first(&mut world.conn)
        .await
        .expect("find by key");
    assert_eq!(by_key, world.second);
    let sequel: BookId = books::table
        .filter(books::sequel_of.eq(raw(7)))
        .select(books::id)
        .first(&mut world.conn)
        .await
        .expect("a nullable column");
    assert_eq!(sequel, world.second);
}

#[tokio::test]
async fn raw_numbers_filter_a_column_as_one_array() {
    let mut world = world().await;
    for (numbers, expected) in [
        (&[7, 8, 9][..], vec![world.first, world.second]),
        (&[8], vec![world.second]),
        (&[], vec![]),
    ] {
        let found: Vec<BookId> = books::table
            .filter(books::id.eq_any_raw(numbers))
            .order(books::id)
            .select(books::id)
            .load(&mut world.conn)
            .await
            .expect("numbers");
        assert_eq!(found, expected);
    }
    let sequels: Vec<BookId> = books::table
        .filter(books::sequel_of.eq_any_raw(&[7, 8]))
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
        .filter(books::id.eq_any_raw(&[7]).eq(false))
        .filter(false.into_sql::<Bool>().eq(books::id.eq_any_raw(&[7])))
        .filter(books::sequel_of.eq_any_raw(&[7]).is_not_null())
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
async fn an_update_by_raw_number_returns_the_id() {
    let mut world = world().await;
    let updated: BookId = diesel::update(books::table.find(raw(7)))
        .set(books::pages.eq(301))
        .returning(books::id)
        .get_result(&mut world.conn)
        .await
        .expect("update");
    assert_eq!(updated, world.first);
}

/// A schema on its way: `books` is retyped, and this table's column is not yet.
#[cfg(feature = "integer-columns")]
#[tokio::test]
async fn an_id_still_reads_and_binds_an_integer_column() {
    diesel::table! {
        loans (id) {
            id -> Integer,
            book_id -> Integer,
        }
    }

    let mut world = world().await;
    world
        .conn
        .batch_execute("CREATE TEMP TABLE loans (id int PRIMARY KEY, book_id int NOT NULL)")
        .await
        .expect("table");
    let lent: BookId = diesel::insert_into(loans::table)
        .values((loans::id.eq(1), loans::book_id.eq(world.second)))
        .returning(loans::book_id)
        .get_result(&mut world.conn)
        .await
        .expect("loan");
    assert_eq!(lent, world.second);
}
