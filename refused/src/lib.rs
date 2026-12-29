//! The tables the tests read, and in `src/bin` the code that must not compile.

diesel_typed_ids::ids! { AuthorId, BookId }

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    authors (id) {
        id -> sql::AuthorId,
        name -> Text,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql;

    books (id) {
        id -> sql::BookId,
        author_id -> sql::AuthorId,
        sequel_of -> Nullable<sql::BookId>,
        pages -> Integer,
    }
}

diesel::joinable!(books -> authors (author_id));
diesel::allow_tables_to_appear_in_same_query!(authors, books);
