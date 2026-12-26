//! What a presentation's comments part says about its own encoding: the reading decides legacy
//! from threaded by content, not by the relationship type or the part's name, and the writer
//! addresses a part by the same rule.

use quick_xml::events::Event;

use crate::support::Step;

/// Whether an element named `local`, open or empty, states the threaded 2018 encoding: a
/// `txBody`, a `replyLst`, or an open `reply`.
#[must_use]
pub(crate) fn pptx_modern_marker(local: &str, empty: bool) -> bool {
    matches!(local, "txBody" | "replyLst") || (!empty && local == "reply")
}

/// Whether `xml` is a presentation's threaded comments part, decided by content as the reading
/// decides it.
#[must_use]
pub(crate) fn pptx_comments_modern(xml: &[u8]) -> bool {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buffer = Vec::new();
    loop {
        let event = match crate::support::step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => continue,
            Step::Cut | Step::Malformed(_) => return false,
        };
        let modern = match &event {
            Event::Start(start) => pptx_modern_marker(start.local_name().as_ref(), false),
            Event::Empty(start) => pptx_modern_marker(start.local_name().as_ref(), true),
            Event::Eof => return false,
            _ => false,
        };
        if modern {
            return true;
        }
        buffer.clear();
    }
}
