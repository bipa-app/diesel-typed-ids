//! error[E0277]: the trait bound `bookmarks::columns::note_id: diesel_typed_ids::owner::sealed::Nobody` is not satisfied

diesel::table! {
    use diesel::sql_types::*;
    use refused::sql;

    bookmarks (note_id) {
        note_id -> sql::NoteId<Int4>,
    }
}
refused::sql::columns! { bookmarks { note_id: owned } }

impl diesel_typed_ids::SaysWhose for bookmarks::note_id {} // refused

fn main() {}
