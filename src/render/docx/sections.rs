//! The section properties a Word package states: page geometry, where a section starts, its
//! columns, the page numbers it prints, and its header and footer references.

use crate::vocabulary::vocabulary;
use crate::writing::docx::layout::read::{self, on, twips};

use super::super::page;
use super::super::xml::Node;

/// How a section starts relative to the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// `nextPage` and a section that states nothing: the next page.
    NextPage,
    /// `continuous`: the same page, unless the page geometry changes.
    Continuous,
    /// `evenPage` / `oddPage`: the next page whose printed number has that parity.
    EvenPage,
    OddPage,
    /// `nextColumn`: the next column of the same page.
    NextColumn,
}

/// One column's box in the page's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Column {
    pub(super) left: f64,
    pub(super) width: f64,
}

/// The columns a section states, laid out from the section's content box.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Columns {
    pub(super) columns: Vec<Column>,
    /// The x position of each separator drawn between two columns.
    pub(super) separators: Vec<f64>,
}

impl Columns {
    /// One column filling `width` from `left`.
    pub(super) fn single(left: f64, width: f64) -> Self {
        Self {
            columns: vec![Column {
                left,
                width: width.max(0.0),
            }],
            separators: Vec::new(),
        }
    }

    /// How many columns the section states.
    pub(super) fn len(&self) -> usize {
        self.columns.len()
    }
}

/// The section's `w:pgNumType`: where its printed numbers start and how they are written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Numbering {
    pub(super) start: Option<u64>,
    pub(super) format: Option<String>,
}

/// The page a section states, with `page_of`'s shared geometry reader.
pub(super) fn page_of(section: Option<&Node>, defaults: read::Page) -> read::Page {
    read::page_of(section, defaults).0
}

/// How the section starts.
pub(super) fn start(section: Option<&Node>) -> Start {
    match section
        .and_then(|section| section.child("w:type"))
        .and_then(|kind| kind.attribute("w:val"))
    {
        Some("continuous") => Start::Continuous,
        Some("evenPage") => Start::EvenPage,
        Some("oddPage") => Start::OddPage,
        Some("nextColumn") => Start::NextColumn,
        _ => Start::NextPage,
    }
}

/// The section's page-number properties.
pub(super) fn numbering(section: Option<&Node>) -> Numbering {
    let Some(stated) = section.and_then(|section| section.child("w:pgNumType")) else {
        return Numbering::default();
    };
    Numbering {
        start: stated
            .attribute("w:start")
            .and_then(|value| value.trim().parse::<u64>().ok()),
        format: stated.attribute("w:fmt").map(str::to_string),
    }
}

/// Whether the section states a different first page.
pub(super) fn title_page(section: Option<&Node>) -> bool {
    section
        .and_then(|section| section.child("w:titlePg"))
        .is_some_and(|title| on(title.attribute("w:val")).unwrap_or(true))
}

/// The space between two columns a section states none for, in points: half an inch.
const DEFAULT_COLUMN_SPACE_PT: f64 = 36.0;

/// The columns a section states, in its content box `left..left + width`.
pub(super) fn columns(section: Option<&Node>, left: f64, width: f64) -> Columns {
    let Some(stated) = section.and_then(|section| section.child("w:cols")) else {
        return Columns::single(left, width);
    };
    let width = width.max(0.0);
    let count = stated
        .attribute("w:num")
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or_else(|| stated.children_named("w:col").count().max(1))
        .min(vocabulary().engine.stated_columns_max);
    let explicit: Vec<(Option<f64>, Option<f64>)> = stated
        .children_named("w:col")
        .take(count)
        .map(|column| {
            (
                twips(column.attribute("w:w")),
                twips(column.attribute("w:space")),
            )
        })
        .collect();
    if count <= 1 && explicit.is_empty() {
        return Columns::single(left, width);
    }
    let separator = stated
        .attribute("w:sep")
        .is_some_and(|value| on(Some(value)).unwrap_or(false));
    let equal = stated
        .attribute("w:equalWidth")
        .is_none_or(|value| on(Some(value)).unwrap_or(true));
    let default_space = twips(stated.attribute("w:space")).unwrap_or(DEFAULT_COLUMN_SPACE_PT);
    let (widths, spaces): (Vec<f64>, Vec<f64>) = if equal && explicit.is_empty() {
        let count_f = f64::from(u32::try_from(count).unwrap_or(u32::MAX));
        let gaps = default_space * f64::from(u32::try_from(count - 1).unwrap_or(u32::MAX));
        let each = ((width - gaps) / count_f).max(0.0);
        (vec![each; count], vec![default_space; count])
    } else {
        let spaces: Vec<f64> = (0..count)
            .map(|index| {
                explicit
                    .get(index)
                    .and_then(|(_, space)| *space)
                    .unwrap_or(default_space)
            })
            .collect();
        let fixed: f64 = explicit.iter().filter_map(|(width, _)| *width).sum::<f64>()
            + spaces.iter().take(count.saturating_sub(1)).sum::<f64>();
        let unspecified = (0..count)
            .filter(|index| explicit.get(*index).and_then(|(width, _)| *width).is_none())
            .count();
        let fallback = if unspecified > 0 {
            ((width - fixed) / f64::from(u32::try_from(unspecified).unwrap_or(u32::MAX))).max(0.0)
        } else {
            0.0
        };
        let widths: Vec<f64> = (0..count)
            .map(|index| {
                explicit
                    .get(index)
                    .and_then(|(width, _)| *width)
                    .unwrap_or(fallback)
                    .max(0.0)
            })
            .collect();
        (widths, spaces)
    };
    let mut columns = Vec::with_capacity(count);
    let mut separators = Vec::new();
    let mut x = left;
    for (index, column_width) in widths.into_iter().enumerate() {
        columns.push(Column {
            left: x,
            width: column_width,
        });
        x += column_width;
        if index + 1 < count {
            let space = spaces[index];
            if separator {
                separators.push(x + space / 2.0);
            }
            x += space;
        }
    }
    Columns {
        columns,
        separators,
    }
}

