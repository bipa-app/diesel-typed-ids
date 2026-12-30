//! error[E0277]: a key of `refused::drafts::note_id` does not say whose row it is

use diesel::prelude::*;
use diesel_typed_ids::UuidV7;
use refused::drafts;

fn read(draft: UuidV7) {
    let _ = drafts::table.filter(drafts::id.eq(draft).of(90)); // refused
}

fn main() {}
