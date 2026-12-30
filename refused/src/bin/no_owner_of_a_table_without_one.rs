//! error[E0599]: the method `of` exists for struct `OwnerNeeded<note_id, Filter<Grouped<Eq<note_id, _>>>>`, but its trait bounds were not satisfied

use diesel::prelude::*;
use refused::{AuthorId, stars};

fn read(author: AuthorId) {
    let _ = stars::table.filter(stars::note_id.eq(90).of(author)); // refused
}

fn main() {}
