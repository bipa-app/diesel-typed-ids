//! error[E0277]: a key of `refused::notes::id` does not say whose row it is

use diesel::prelude::*;
use refused::notes;

fn read() {
    let _ = diesel::update(notes::table.find(90)); // refused
}

fn main() {}
