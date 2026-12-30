//! error[E0277]: a key of `refused::notes::id` does not say whose row it is

use diesel::prelude::*;
use refused::notes;

fn read() {
    let _ = notes::table.find(90).select(notes::id); // refused
}

fn main() {}
