//! error[E0277]: a key of `refused::stars::note_id` does not say whose row it is

use diesel::prelude::*;
use refused::stars;

fn read() {
    let _ = stars::table.filter(stars::note_id.eq(90)); // refused
}

fn main() {}
