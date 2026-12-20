use super::{Block, DOCX_BODY_PART, HashMap, HashSet, Package, Piece, related_part};
use crate::numbering::note_id;

/// The comments a Word package defines: their ids in part order, the comment each reply answers,
/// and the paragraph id each comment's own paragraph carries.
#[derive(Default)]
pub(super) struct Comments {
    pub(super) ids: Vec<String>,
    parents: HashMap<String, String>,
}

impl Comments {
    /// Read the package's comments and the extended part that threads them.
    pub(super) fn load(package: &Package<'_>) -> Self {
        let mut comments = Self::default();
        let part = related_part(package, DOCX_BODY_PART, "/comments", "word/comments.xml");
        let mut paragraph_ids: HashMap<String, String> = HashMap::new();
        if let Some(root) = package.tree(&part) {
            for comment in root.children_named("w:comment") {
                let Some(id) = comment
                    .attribute("w:id")
                    .map(note_id)
                    .filter(|id| crate::numbering::keeps_comment_id(id))
                else {
                    continue;
                };
                let paragraph_id = comment
                    .children_named("w:p")
                    .last()
                    .and_then(|paragraph| paragraph.attribute("w14:paraId"))
                    .map(str::to_owned);
                if let Some(paragraph_id) = paragraph_id {
                    paragraph_ids.insert(paragraph_id, id.clone());
                }
                if !comments.ids.iter().any(|held| held == &id) {
                    comments.ids.push(id);
                }
            }
        }
        let extended = related_part(
            package,
            DOCX_BODY_PART,
            "/commentsExtended",
            "word/commentsExtended.xml",
        );
        if let Some(root) = package.tree(&extended) {
            for entry in root.children_named("w15:commentEx") {
                let Some(paragraph_id) = entry.attribute("w15:paraId") else {
                    continue;
                };
                let Some(parent_paragraph) = entry.attribute("w15:paraIdParent") else {
                    continue;
                };
                if let (Some(reply), Some(parent)) = (
                    paragraph_ids.get(paragraph_id),
                    paragraph_ids.get(parent_paragraph),
                ) {
                    comments.parents.insert(reply.clone(), parent.clone());
                }
            }
        }
        comments
    }

    /// The comment and every reply that answers it, directly or through another reply, in comment
    /// part order.
    fn thread(&self, id: &str) -> Vec<String> {
        let mut out = vec![id.to_owned()];
        let mut seen: HashSet<String> = HashSet::from([id.to_owned()]);
        let mut index = 0;
        while index < out.len() {
            let current = out[index].clone();
            for reply in &self.ids {
                if self
                    .parents
                    .get(reply)
                    .is_some_and(|parent| parent == &current)
                    && seen.insert(reply.clone())
                {
                    out.push(reply.clone());
                }
            }
            index += 1;
        }
        out
    }
}

/// Replace every anchored comment with its thread and reply, in place.
pub(super) fn expand_comments(blocks: &mut [Block], comments: &Comments) {
    for block in blocks {
        match block {
            Block::Paragraph(paragraph) => {
                let mut seen: HashSet<String> = HashSet::new();
                let mut items = Vec::with_capacity(paragraph.items.len());
                for piece in std::mem::take(&mut paragraph.items) {
                    match piece {
                        Piece::Comment(id) => {
                            for member in comments.thread(&id) {
                                if seen.insert(member.clone()) {
                                    items.push(Piece::Comment(member));
                                }
                            }
                        }
                        Piece::Box(mut text_box) => {
                            expand_comments(&mut text_box.blocks, comments);
                            items.push(Piece::Box(text_box));
                        }
                        Piece::Shape(mut shape) => {
                            for part in &mut shape.parts {
                                if let Some(blocks) = &mut part.text {
                                    expand_comments(blocks, comments);
                                }
                            }
                            items.push(Piece::Shape(shape));
                        }
                        other => items.push(other),
                    }
                }
                paragraph.items = items;
            }
            Block::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        expand_comments(&mut cell.blocks, comments);
                    }
                }
            }
        }
    }
}
