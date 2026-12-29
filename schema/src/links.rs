//! Which columns hold the same value.

use crate::names::Column;
use std::collections::{BTreeMap, BTreeSet};

/// Pairs of columns that hold the same value. A foreign key makes one; its direction says nothing
/// about types, so a link has none.
#[derive(Debug, Default)]
pub struct Links(BTreeMap<Column, BTreeSet<Column>>);

impl Extend<(Column, Column)> for Links {
    fn extend<T: IntoIterator<Item = (Column, Column)>>(&mut self, pairs: T) {
        for (a, b) in pairs {
            self.0.entry(a.clone()).or_default().insert(b.clone());
            self.0.entry(b).or_default().insert(a);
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
    /// The column and all it is linked to, however far.
    #[must_use]
    pub fn group(&self, column: Column) -> BTreeSet<Column> {
        let mut group = BTreeSet::new();
        let mut next = vec![column];
        while let Some(column) = next.pop() {
            if !group.contains(&column) {
                next.extend(self.0.get(&column).into_iter().flatten().cloned());
                group.insert(column);
            }
        }
        group
    }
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
}
