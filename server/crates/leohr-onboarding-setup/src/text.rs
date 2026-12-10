//! .NET string semantics the slices of this crate compare names with (core candidate).

/// The comparison key of .NET `StringComparer.OrdinalIgnoreCase`: each char upper-cased by its one-to-one mapping
/// (a char whose upper case is several chars, like `ß`, stays as it is).
pub(crate) fn ignore_case_key(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// `string.Equals(a, b, StringComparison.OrdinalIgnoreCase)`.
pub(crate) fn eq_ignore_case(a: &str, b: &str) -> bool {
    ignore_case_key(a) == ignore_case_key(b)
}

/// C# `string.IsNullOrWhiteSpace(text) ? null : text.Trim()`.
pub(crate) fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_like_ordinal_ignore_case() {
        assert!(eq_ignore_case("HR Assistant", "hr assistant"));
        assert!(!eq_ignore_case("straße", "STRASSE"));
        assert_eq!(clean(Some("  a ")), Some("a".to_owned()));
        assert_eq!(clean(Some("   ")), None);
        assert_eq!(clean(None), None);
    }
}
