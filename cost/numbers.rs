//! A table as `diesel print-schema` prints it.

// A column that is spelled `Int4` has Diesel's `+`, `-`, `*` and `/`, which cost the compiler as well.
macro_rules! schema {
    ($table:ident $id:ident $first:ident $second:ident $third:ident $fourth:ident) => {
        diesel::table! {
            $table (id) {
                id -> Int4,
                first_id -> Int4,
                second_id -> Int4,
                third_id -> Int4,
                fourth_id -> Nullable<Int4>,
                created_at -> Timestamp,
                name -> Text,
                note -> Nullable<Text>,
                amount -> Int8,
                done -> Bool,
                kind -> Int2,
                pages -> Nullable<Int4>,
            }
        }
    };
}
