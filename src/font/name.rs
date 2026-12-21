//! Face-name folding shared by the font set and the legacy symbol table.

/// A face name as the engine compares it: without its subset prefix, lowercase, letters and digits
/// only, and without a trailing style word.
pub(crate) fn fold_face(face: &str) -> String {
    let stripped = crate::support::without_subset_prefix(face);
    let mut key: String = stripped
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    for style in [
        "regular", "book", "roman", "bold", "italic", "oblique", "light", "medium", "black",
        "heavy", "thin",
    ] {
        if let Some(rest) = key.strip_suffix(style)
            && !rest.is_empty()
        {
            key.truncate(rest.len());
            break;
        }
    }
    key
}
