//! .NET string comparisons the slice relies on.
//!
//! `OrdinalIgnoreCase` is exact (per-character simple upper-casing). The culture-aware orders (`InvariantCulture`,
//! the default `string` comparer) are approximated: alphabetical by lower case, lower case first on ties — what
//! ICU gives for the Latin names the Employee API returns.

use std::cmp::Ordering;

fn fold(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

fn folded(text: &str) -> Vec<char> {
    text.chars().map(fold).collect()
}

/// `string.Equals(a, b, StringComparison.OrdinalIgnoreCase)`.
pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.chars().count() == b.chars().count() && a.chars().zip(b.chars()).all(|(x, y)| fold(x) == fold(y))
}

/// `haystack.Contains(needle, StringComparison.OrdinalIgnoreCase)`.
pub fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    let (haystack, needle) = (folded(haystack), folded(needle));
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle.as_slice())
}

/// `text.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)`.
pub fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    let (text, prefix) = (folded(text), folded(prefix));
    text.starts_with(&prefix)
}

/// `StringComparer.InvariantCultureIgnoreCase`.
pub fn culture_cmp_ignore_case(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

/// The default (culture-aware, case-sensitive) `string` order of `OrderBy(v => v)`.
pub fn culture_cmp(a: &str, b: &str) -> Ordering {
    culture_cmp_ignore_case(a, b).then_with(|| b.cmp(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinal_ignore_case() {
        assert!(contains_ignore_case("Test Person", "PERSON"));
        assert!(!contains_ignore_case("Test", "tests"));
        assert!(starts_with_ignore_case("Senior Senior Strong", "senior senior"));
        assert!(eq_ignore_case("Kyiv", "KYIV"));
        assert!(!eq_ignore_case("Kyiv", "Kyiv "));
    }

    #[test]
    fn culture_orders_alphabetically_lower_case_first() {
        let mut values = vec!["beta", "Alpha", "alpha", "Beta", "gamma"];
        values.sort_by(|a, b| culture_cmp(a, b));
        assert_eq!(values, ["alpha", "Alpha", "beta", "Beta", "gamma"]);
    }
}
