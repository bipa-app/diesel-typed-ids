//! error[E0277]: a key of `refused::notes::id` does not say whose row it is

use diesel::prelude::*;
use refused::notes;

fn read() {
    let _ = notes::table.filter(notes::id.gt(90)); // refused
}

fn main() {}
