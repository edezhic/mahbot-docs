//! The cached result text of fields in a package, for tests that compare a reading against the
//! page it describes. This is test support: the engine's own reading delivers field results, and
//! this helper only recovers the same text independently for comparison.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::names::Scopes;
use crate::support::attr;

/// Every field's cached result text in `xml`, in document order.
pub(super) fn results(xml: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut out = Vec::new();
    let mut simple: Vec<String> = Vec::new();
    let mut fields: Vec<Field> = Vec::new();
    let mut drawings: Vec<String> = Vec::new();
    let mut in_text = false;
    while let Ok(event) = reader.read_event_into(&mut buffer) {
        if matches!(event, Event::Eof) {
            break;
        }
        if scopes.advance(&event).is_err() {
            break;
        }
        match &event {
            Event::Start(start) | Event::Empty(start) => {
                let namespace = scopes.namespace(start.name().as_ref());
                let local = start.local_name();
                let local = local.as_ref();
                match (namespace, local) {
                    (Some("w"), "fldChar") => {
                        match attr(&scopes, start, "w:fldCharType").as_deref() {
                            Some("begin") => fields.push(Field::default()),
                            Some("separate") => {
                                if let Some(field) = fields.last_mut() {
                                    field.collecting = true;
                                    field.result.clear();
                                }
                            }
                            Some("end") => {
                                if let Some(field) = fields.pop()
                                    && !field.result.trim().is_empty()
                                {
                                    out.push(field.result);
                                }
                            }
                            _ => {}
                        }
                    }
                    (Some("w"), "fldSimple") if matches!(event, Event::Start(_)) => {
                        simple.push(String::new());
                    }
                    (Some("w"), "t" | "delText") if matches!(event, Event::Start(_)) => {
                        in_text = true;
                    }
                    (Some("a"), "fld") if matches!(event, Event::Start(_)) => {
                        drawings.push(String::new());
                    }
                    (Some("a"), "t")
                        if !drawings.is_empty() && matches!(event, Event::Start(_)) =>
                    {
                        in_text = true;
                    }
                    _ => {}
                }
            }
            Event::End(end) => {
                let namespace = scopes.namespace(end.name().as_ref());
                let local = end.local_name();
                match (namespace, local.as_ref()) {
                    (Some("w"), "t" | "delText") => in_text = false,
                    (Some("w"), "fldSimple") => {
                        if let Some(result) = simple.pop()
                            && !result.trim().is_empty()
                        {
                            out.push(result);
                        }
                    }
                    (Some("a"), "t") => in_text = false,
                    (Some("a"), "fld") => {
                        if let Some(result) = drawings.pop()
                            && !result.trim().is_empty()
                        {
                            out.push(result);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(text) if in_text => {
                let text = text.xml10_content();
                if let Some(simple) = simple.last_mut() {
                    simple.push_str(&text);
                }
                if let Some(field) = fields.last_mut().filter(|field| field.collecting) {
                    field.result.push_str(&text);
                }
                if let Some(drawing) = drawings.last_mut() {
                    drawing.push_str(&text);
                }
            }
            Event::GeneralRef(reference) if in_text => {
                let mut text = String::new();
                crate::support::append_entity(&mut text, reference);
                if let Some(simple) = simple.last_mut() {
                    simple.push_str(&text);
                }
                if let Some(field) = fields.last_mut().filter(|field| field.collecting) {
                    field.result.push_str(&text);
                }
                if let Some(drawing) = drawings.last_mut() {
                    drawing.push_str(&text);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    out
}

#[derive(Default)]
struct Field {
    collecting: bool,
    result: String,
}