/// Whether two page geometries differ in size.
pub(super) fn geometry_differs(one: read::Page, other: read::Page) -> bool {
    (one.width - other.width).abs() > page::FIT || (one.height - other.height).abs() > page::FIT
}

/// The relationship names a section's header or footer references state, by kind: default, first,
/// even.
pub(super) fn parts(
    rels: &std::collections::BTreeMap<String, String>,
    section: Option<&Node>,
    name: &str,
) -> [Option<String>; 3] {
    let mut parts: [Option<String>; 3] = [None, None, None];
    let references = section
        .map(|section| section.children_named(name))
        .into_iter()
        .flatten();
    for reference in references {
        let slot = match reference.attribute("w:type") {
            Some("first") => &mut parts[1],
            Some("even") => &mut parts[2],
            _ => &mut parts[0],
        };
        if slot.is_none() {
            *slot = reference
                .attribute("r:id")
                .and_then(|id| rels.get(id))
                .cloned();
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::xml::tree;

    fn section(xml: &str) -> Node {
        tree(xml.as_bytes()).expect("well-formed").0
    }

    #[test]
    fn columns_are_stated_widths_and_their_gaps() {
        let node = section(
            r#"<w:sectPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:cols w:num="2" w:space="720" w:sep="1"/></w:sectPr>"#,
        );
        let columns = columns(Some(&node), 72.0, 468.0);
        assert_eq!(columns.columns.len(), 2);
        assert!((columns.columns[0].width - 216.0).abs() < 0.001);
        assert!((columns.columns[1].left - (72.0 + 216.0 + 36.0)).abs() < 0.001);
        assert_eq!(columns.separators.len(), 1);
        assert!((columns.separators[0] - (72.0 + 216.0 + 18.0)).abs() < 0.001);
    }

    #[test]
    fn unequal_columns_take_their_stated_widths() {
        let node = section(
            r#"<w:sectPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:cols w:num="2" w:equalWidth="0"><w:col w:w="2000" w:space="720"/><w:col w:w="5000"/></w:cols></w:sectPr>"#,
        );
        let columns = columns(Some(&node), 72.0, 468.0);
        assert!((columns.columns[0].width - 100.0).abs() < 0.001);
        assert!((columns.columns[1].left - 208.0).abs() < 0.001);
        assert!((columns.columns[1].width - 250.0).abs() < 0.001);
    }

    #[test]
    fn a_single_explicit_column_keeps_its_stated_width() {
        for cols in [
            r#"<w:cols><w:col w:w="4000" w:space="720"/></w:cols>"#,
            r#"<w:cols w:num="1"><w:col w:w="4000" w:space="720"/></w:cols>"#,
        ] {
            let node = section(&format!(
                r#"<w:sectPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{cols}</w:sectPr>"#
            ));
            let columns = columns(Some(&node), 72.0, 468.0);
            assert_eq!(columns.len(), 1, "one column");
            assert!(
                (columns.columns[0].width - 200.0).abs() < 0.001,
                "the stated width is kept"
            );
        }
    }

    #[test]
    fn a_section_stating_no_columns_is_one_column() {
        let node = section(
            r#"<w:sectPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let columns = columns(Some(&node), 10.0, 100.0);
        assert_eq!(columns.len(), 1);
        assert!((columns.columns[0].width - 100.0).abs() < 0.001);
    }

    #[test]
    fn unspecified_columns_share_only_the_width_left_to_fill() {
        let node = section(
            r#"<w:sectPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:cols w:num="3" w:equalWidth="0" w:space="720"><w:col w:w="2000"/></w:cols></w:sectPr>"#,
        );
        let columns = columns(Some(&node), 72.0, 468.0);
        assert_eq!(columns.columns.len(), 3);
        assert!((columns.columns[0].width - 100.0).abs() < 0.001);
        assert!((columns.columns[1].width - 148.0).abs() < 0.001);
        assert!((columns.columns[2].width - 148.0).abs() < 0.001);
        let right = columns.columns[2].left + columns.columns[2].width;
        assert!((right - (72.0 + 468.0)).abs() < 0.001, "{right}");
    }
}
