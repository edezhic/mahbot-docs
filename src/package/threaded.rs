//! The legacy stub a workbook writes beside a threaded comment: Excel keeps the discussion twice,
//! and the stub is shown only when its texts are the thread's.

use crate::support::flatten;

/// Whether `text` is the legacy stub of `thread`: a `Comment:`/`Reply:` lead for each entry, its
/// text matching the thread's in order. A stub with no lead, or texts that are not the thread's,
/// is a comment of its own.
#[must_use]
pub(crate) fn is_stub_of(text: &str, thread: &[impl AsRef<str>]) -> bool {
    let entries = stub_entries(text);
    !entries.is_empty()
        && entries.len() <= thread.len()
        && entries
            .iter()
            .zip(thread)
            .all(|(entry, comment)| flatten(entry) == flatten(comment.as_ref()))
}

/// The entries a legacy comment's text carries as a threaded stub: the text behind each
/// `Comment:`/`Reply:` lead up to the next, everything before the first lead dropped. Empty
/// when there is no lead at all — a comment of its own rather than a copy of a discussion.
fn stub_entries(text: &str) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        match stub_lead(line) {
            Some(body) => {
                entries.extend(current.take());
                current = Some(body.to_owned());
            }
            None => {
                if let Some(entry) = current.as_mut() {
                    if !entry.is_empty() {
                        entry.push(' ');
                    }
                    entry.push_str(line);
                }
            }
        }
    }
    entries.extend(current);
    entries
}

/// The text behind a `Comment:` or `Reply:` lead at the start of `line`, or `None`
/// when the line carries no lead.
fn stub_lead(line: &str) -> Option<&str> {
    let (lead, rest) = line.split_once(':')?;
    let lead = lead.trim();
    (lead.eq_ignore_ascii_case("comment") || lead.eq_ignore_ascii_case("reply"))
        .then(|| rest.trim())
}
