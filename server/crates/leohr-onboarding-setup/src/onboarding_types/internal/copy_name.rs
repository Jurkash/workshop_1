//! The name of a duplicated type: `Name (copy)`, `Name (copy 2)`, … (C# `OnboardingTypesService.NextCopyName`).

use std::collections::HashSet;

use crate::onboarding_types::dto::NAME_MAX_LENGTH;
use crate::text::ignore_case_key;

/// The first free copy name of `name`; `taken` are every type's names (compared case-insensitively).
pub(crate) fn next_copy_name(name: &str, taken: &[String]) -> String {
    let taken: HashSet<String> = taken.iter().map(|n| ignore_case_key(n)).collect();
    // Copying a copy continues the original's numbering instead of stacking suffixes.
    let original = strip_copy_suffix(name);
    let mut number = 1_u32;
    loop {
        let suffix = if number == 1 {
            " (copy)".to_owned()
        } else {
            format!(" (copy {number})")
        };
        let base = truncate_utf16(original, NAME_MAX_LENGTH.saturating_sub(suffix.len()));
        let candidate = format!("{base}{suffix}");
        if !taken.contains(&ignore_case_key(&candidate)) {
            return candidate;
        }
        number += 1;
    }
}

/// Removes a trailing ` (copy)` / ` (copy N)` — C# regex ` \(copy( \d+)?\)$`.
fn strip_copy_suffix(name: &str) -> &str {
    let Some(body) = name.strip_suffix(')') else {
        return name;
    };
    if let Some(original) = body.strip_suffix(" (copy") {
        return original;
    }
    let without_digits = body.trim_end_matches(char::is_numeric);
    if without_digits.len() < body.len()
        && let Some(original) = without_digits.strip_suffix(" (copy ")
    {
        return original;
    }
    name
}

/// The longest prefix of at most `max` UTF-16 units (C# `text[..max]`), never splitting a surrogate pair.
fn truncate_utf16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (index, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &text[..index];
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn numbers_copies_from_the_original() {
        assert_eq!(next_copy_name("Dev", &names(&["Dev"])), "Dev (copy)");
        assert_eq!(next_copy_name("Dev", &names(&["Dev", "dev (COPY)"])), "Dev (copy 2)");
        assert_eq!(
            next_copy_name("Dev (copy 2)", &names(&["Dev", "Dev (copy)", "Dev (copy 2)"])),
            "Dev (copy 3)"
        );
        assert_eq!(next_copy_name("Dev (copy)", &names(&["Dev (copy)"])), "Dev (copy 2)");
        assert_eq!(next_copy_name("Dev (copy x)", &names(&[])), "Dev (copy x) (copy)");
    }

    #[test]
    fn keeps_copy_names_within_the_column_length() {
        let long = "a".repeat(100);
        let copy = next_copy_name(&long, std::slice::from_ref(&long));
        assert_eq!(copy.len(), 100);
        assert!(copy.ends_with("a (copy)"));
        assert_eq!(truncate_utf16("ab😀c", 3), "ab");
    }
}
