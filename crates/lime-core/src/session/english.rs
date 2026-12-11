//! The typed letters as candidates: half-width, capitalized and full-width.

use super::kana;

/// The typed letters of a segment, in the order the candidate list shows them.
pub(super) fn alphabet_forms(raw: &str) -> Vec<String> {
    let mut chars = raw.chars();
    let capitalized = chars
        .next()
        .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default();
    vec![raw.to_string(), capitalized, kana::to_full_width_ascii(raw)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_are_as_typed_capitalized_and_full_width() {
        assert_eq!(
            alphabet_forms("github"),
            ["github", "Github", "ｇｉｔｈｕｂ"]
        );
    }
}
