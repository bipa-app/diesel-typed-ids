//! error[E0277]: a column of the type `Integer` cannot hold an id of `EventId`

diesel::table! { // refused
    use diesel::sql_types::*;
    use refused::sql;

    events (id) {
        id -> sql::EventId<Int4>, // refused
    }
}

fn main() {}
