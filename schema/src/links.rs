//! Which columns hold the same value.

use crate::names::Column;
use std::collections::{BTreeMap, BTreeSet};

/// Pairs of columns that hold the same value, each from a foreign key to the column it points to.
#[derive(Debug, Default)]
pub struct Links {
    to: BTreeMap<Column, BTreeSet<Column>>,
    /// The same pairs from their other end.
    from: BTreeMap<Column, BTreeSet<Column>>,
}

impl Extend<(Column, Column)> for Links {
    fn extend<T: IntoIterator<Item = (Column, Column)>>(&mut self, pairs: T) {
        for (key, target) in pairs {
            let from = self.from.entry(target.clone()).or_default();
            from.insert(key.clone());
            self.to.entry(key).or_default().insert(target);
        }
    }
}

impl FromIterator<(Column, Column)> for Links {
    fn from_iter<T: IntoIterator<Item = (Column, Column)>>(pairs: T) -> Self {
        let mut links = Self::default();
        links.extend(pairs);
        links
    }
}

impl Links {
    /// The column and all it is linked to, however far. The direction of a link says nothing about
    /// types.
    #[must_use]
    pub fn group(&self, column: Column) -> BTreeSet<Column> {
        reach(column, |at| {
            let linked = [self.to.get(at), self.from.get(at)];
            linked.into_iter().flatten().flatten()
        })
    }

    /// The ids of other tables that the column points to, however far.
    #[must_use]
    pub fn other_ids(&self, column: &Column) -> BTreeSet<Column> {
        let mut ids = reach(column.clone(), |at| self.to.get(at).into_iter().flatten());
        ids.retain(|to| to.is_id() && to.table != column.table);
        ids
    }

    /// Whether another table points to the column.
    pub(crate) fn is_target(&self, column: &Column) -> bool {
        let mut from = self.from.get(column).into_iter().flatten();
        from.any(|key| key.table != column.table)
    }
}

/// The column and all that one step after another gets to.
fn reach<'a, I: Iterator<Item = &'a Column>>(
    column: Column,
    step: impl Fn(&Column) -> I,
) -> BTreeSet<Column> {
    let mut reached = BTreeSet::new();
    let mut next = vec![column];
    while let Some(column) = next.pop() {
        if !reached.contains(&column) {
            next.extend(step(&column).cloned());
            reached.insert(column);
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_the_same_from_any_of_its_columns() {
        let column = |text: &str| text.parse::<Column>().expect("a column");
        let links: Links = [
            ("a.b_id", "b.id"),
            ("c.b_id", "a.b_id"),
            ("b.up", "b.id"),
            ("x.y", "z.id"),
        ]
        .map(|(a, b)| (column(a), column(b)))
        .into_iter()
        .collect();
        let group = links.group(column("b.id"));
        let shown: Vec<_> = group.iter().map(ToString::to_string).collect();
        assert_eq!(shown, ["a.b_id", "b.id", "b.up", "c.b_id"]);
        for member in &group {
            assert_eq!(links.group(member.clone()), group);
        }
        assert_eq!(links.group(column("d.id")).len(), 1, "unlinked, and itself");
    }

    #[test]
    fn a_column_leads_to_the_ids_that_its_keys_point_to() {
        let column = |text: &str| text.parse::<Column>().expect("a column");
        let links: Links = [
            ("loans.book_id", "books.id"),
            ("returns.book_id", "loans.book_id"),
            ("books.id", "covers.book_id"),
            ("covers.book_id", "books.id"),
        ]
        .map(|(a, b)| (column(a), column(b)))
        .into_iter()
        .collect();
        let ids = |text: &str| links.other_ids(&column(text));
        for key in ["loans.book_id", "returns.book_id", "covers.book_id"] {
            assert_eq!(ids(key), [column("books.id")].into(), "{key}");
        }
        assert_eq!(ids("books.id"), [].into(), "its cover has its id");
    }
}
