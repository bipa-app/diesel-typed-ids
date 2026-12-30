//! English, as far as table names need it.

/// How the end of a plural becomes its singular. The first that fits a word counts.
///
/// The words are those that a rule after them would get wrong. The list stays short on purpose: a
/// name that comes out wrong shows in the generated file, and `[names]` puts it right.
const ENDINGS: [(&str, &str); 25] = [
    ("people", "person"),
    ("children", "child"),
    ("series", "series"),
    ("species", "species"),
    ("news", "news"),
    ("menus", "menu"),
    ("movies", "movie"),
    ("cookies", "cookie"),
    ("selfies", "selfie"),
    ("caches", "cache"),
    ("aliases", "alias"),
    ("statuses", "status"),
    ("bonuses", "bonus"),
    ("analyses", "analysis"),
    ("indices", "index"),
    ("ies", "y"),
    ("sses", "ss"),
    ("shes", "sh"),
    ("ches", "ch"),
    ("xes", "x"),
    ("ss", "ss"),
    ("us", "us"),
    ("sis", "sis"),
    ("xis", "xis"),
    ("s", ""),
];

/// The singular of a word in lower case, which may be one already.
pub(crate) fn singular(word: &str) -> String {
    ENDINGS
        .iter()
        .find_map(|(plural, singular)| Some(word.strip_suffix(plural)?.to_owned() + singular))
        .unwrap_or_else(|| word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::singular;

    #[test]
    fn a_plural_has_a_singular() {
        for (plural, expected) in [
            ("books", "book"),
            ("memories", "memory"),
            ("addresses", "address"),
            ("pushes", "push"),
            ("batches", "batch"),
            ("caches", "cache"),
            ("boxes", "box"),
            ("people", "person"),
            ("salespeople", "salesperson"),
            ("statuses", "status"),
            ("cases", "case"),
            ("purchases", "purchase"),
            ("responses", "response"),
            ("files", "file"),
            ("menus", "menu"),
            ("apis", "api"),
            ("emojis", "emoji"),
        ] {
            assert_eq!(singular(plural), expected);
        }
    }

    #[test]
    fn a_word_that_is_no_plural_stays() {
        for word in [
            "access", "status", "analysis", "axis", "data", "history", "kyc", "news", "species", "",
        ] {
            assert_eq!(singular(word), word);
        }
    }
}
