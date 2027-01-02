//! error[E0277]: `Cast<NullableExpression<name>, Nullable<Integer>>` is neither an id nor a key of the column `refused::books::id`

use diesel::{
    prelude::*,
    sql_types::{Integer, Nullable},
};
use refused::{authors, books};

fn main() {
    let text = authors::name.nullable();
    let _ = books::id.eq(text.fallible_cast::<Nullable<Integer>>()); // refused
}
