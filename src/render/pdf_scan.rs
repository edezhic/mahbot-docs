//! What a PDF page's annotations and transparency groups say the renderer does not draw.
//!
//! The interpreter draws an annotation only when its appearance stream resolves and it has a
//! rectangle, and composites every form transparency group as an isolated, non-knockout group. The
//! page's report names what that leaves out: content annotations nothing was drawn for, and form or
//! page groups the engine cannot composite as the document states.
//!
//! The walk follows forms, tiling patterns, Type3 glyph procedures and colour spaces, and is bounded
//! by [`crate::vocabulary::RenderBounds::pdf_scan_max`] work items and
//! [`crate::vocabulary::RenderBounds::pdf_scan_depth_max`] levels. A bound reached stops the walk and
//! sets [`Findings::truncated`] rather than walking without end. It re-implements the interpreter's
//! checks for shadings, ICC profiles, Type 3 fonts, CMaps and image construction, so a change to the
//! interpreter's validation must be mirrored here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use hayro_current::hayro_interpret::Function;
use hayro_current::hayro_interpret::hayro_cmap::{CMap, CMapName, load_embedded};
use hayro_current::hayro_syntax::bit_reader::BitReader;
use hayro_current::hayro_syntax::content::TypedIter;
use hayro_current::hayro_syntax::content::ops::TypedInstruction;
use hayro_current::hayro_syntax::object::stream::ImageDecodeParams;
use hayro_current::hayro_syntax::object::{
    Array, Dict, Name, Object, ObjectIdentifier, Rect, Stream, dict_or_stream,
};
use hayro_current::hayro_syntax::page::{Page as PdfPage, Resources};

use super::pdf_encoding::BaseEncoding;
use crate::vocabulary::vocabulary;

/// Which scan bound a page reached.
#[derive(Clone, Copy)]
pub(crate) enum Bound {
    /// The page's content work is more than the scan walks.
    Work,
    /// A form, pattern, glyph or colour space nests past the depth bound or repeats.
    Depth,
}

/// What one page's annotations and transparency groups say was not drawn as stated.
#[derive(Default)]
pub(crate) struct Findings {
    /// Content annotations the page draws nothing for.
    pub(crate) annotations: usize,
    /// A form or page transparency group the engine cannot composite as stated.
    pub(crate) group_uncomposited: bool,
    /// The scan reached its bound before reading the whole page.
    pub(crate) truncated: Option<Bound>,
}

/// Scan one page's annotations and transparency groups.
pub(crate) fn page(page: &PdfPage<'_>) -> Findings {
    let render = &vocabulary().render;
    let mut scanner = Scanner {
        findings: Findings::default(),
        spent: 0,
        max: render.pdf_scan_max,
        depth_max: render.pdf_scan_depth_max,
        path: Vec::new(),
        masks: HashSet::new(),
        fonts: HashMap::new(),
        ocg: Ocg::default(),
    };
    scanner.read_ocg(page);
    scanner.page(page);
    scanner.findings
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PathId {
    object: Option<ObjectIdentifier>,
    data: (usize, usize),
}

#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about what a paint touched"
)]
struct Painted {
    fill: bool,
    stroke: bool,
    composited: bool,
    outer_paint: bool,
}

impl Painted {
    fn any(self) -> bool {
        self.fill || self.stroke || self.outer_paint
    }

    fn merge(&mut self, other: Self) {
        self.fill |= other.fill;
        self.stroke |= other.stroke;
        self.composited |= other.composited;
        self.outer_paint |= other.outer_paint;
    }

    fn under(fill: bool, stroke: bool, composited: bool) -> Self {
        Self {
            fill,
            stroke,
            composited,
            outer_paint: false,
        }
    }

    fn ink(composited: bool) -> Self {
        Self {
            composited,
            outer_paint: true,
            ..Self::default()
        }
    }
}

struct Scanner<'a> {
    findings: Findings,
    spent: usize,
    max: usize,
    depth_max: usize,
    path: Vec<PathId>,
    masks: HashSet<PathId>,
    fonts: HashMap<PathId, Option<Type3<'a>>>,
    ocg: Ocg,
}

#[derive(Clone)]
struct SoftMask<'a> {
    stream: Stream<'a>,
    resources: Resources<'a>,
}

#[derive(Default)]
struct Ocg {
    inactive: Arc<HashSet<ObjectIdentifier>>,
    visibility: Vec<bool>,
}

impl Ocg {
    fn fresh(&self) -> Self {
        Self {
            inactive: Arc::clone(&self.inactive),
            visibility: Vec::new(),
        }
    }

    fn visible(&self) -> bool {
        self.visibility.last().copied().unwrap_or(true)
    }

    fn begin_marked(&mut self) {
        let visible = self.visible();
        self.visibility.push(visible);
    }

    fn end(&mut self) {
        self.visibility.pop();
    }
}

#[derive(Clone)]
enum TextFont<'a> {
    Unset,
    Fallback,
    Outline,
    Type3(Type3<'a>),
}

#[derive(Clone)]
enum PatternKind<'a> {
    Tiling { stream: Stream<'a>, stencil: bool },
    Shading,
}

#[derive(Clone, Default)]
struct PaintPattern<'a> {
    pattern_space: bool,
    pattern: Option<PatternKind<'a>>,
}

impl<'a> PaintPattern<'a> {
    fn set_color_space(&mut self, pattern_space: bool) {
        if pattern_space {
            self.pattern_space = true;
        } else {
            *self = Self::default();
        }
    }

    fn set_pattern(&mut self, pattern: Option<PatternKind<'a>>) {
        self.pattern = pattern;
    }
}

#[derive(Clone)]
struct GState<'a> {
    blend: bool,
    fill_alpha: f32,
    stroke_alpha: f32,
    fill_pattern: PaintPattern<'a>,
    stroke_pattern: PaintPattern<'a>,
    font: TextFont<'a>,
    text_mode: u8,
    soft_mask: Option<SoftMask<'a>>,
    shape: bool,
}

impl Default for GState<'_> {
    fn default() -> Self {
        Self {
            blend: false,
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            fill_pattern: PaintPattern::default(),
            stroke_pattern: PaintPattern::default(),
            font: TextFont::Unset,
            text_mode: 0,
            soft_mask: None,
            shape: false,
        }
    }
}

impl GState<'_> {
    fn composited(&self, fill: bool, stroke: bool) -> bool {
        self.blend || (fill && self.fill_alpha < 1.0) || (stroke && self.stroke_alpha < 1.0)
    }

    fn group_content(&self) -> Self {
        Self {
            blend: false,
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            soft_mask: None,
            ..self.clone()
        }
    }

    fn glyph_content(&self) -> Self {
        Self {
            font: TextFont::Unset,
            text_mode: 0,
            shape: false,
            ..self.clone()
        }
    }
}

#[derive(Clone)]
struct Type3<'a> {
    dict: Dict<'a>,
    base: BaseEncoding,
    differences: Arc<HashMap<u8, String>>,
}

impl<'a> Type3<'a> {
    fn name(&self, code: u8) -> Option<&str> {
        self.differences
            .get(&code)
            .map(String::as_str)
            .or_else(|| self.base.name(code))
    }

    fn resources(&self) -> Option<Resources<'a>> {
        self.dict.get::<Dict<'a>>(b"Resources").map(Resources::new)
    }
}

impl<'a> Scanner<'a> {
    fn charge(&mut self) -> bool {
        if self.spent >= self.max {
            self.findings.truncated = Some(Bound::Work);
            return false;
        }
        self.spent += 1;
        true
    }

    fn charged<T>(&mut self, read: impl FnOnce() -> Option<T>) -> Option<T> {
        if !self.charge() {
            return None;
        }
        read()
    }

    fn depth_ok(&mut self, depth: usize) -> bool {
        if depth > self.depth_max {
            self.findings.truncated = Some(Bound::Depth);
            return false;
        }
        true
    }

    fn enter(&mut self, depth: usize) -> bool {
        self.charge() && self.depth_ok(depth)
    }

    fn read_ocg(&mut self, page: &PdfPage<'_>) {
        let xref = page.xref();
        let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) else {
            return;
        };
        let Some(properties) = catalog.get::<Dict<'_>>(b"OCProperties") else {
            return;
        };
        let Some(config) = properties.get::<Dict<'_>>(b"D") else {
            return;
        };
        let mut inactive = HashSet::new();
        if config
            .get::<Name<'_>>(b"BaseState")
            .is_some_and(|name| name.as_str() == "OFF")
            && let Some(ocgs) = properties.get::<Array<'_>>(b"OCGs")
        {
            for item in ocgs.raw_iter() {
                if !self.charge() {
                    self.ocg.inactive = Arc::new(inactive);
                    return;
                }
                if let Some(reference) = item.as_obj_ref() {
                    inactive.insert(reference.into());
                }
            }
        }
        for (key, active) in [(b"ON".as_slice(), true), (b"OFF".as_slice(), false)] {
            if let Some(array) = config.get::<Array<'_>>(key) {
                for item in array.raw_iter() {
                    if !self.charge() {
                        self.ocg.inactive = Arc::new(inactive);
                        return;
                    }
                    if let Some(reference) = item.as_obj_ref() {
                        let id: ObjectIdentifier = reference.into();
                        if active {
                            inactive.remove(&id);
                        } else {
                            inactive.insert(id);
                        }
                    }
                }
            }
        }
        self.ocg.inactive = Arc::new(inactive);
    }

    fn begin_ocg(&mut self, properties: &Dict<'_>, id: ObjectIdentifier) {
        if properties
            .get::<Name<'_>>(b"Type")
            .is_some_and(|name| name.as_str() == "OCMD")
        {
            self.begin_ocmd(properties);
        } else {
            let visible = self.ocg.visible() && !self.ocg.inactive.contains(&id);
            self.ocg.visibility.push(visible);
        }
    }

    fn begin_ocmd(&mut self, ocmd: &Dict<'_>) {
        let policy = ocmd.get::<Name<'_>>(b"P");
        let policy = policy.as_ref().map_or("AnyOn", Name::as_str);
        let mut ids = Vec::new();
        if let Some(array) = ocmd.get::<Array<'_>>(b"OCGs") {
            for item in array.raw_iter() {
                if !self.charge() {
                    self.ocg.visibility.push(false);
                    return;
                }
                if let Some(reference) = item.as_obj_ref() {
                    ids.push(reference.into());
                }
            }
        } else if let Some(reference) = ocmd.get_ref(b"OCGs") {
            if !self.charge() {
                self.ocg.visibility.push(false);
                return;
            }
            ids.push(reference.into());
        }
        let active = if ids.is_empty() {
            true
        } else {
            match policy {
                "AllOn" => ids.iter().all(|id| !self.ocg.inactive.contains(id)),
                "AnyOff" => ids.iter().any(|id| self.ocg.inactive.contains(id)),
                "AllOff" => ids.iter().all(|id| self.ocg.inactive.contains(id)),
                _ => ids.iter().any(|id| !self.ocg.inactive.contains(id)),
            }
        };
        let visible = self.ocg.visible() && active;
        self.ocg.visibility.push(visible);
    }

    fn on_path(&self, id: PathId) -> bool {
        self.path
            .iter()
            .any(|entry| match (entry.object, id.object) {
                (Some(entry), Some(id)) => entry == id,
                _ => entry.data == id.data,
            })
    }

    fn type3(&mut self, dict: Dict<'a>) -> Option<Type3<'a>> {
        let key = path_id(&dict);
        if let Some(cached) = self.fonts.get(&key) {
            return cached.clone();
        }
        let parsed = self.parse_type3(dict);
        self.fonts.insert(key, parsed.clone());
        parsed
    }

    fn font(&mut self, dict: Dict<'a>) -> TextFont<'a> {
        match dict.get::<Name<'a>>(b"Subtype").as_ref().map(Name::as_str) {
            Some("Type3") => self.type3(dict).map_or(TextFont::Fallback, TextFont::Type3),
            Some("Type0") => {
                let encoding = dict
                    .get::<Object<'a>>(b"Encoding")
                    .is_some_and(|encoding| self.cmap_valid(&encoding));
                let descendants = dict
                    .get::<Array<'a>>(b"DescendantFonts")
                    .is_some_and(|array| array.iter::<Dict<'a>>().next().is_some());
                if encoding && descendants {
                    TextFont::Outline
                } else {
                    TextFont::Fallback
                }
            }
            Some("Type1" | "MMType1" | "TrueType" | "OpenType") => {
                if self.widths_valid(&dict) {
                    TextFont::Outline
                } else {
                    TextFont::Fallback
                }
            }
            _ => TextFont::Fallback,
        }
    }

    fn widths_valid(&mut self, dict: &Dict<'a>) -> bool {
        let (Some(first), Some(last), Some(widths)) = (
            dict.get::<usize>(b"FirstChar"),
            dict.get::<usize>(b"LastChar"),
            dict.get::<Array<'a>>(b"Widths"),
        ) else {
            return true;
        };
        let Some(count) = last.checked_sub(first).and_then(|n| n.checked_add(1)) else {
            return false;
        };
        for _ in widths.iter::<f32>().take(count) {
            if !self.charge() {
                return false;
            }
        }
        true
    }

    fn cmap_valid(&mut self, object: &Object<'a>) -> bool {
        if !self.charge() {
            return false;
        }
        match object {
            Object::Name(name) => {
                if matches!(name.as_str(), "Identity-H" | "Identity-V") {
                    true
                } else {
                    load_embedded(CMapName::from_bytes(name.as_ref())).is_some()
                }
            }
            Object::Stream(stream) => {
                let Ok(decoded) = stream.decoded_data() else {
                    return false;
                };
                CMap::parse(&decoded, load_embedded).is_some()
            }
            _ => false,
        }
    }

    fn parse_type3(&mut self, dict: Dict<'a>) -> Option<Type3<'a>> {
        if dict
            .get::<Name<'a>>(b"Subtype")
            .is_none_or(|name| name.as_str() != "Type3")
        {
            return None;
        }
        if !self.widths_valid(&dict) {
            return None;
        }
        let mut differences = HashMap::new();
        let base = if let Some(encoding) = dict.get::<Dict<'a>>(b"Encoding") {
            if let Some(array) = encoding.get::<Array<'a>>(b"Differences") {
                let mut code: i64 = 0;
                for object in array.iter::<Object<'a>>() {
                    if !self.charge() {
                        return None;
                    }
                    match object {
                        Object::Number(number) => code = number.as_i64(),
                        Object::Name(name) => {
                            if let Ok(byte) = u8::try_from(code) {
                                differences.insert(byte, name.as_str().to_string());
                            }
                            code = code.checked_add(1)?;
                        }
                        _ => {}
                    }
                }
            }
            BaseEncoding::from_dict(&encoding)
        } else {
            BaseEncoding::from_font(&dict)
        };
        Some(Type3 {
            dict,
            base,
            differences: Arc::new(differences),
        })
    }

    fn page(&mut self, page: &PdfPage<'a>) {
        let resources = page.resources();
        let page_group = page.raw().get::<Dict<'a>>(b"Group");
        let painted = if page_group.is_some()
            || !resources.x_objects.is_empty()
            || !resources.patterns.is_empty()
            || !resources.fonts.is_empty()
            || !resources.ext_g_states.is_empty()
            || !resources.shadings.is_empty()
            || !resources.properties.is_empty()
            || !resources.color_spaces.is_empty()
        {
            self.scan_ops(page.typed_operations(), resources, GState::default(), 0)
        } else {
            Painted::default()
        };
        if let Some(group) = page_group {
            let knockout = group.get::<bool>(b"K") == Some(true);
            if knockout || painted.composited {
                self.findings.group_uncomposited = true;
            }
        }
        self.annotations(page, resources, 0);
    }

    fn annotations(&mut self, page: &PdfPage<'a>, page_resources: &Resources<'a>, depth: usize) {
        let Some(annots) = page.raw().get::<Array<'a>>(b"Annots") else {
            return;
        };
        for object in annots.iter::<Object<'a>>() {
            if self.findings.truncated.is_some() || !self.charge() {
                return;
            }
            let Some(annot) = object.into_dict() else {
                return;
            };
            if crate::reading::marks::hidden(&annot) {
                continue;
            }
            let content = crate::reading::marks::is_content_with(&annot, &mut || self.charge());
            if self.findings.truncated.is_some() {
                return;
            }
            match appearance(&annot) {
                Appearance::Drawn(stream) => {
                    if annot.get::<Rect>(b"Rect").is_some() {
                        let _ = self.form(&stream, page_resources, GState::default(), depth + 1);
                    } else if content {
                        self.findings.annotations += 1;
                    }
                }
                Appearance::Unresolved | Appearance::None => {
                    if content {
                        self.findings.annotations += 1;
                    }
                }
            }
        }
    }

    /// Scan one form XObject; answers what its content painted. A form that is itself a
    /// transparency group is named when the engine cannot composite it as stated, and its content
    /// is scanned with alpha and blend reset.
    fn form(
        &mut self,
        stream: &Stream<'a>,
        caller_resources: &Resources<'a>,
        inherited: GState<'a>,
        depth: usize,
    ) -> Painted {
        if !self.ocg.visible() || !self.enter(depth) {
            return Painted::default();
        }
        let dict = stream.dict();
        if dict.get::<[f32; 4]>(b"BBox").is_none() {
            return Painted::default();
        }
        let Ok(decoded) = stream.decoded_data() else {
            return Painted::default();
        };
        let has_oc = self.xobject_oc(dict);
        if !self.ocg.visible() {
            if has_oc {
                self.ocg.end();
            }
            return Painted::default();
        }
        let id = path_id(dict);
        if self.on_path(id) {
            self.findings.truncated = Some(Bound::Depth);
            if has_oc {
                self.ocg.end();
            }
            return Painted::default();
        }
        let own = dict.get::<Dict<'a>>(b"Resources").map(Resources::new);
        let resources = own.as_ref().unwrap_or(caller_resources);
        let group = dict.get::<Dict<'a>>(b"Group");
        let soft_mask = inherited.soft_mask.clone();
        self.path.push(id);
        let painted = if inherited.shape {
            let content = if group.is_some() {
                inherited.group_content()
            } else {
                inherited
            };
            self.scan_ops(TypedIter::new(decoded.as_ref()), resources, content, depth)
        } else if let Some(group) = group {
            let inner = self.scan_ops(
                TypedIter::new(decoded.as_ref()),
                resources,
                inherited.group_content(),
                depth,
            );
            let non_isolated = group.get::<bool>(b"I") != Some(true);
            let knockout = group.get::<bool>(b"K") == Some(true);
            let composited = inner.any() && (inherited.blend || inherited.fill_alpha < 1.0);
            if non_isolated || knockout || inner.composited {
                self.findings.group_uncomposited = true;
            }
            if let Some(mask) = soft_mask {
                self.scan_soft_mask(&mask, depth);
            }
            Painted::under(inner.fill, inner.stroke, composited)
        } else {
            self.scan_ops(
                TypedIter::new(decoded.as_ref()),
                resources,
                inherited,
                depth,
            )
        };
        self.path.pop();
        if has_oc {
            self.ocg.end();
        }
        painted
    }

    fn scan_soft_mask(&mut self, mask: &SoftMask<'a>, depth: usize) {
        let id = path_id(mask.stream.dict());
        if self.masks.contains(&id) {
            return;
        }
        let visible = self.ocg.visible();
        let fresh = self.ocg.fresh();
        let outer = std::mem::replace(&mut self.ocg, fresh);
        let _ = self.form(&mask.stream, &mask.resources, GState::default(), depth + 2);
        self.ocg = outer;
        if visible && self.findings.truncated.is_none() {
            self.masks.insert(id);
        }
    }

    fn paint_soft_mask(&mut self, state: &GState<'a>, depth: usize) {
        if let Some(mask) = &state.soft_mask {
            self.scan_soft_mask(mask, depth);
        }
    }

    /// Scan one tiling pattern's content; answers what its content painted. A tiling pattern
    /// resolves only its own resources, as the interpreter does; an uncoloured one draws through a
    /// stencil device that takes the outer paint and alpha.
    fn pattern(&mut self, stream: &Stream<'a>, stencil: bool, depth: usize) -> Painted {
        if !self.enter(depth) {
            return Painted::default();
        }
        let dict = stream.dict();
        let id = path_id(dict);
        if self.on_path(id) {
            self.findings.truncated = Some(Bound::Depth);
            return Painted::default();
        }
        let Ok(decoded) = stream.decoded_data() else {
            return Painted::default();
        };
        let resources = Resources::new(dict.get::<Dict<'a>>(b"Resources").unwrap_or_default());
        let state = GState {
            shape: stencil,
            ..GState::default()
        };
        self.path.push(id);
        let fresh = self.ocg.fresh();
        let outer = std::mem::replace(&mut self.ocg, fresh);
        let painted = self.scan_ops(TypedIter::new(decoded.as_ref()), &resources, state, depth);
        self.ocg = outer;
        self.path.pop();
        painted
    }

    fn shape_glyph(&mut self, data: &[u8]) -> (bool, usize) {
        let mut ops = TypedIter::new(data);
        let mut charged = 0;
        while let Some(instruction) = ops.next() {
            if self.findings.truncated.is_some() || !self.charge() {
                break;
            }
            charged += 1;
            match instruction {
                TypedInstruction::ShapeGlyph(_) => return (true, charged),
                TypedInstruction::ColorGlyph(_) => return (false, charged),
                _ => {}
            }
        }
        (true, charged)
    }

    /// Scan one Type3 glyph procedure; answers whether it is a shape glyph and what it painted.
    fn procedure(
        &mut self,
        stream: &Stream<'a>,
        caller_resources: &Resources<'a>,
        inherited: GState<'a>,
        depth: usize,
    ) -> (bool, Painted) {
        if !self.enter(depth) {
            return (false, Painted::default());
        }
        let dict = stream.dict();
        let id = path_id(dict);
        if self.on_path(id) {
            self.findings.truncated = Some(Bound::Depth);
            return (false, Painted::default());
        }
        let Ok(decoded) = stream.decoded_data() else {
            return (false, Painted::default());
        };
        let own = dict.get::<Dict<'a>>(b"Resources").map(Resources::new);
        let resources = own.as_ref().unwrap_or(caller_resources);
        let (shape, charged) = self.shape_glyph(decoded.as_ref());
        if self.findings.truncated.is_some() {
            return (shape, Painted::default());
        }
        let mut state = inherited;
        state.shape = shape;
        self.path.push(id);
        let fresh = self.ocg.fresh();
        let outer = std::mem::replace(&mut self.ocg, fresh);
        let painted = self.scan_ops_skipping(
            TypedIter::new(decoded.as_ref()),
            resources,
            state,
            depth,
            charged,
        );
        self.ocg = outer;
        self.path.pop();
        (shape, painted)
    }

    fn show(
        &mut self,
        state: &GState<'a>,
        bytes: &[u8],
        resources: &Resources<'a>,
        depth: usize,
    ) -> Painted {
        let (fill, stroke) = text_uses(state.text_mode);
        if bytes.is_empty() || (!fill && !stroke) || !self.ocg.visible() {
            return Painted::default();
        }
        let font = state.font.clone();
        if matches!(font, TextFont::Unset)
            || matches!(font, TextFont::Fallback) && !fallback_draws(bytes)
        {
            return Painted::default();
        }
        let TextFont::Type3(font) = font else {
            self.paint_soft_mask(state, depth);
            return self.paint_both(state, fill, stroke, depth);
        };
        let Some(char_procs) = font.dict.get::<Dict<'a>>(b"CharProcs") else {
            return Painted::default();
        };
        let own = font.resources();
        let font_resources = own.as_ref().unwrap_or(resources);
        let glyph_state = state.glyph_content();
        let mut painted = Painted::default();
        let mut shape_ink = false;
        for &code in bytes {
            if self.findings.truncated.is_some() || !self.charge() {
                break;
            }
            let Some(name) = font.name(code) else {
                continue;
            };
            let Some(stream) = char_procs.get::<Stream<'a>>(name.as_bytes()) else {
                continue;
            };
            let (shape, glyph) =
                self.procedure(&stream, font_resources, glyph_state.clone(), depth + 1);
            shape_ink |= shape && glyph.outer_paint;
            painted.merge(glyph);
        }
        if shape_ink {
            self.paint_soft_mask(state, depth);
            painted.merge(self.paint_both(state, fill, stroke, depth));
        }
        painted.outer_paint = false;
        painted
    }

    fn shown<'b>(
        &mut self,
        instruction: &TypedInstruction<'_, 'b>,
        state: &GState<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> Painted {
        match instruction {
            TypedInstruction::ShowText(show) => {
                self.show(state, show.0.as_bytes(), resources, depth)
            }
            TypedInstruction::NextLineAndShowText(show) => {
                self.show(state, show.0.as_bytes(), resources, depth)
            }
            TypedInstruction::ShowTextWithParameters(show) => {
                self.show(state, show.2.as_bytes(), resources, depth)
            }
            TypedInstruction::ShowTexts(show) => {
                let mut painted = Painted::default();
                for item in show.0.iter::<Object<'b>>() {
                    if self.findings.truncated.is_some() || !self.charge() {
                        break;
                    }
                    if let Object::String(text) = item {
                        painted.merge(self.show(state, text.as_bytes(), resources, depth));
                    }
                }
                painted
            }
            _ => Painted::default(),
        }
    }

    fn xobject(
        &mut self,
        name: &Name<'_>,
        state: &GState<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> Painted {
        if !self.ocg.visible() {
            return Painted::default();
        }
        if let Some(reference) = resources.x_objects.get_ref(name) {
            let object = ObjectIdentifier::from(reference);
            if self.path.iter().any(|entry| entry.object == Some(object)) {
                self.findings.truncated = Some(Bound::Depth);
                return Painted::default();
            }
        }
        let Some(stream) = resources.get_x_object(name) else {
            return Painted::default();
        };
        let subtype = stream.dict().get::<Name<'a>>(b"Subtype");
        if subtype.as_ref().is_some_and(|name| name.as_str() == "Form") {
            return self.form(&stream, resources, state.clone(), depth + 1);
        }
        if subtype
            .as_ref()
            .is_some_and(|name| name.as_str() == "Image")
        {
            return self.image(&stream, state, resources, depth);
        }
        Painted::default()
    }

    fn image(
        &mut self,
        stream: &Stream<'_>,
        state: &GState<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> Painted {
        if !self.ocg.visible() {
            return Painted::default();
        }
        let has_oc = self.xobject_oc(stream.dict());
        let visible = self.ocg.visible();
        if has_oc {
            self.ocg.end();
        }
        if state.shape && !image_is_stencil(stream) {
            return Painted::default();
        }
        if !visible || !self.image_drawable(stream, resources, depth) {
            return Painted::default();
        }
        if !state.shape && !image_has_mask(stream) {
            self.paint_soft_mask(state, depth);
        }
        if state.shape {
            return Painted::ink(state.blend);
        }
        Painted::under(true, false, state.composited(true, false))
    }

    fn xobject_oc(&mut self, dict: &Dict<'_>) -> bool {
        let Some(oc_dict) = dict.get::<Dict<'_>>(b"OC") else {
            return false;
        };
        if let Some(reference) = dict.get_ref(b"OC") {
            self.begin_ocg(&oc_dict, reference.into());
        } else {
            self.begin_ocmd(&oc_dict);
        }
        true
    }

    fn scan_ops<'b>(
        &mut self,
        ops: TypedIter<'b>,
        resources: &Resources<'a>,
        initial: GState<'a>,
        depth: usize,
    ) -> Painted {
        self.scan_ops_skipping(ops, resources, initial, depth, 0)
    }

    fn scan_ops_skipping<'b>(
        &mut self,
        mut ops: TypedIter<'b>,
        resources: &Resources<'a>,
        initial: GState<'a>,
        depth: usize,
        mut skip: usize,
    ) -> Painted {
        let mut states = vec![initial];
        let mut painted = Painted::default();
        while let Some(instruction) = ops.next() {
            if self.findings.truncated.is_some() || (skip == 0 && !self.charge()) {
                break;
            }
            skip = skip.saturating_sub(1);
            if let Some(state) = states.last_mut()
                && self.apply_color(&instruction, state, resources, depth)
            {
                continue;
            }
            match &instruction {
                TypedInstruction::SaveState(_) => {
                    states.push(states.last().expect("the base state").clone());
                }
                TypedInstruction::RestoreState(_) => {
                    if states.len() > 1 {
                        states.pop();
                    }
                }
                TypedInstruction::SetGraphicsState(state) => {
                    if let Some(ext) = resources.get_ext_g_state(state.0) {
                        let current = states.last_mut().expect("the base state");
                        self.apply_ext_g_state(current, &ext, resources, depth);
                    }
                }
                TypedInstruction::TextFont(font) => {
                    let parsed = resources
                        .get_font(font.0)
                        .map_or(TextFont::Fallback, |dict| self.font(dict));
                    states.last_mut().expect("the base state").font = parsed;
                }
                TypedInstruction::TextRenderingMode(mode) => {
                    states.last_mut().expect("the base state").text_mode =
                        text_mode(mode.0.as_i64());
                }
                TypedInstruction::BeginMarkedContentWithProperties(bdc) => {
                    self.marked_content(bdc.1, resources);
                }
                TypedInstruction::BeginMarkedContent(_) => self.ocg.begin_marked(),
                TypedInstruction::EndMarkedContent(_) => self.ocg.end(),
                TypedInstruction::ShowText(_) | TypedInstruction::ShowTexts(_) => {
                    let state = states.last_mut().expect("the base state");
                    if matches!(state.font, TextFont::Unset) {
                        state.font = TextFont::Fallback;
                    }
                    let state = state.clone();
                    painted.merge(self.shown(&instruction, &state, resources, depth));
                }
                TypedInstruction::NextLineAndShowText(_)
                | TypedInstruction::ShowTextWithParameters(_) => {
                    let state = states.last().expect("the base state").clone();
                    painted.merge(self.shown(&instruction, &state, resources, depth));
                }
                TypedInstruction::Shading(shading) => {
                    if self.ocg.visible()
                        && let Some(object) = resources.get_shading(shading.0)
                        && self.shading_valid(&object, depth)
                    {
                        let state = states.last().expect("the base state");
                        self.paint_soft_mask(state, depth);
                        if state.shape {
                            painted.merge(Painted::ink(state.blend));
                        } else {
                            painted.merge(Painted::under(
                                true,
                                false,
                                state.composited(true, false),
                            ));
                        }
                    }
                }
                TypedInstruction::InlineImage(image) => {
                    let state = states.last().expect("the base state").clone();
                    painted.merge(self.image(image.0, &state, resources, depth));
                }
                TypedInstruction::XObject(xobject) => {
                    let state = states.last().expect("the base state").clone();
                    painted.merge(self.xobject(xobject.0, &state, resources, depth));
                }
                other => {
                    let state = states.last().expect("the base state");
                    painted.merge(self.paint(other, state, depth));
                }
            }
        }
        painted
    }

    fn marked_content(&mut self, operand: &Object<'_>, resources: &Resources<'a>) {
        let named = operand.clone().into_name().and_then(|name| {
            let reference = resources.properties.get_ref(name.as_ref())?;
            let properties = resources
                .properties
                .get::<Dict<'a>>(name)
                .unwrap_or_default();
            Some((properties, reference))
        });
        if let Some((properties, reference)) = named {
            self.begin_ocg(&properties, reference.into());
        } else if let Some((properties, _)) = dict_or_stream(operand)
            && let Some(reference) = properties.get_ref(b"OC")
        {
            let properties = properties.get::<Dict<'_>>(b"OC").unwrap_or_default();
            self.begin_ocg(&properties, reference.into());
        } else {
            self.ocg.begin_marked();
        }
    }

    fn apply_color(
        &mut self,
        instruction: &TypedInstruction<'_, '_>,
        state: &mut GState<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> bool {
        match instruction {
            TypedInstruction::NonStrokeColorNamed(color) => {
                let pattern = color
                    .1
                    .and_then(|name| self.pattern_kind(resources, name, depth));
                state.fill_pattern.set_pattern(pattern);
            }
            TypedInstruction::StrokeColorNamed(color) => {
                let pattern = color
                    .1
                    .and_then(|name| self.pattern_kind(resources, name, depth));
                state.stroke_pattern.set_pattern(pattern);
            }
            TypedInstruction::ColorSpaceNonStroke(color) => {
                let pattern_space = self.is_pattern_color_space(resources, color.0);
                state.fill_pattern.set_color_space(pattern_space);
            }
            TypedInstruction::NonStrokeColor(_) => {
                state.fill_pattern.set_pattern(None);
            }
            TypedInstruction::NonStrokeColorDeviceGray(_)
            | TypedInstruction::NonStrokeColorDeviceRgb(_)
            | TypedInstruction::NonStrokeColorCmyk(_) => {
                state.fill_pattern.set_color_space(false);
            }
            TypedInstruction::ColorSpaceStroke(color) => {
                let pattern_space = self.is_pattern_color_space(resources, color.0);
                state.stroke_pattern.set_color_space(pattern_space);
            }
            TypedInstruction::StrokeColor(_) => {
                state.stroke_pattern.set_pattern(None);
            }
            TypedInstruction::StrokeColorDeviceGray(_)
            | TypedInstruction::StrokeColorDeviceRgb(_)
            | TypedInstruction::StrokeColorCmyk(_) => {
                state.stroke_pattern.set_color_space(false);
            }
            _ => return false,
        }
        true
    }

    fn paint(
        &mut self,
        instruction: &TypedInstruction<'_, '_>,
        state: &GState<'a>,
        depth: usize,
    ) -> Painted {
        if !self.ocg.visible() || !paints(instruction) {
            return Painted::default();
        }
        if state.shape {
            self.paint_soft_mask(state, depth);
            return Painted::ink(state.blend);
        }
        self.paint_soft_mask(state, depth);
        let (fill, stroke) = paint_uses(instruction);
        self.paint_both(state, fill, stroke, depth)
    }

    fn paint_both(
        &mut self,
        state: &GState<'a>,
        fill: bool,
        stroke: bool,
        depth: usize,
    ) -> Painted {
        let mut painted = Painted::default();
        if fill {
            painted.merge(self.paint_use(state, &state.fill_pattern, true, false, depth));
        }
        if stroke {
            painted.merge(self.paint_use(state, &state.stroke_pattern, false, true, depth));
        }
        painted
    }

    fn paint_use(
        &mut self,
        state: &GState<'a>,
        paint: &PaintPattern<'a>,
        fill: bool,
        stroke: bool,
        depth: usize,
    ) -> Painted {
        let composited = state.composited(fill, stroke);
        match &paint.pattern {
            Some(PatternKind::Tiling { stream, stencil }) => {
                let inner = self.pattern(stream, *stencil, depth + 1);
                if inner.any() {
                    Painted::under(fill, stroke, composited || inner.composited)
                } else {
                    Painted::default()
                }
            }
            Some(PatternKind::Shading) => Painted::under(fill, stroke, composited),
            None if !paint.pattern_space => Painted::under(fill, stroke, composited),
            _ => Painted::default(),
        }
    }

    fn pattern_kind(
        &mut self,
        resources: &Resources<'a>,
        name: &Name<'_>,
        depth: usize,
    ) -> Option<PatternKind<'a>> {
        match resources.get_pattern(name)? {
            Object::Stream(stream) => tiling_pattern(stream)
                .map(|(stream, stencil)| PatternKind::Tiling { stream, stencil }),
            Object::Dict(dict) => {
                let shading = dict.get::<Object<'a>>(b"Shading")?;
                self.shading_valid(&shading, depth)
                    .then_some(PatternKind::Shading)
            }
            _ => None,
        }
    }

    fn soft_mask(
        &mut self,
        dict: &Dict<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> Option<SoftMask<'a>> {
        let stream = dict.get::<Stream<'a>>(b"G")?;
        let group = stream.dict();
        if stream.decoded_data().is_err() || group.get::<[f32; 4]>(b"BBox").is_none() {
            return None;
        }
        match dict.get::<Name<'a>>(b"S")?.as_str() {
            "Luminosity" => {
                let group_dict = group.get::<Dict<'a>>(b"Group")?;
                let color_space = group_dict.get::<Object<'a>>(b"CS")?;
                self.color_space_components(&color_space, depth + 1)?;
            }
            "Alpha" => {}
            _ => return None,
        }
        Some(SoftMask {
            stream,
            resources: resources.clone(),
        })
    }

    fn apply_ext_g_state(
        &mut self,
        state: &mut GState<'a>,
        ext: &Dict<'a>,
        resources: &Resources<'a>,
        depth: usize,
    ) {
        if let Some(mode) = ext.get::<Object<'a>>(b"BM") {
            state.blend = self.blend_is_non_normal(&mode);
        }
        if let Some(alpha) = ext.get::<f32>(b"CA") {
            state.stroke_alpha = alpha;
        }
        if let Some(alpha) = ext.get::<f32>(b"ca") {
            state.fill_alpha = alpha;
        }
        if let Some(object) = ext.get::<Object<'a>>(b"SMask") {
            match object {
                Object::Name(name) if name.as_str() == "None" => state.soft_mask = None,
                Object::Name(_) => {}
                Object::Dict(dict) => {
                    state.soft_mask = self.soft_mask(&dict, resources, depth);
                }
                _ => state.soft_mask = None,
            }
        }
        if let Some(array) = ext.get::<Array<'a>>(b"Font") {
            let mut iter = array.iter::<Object<'a>>();
            if self.charge()
                && let Some(font_dict) = iter.next().and_then(Object::into_dict)
                && self.charge()
                && iter.next().and_then(Object::into_number).is_some()
            {
                state.font = self.font(font_dict);
            }
        }
    }

    fn blend_is_non_normal(&mut self, object: &Object<'_>) -> bool {
        match object {
            Object::Name(name) => blend_mode(name.as_str()).unwrap_or(false),
            Object::Array(array) => {
                for object in array.iter::<Object<'_>>() {
                    if self.findings.truncated.is_some() || !self.charge() {
                        return false;
                    }
                    let Object::Name(name) = object else {
                        return false;
                    };
                    if let Some(non_normal) = blend_mode(name.as_str()) {
                        return non_normal;
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn is_pattern_color_space(&mut self, resources: &Resources<'a>, name: &Name<'_>) -> bool {
        if name.as_str() == "Pattern" {
            return true;
        }
        match resources.get_color_space(name) {
            Some(Object::Name(name)) => name.as_str() == "Pattern",
            Some(Object::Array(array)) => {
                if self.findings.truncated.is_some() || !self.charge() {
                    return false;
                }
                array.iter::<Object<'_>>().next().is_some_and(
                    |object| matches!(object, Object::Name(name) if name.as_str() == "Pattern"),
                )
            }
            _ => false,
        }
    }

    fn shading_valid(&mut self, object: &Object<'a>, depth: usize) -> bool {
        let Some((dict, stream)) = dict_or_stream(object) else {
            return false;
        };
        let Some(kind) = dict.get::<u8>(b"ShadingType") else {
            return false;
        };
        let Some(color_space) = dict.get::<Object<'a>>(b"ColorSpace") else {
            return false;
        };
        let Some(components) = self.color_space_components(&color_space, depth + 1) else {
            return false;
        };
        match kind {
            1 => self.shading_function(dict, components),
            2 => {
                let Some(coords) = dict.get::<[f32; 4]>(b"Coords") else {
                    return false;
                };
                if nearly_zero(coords[0] - coords[2]) && nearly_zero(coords[1] - coords[3]) {
                    return false;
                }
                self.shading_function(dict, components)
            }
            3 => {
                let Some(coords) = dict.get::<[f32; 6]>(b"Coords") else {
                    return false;
                };
                if nearly_zero(coords[0] - coords[3])
                    && nearly_zero(coords[1] - coords[4])
                    && nearly_zero(coords[2] - coords[5])
                {
                    return false;
                }
                self.shading_function(dict, components)
            }
            4..=7 => self.mesh_shading(dict, stream, kind, components),
            _ => false,
        }
    }

    fn shading_function(&mut self, dict: &Dict<'a>, components: u8) -> bool {
        if let Some(array) = dict.get::<Array<'a>>(b"Function") {
            let mut functions = Vec::new();
            for object in array.iter::<Object<'a>>() {
                if !self.charge() {
                    return false;
                }
                let Some(function) = Function::new(&object) else {
                    return false;
                };
                functions.push(function);
            }
            functions.len() == usize::from(components)
                && functions.iter().all(|function| function.num_outputs() == 1)
        } else if let Some(object) = dict.get::<Object<'a>>(b"Function") {
            Function::new(&object).is_some()
        } else {
            false
        }
    }

    fn mesh_bits(&mut self, reader: &mut BitReader<'_>, bits: u8) -> Option<u32> {
        if !self.charge() {
            return None;
        }
        reader.read(bits)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "the interpreter interpolates the same bit sample as f32"
    )]
    fn mesh_point(
        &mut self,
        reader: &mut BitReader<'_>,
        bits: u8,
        decode: &[f32; 4],
    ) -> Option<(f32, f32)> {
        let x = self.mesh_bits(reader, bits)?;
        let y = self.mesh_bits(reader, bits)?;
        let max = 2.0_f32.powi(i32::from(bits)) - 1.0;
        Some((
            decode[0] + x as f32 * (decode[1] - decode[0]) / max,
            decode[2] + y as f32 * (decode[3] - decode[2]) / max,
        ))
    }

    fn mesh_colors(
        &mut self,
        reader: &mut BitReader<'_>,
        bits: u8,
        components: usize,
        corners: usize,
    ) -> bool {
        for _ in 0..components.saturating_mul(corners) {
            if self.mesh_bits(reader, bits).is_none() {
                return false;
            }
        }
        true
    }

    fn mesh_vertex(
        &mut self,
        reader: &mut BitReader<'_>,
        bpf: u8,
        bits_coord: u8,
        bits_comp: u8,
        color_components: usize,
        bounds: &[f32; 4],
    ) -> Option<(f32, f32)> {
        self.mesh_bits(reader, bpf)?;
        let point = self.mesh_point(reader, bits_coord, bounds)?;
        if !self.mesh_colors(reader, bits_comp, color_components, 1) {
            return None;
        }
        reader.align();
        Some(point)
    }

    fn mesh_decode(&mut self, dict: &Dict<'a>) -> Option<(usize, [f32; 4])> {
        let decode = dict.get::<Array<'a>>(b"Decode")?;
        let mut values = Vec::new();
        for value in decode.iter::<f32>() {
            if !self.charge() {
                return None;
            }
            values.push(value);
        }
        if values.len() < 4 {
            return None;
        }
        Some((values.len(), [values[0], values[1], values[2], values[3]]))
    }

    fn mesh_shading(
        &mut self,
        dict: &Dict<'a>,
        stream: Option<&Stream<'a>>,
        kind: u8,
        components: u8,
    ) -> bool {
        let Some(stream) = stream else {
            return false;
        };
        let Ok(decoded) = stream.decoded_data() else {
            return false;
        };
        let Some(bits_coord) = dict.get::<u8>(b"BitsPerCoordinate") else {
            return false;
        };
        let Some(bits_comp) = dict.get::<u8>(b"BitsPerComponent") else {
            return false;
        };
        let bits_flag = if kind == 5 {
            None
        } else {
            let Some(bits) = dict.get::<u8>(b"BitsPerFlag") else {
                return false;
            };
            Some(bits)
        };
        let vertices_per_row = if kind == 5 {
            let Some(rows) = dict.get::<u32>(b"VerticesPerRow") else {
                return false;
            };
            if rows < 2 {
                return false;
            }
            Some(rows)
        } else {
            None
        };
        let Some((count, bounds)) = self.mesh_decode(dict) else {
            return false;
        };
        let has_function = self.shading_function(dict, components);
        let color_components = if has_function {
            if count < 6 {
                return false;
            }
            1
        } else {
            if count < 4 + 2 * usize::from(components) {
                return false;
            }
            (count - 4) / 2
        };
        match kind {
            4 => {
                let Some(bpf) = bits_flag else {
                    return false;
                };
                self.free_form_mesh(
                    decoded.as_ref(),
                    bpf,
                    bits_coord,
                    bits_comp,
                    color_components,
                    bounds,
                )
            }
            5 => {
                let Some(rows) = vertices_per_row else {
                    return false;
                };
                self.lattice_mesh(
                    decoded.as_ref(),
                    bits_coord,
                    bits_comp,
                    color_components,
                    rows,
                    bounds,
                )
            }
            6 | 7 => {
                let Some(bpf) = bits_flag else {
                    return false;
                };
                self.patch_mesh(
                    decoded.as_ref(),
                    bpf,
                    bits_coord,
                    bits_comp,
                    color_components,
                    if kind == 6 { 12 } else { 16 },
                    bounds,
                )
            }
            _ => false,
        }
    }

    fn free_form_mesh(
        &mut self,
        data: &[u8],
        bpf: u8,
        bits_coord: u8,
        bits_comp: u8,
        color_components: usize,
        bounds: [f32; 4],
    ) -> bool {
        let mut reader = BitReader::new(data);
        let (mut a, mut b, mut c) = (None, None, None);
        let mut triangles = 0_usize;
        while let Some(flag) = self.mesh_bits(&mut reader, bpf) {
            let Some(first) = self.mesh_point(&mut reader, bits_coord, &bounds) else {
                break;
            };
            if !self.mesh_colors(&mut reader, bits_comp, color_components, 1) {
                break;
            }
            reader.align();
            match flag {
                0 => {
                    let Some(second) = self.mesh_vertex(
                        &mut reader,
                        bpf,
                        bits_coord,
                        bits_comp,
                        color_components,
                        &bounds,
                    ) else {
                        return false;
                    };
                    let Some(third) = self.mesh_vertex(
                        &mut reader,
                        bpf,
                        bits_coord,
                        bits_comp,
                        color_components,
                        &bounds,
                    ) else {
                        return false;
                    };
                    a = Some(first);
                    b = Some(second);
                    c = Some(third);
                }
                1 => {
                    let (Some(prev_b), Some(prev_c)) = (b, c) else {
                        return false;
                    };
                    a = Some(prev_b);
                    b = Some(prev_c);
                    c = Some(first);
                }
                2 => {
                    let Some(prev_c) = c else {
                        return false;
                    };
                    b = Some(prev_c);
                    c = Some(first);
                }
                _ => {
                    if a.is_none() || b.is_none() || c.is_none() {
                        return false;
                    }
                }
            }
            let (Some(pa), Some(pb), Some(pc)) = (a, b, c) else {
                return false;
            };
            if !nearly_same(pa, pb) && !nearly_same(pb, pc) {
                triangles += 1;
            }
            if !self.charge() {
                return false;
            }
        }
        self.findings.truncated.is_none() && triangles > 0
    }

    fn lattice_mesh(
        &mut self,
        data: &[u8],
        bits_coord: u8,
        bits_comp: u8,
        color_components: usize,
        vertices_per_row: u32,
        bounds: [f32; 4],
    ) -> bool {
        let mut reader = BitReader::new(data);
        let mut rows = 0_usize;
        'outer: loop {
            for _ in 0..vertices_per_row {
                if self.mesh_point(&mut reader, bits_coord, &bounds).is_none()
                    || !self.mesh_colors(&mut reader, bits_comp, color_components, 1)
                {
                    break 'outer;
                }
                reader.align();
            }
            rows += 1;
            if !self.charge() {
                return false;
            }
        }
        self.findings.truncated.is_none() && rows >= 2
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a mesh patch carries the interpreter's coordinate, colour and flag fields"
    )]
    fn patch_mesh(
        &mut self,
        data: &[u8],
        bpf: u8,
        bits_coord: u8,
        bits_comp: u8,
        color_components: usize,
        control_points: usize,
        bounds: [f32; 4],
    ) -> bool {
        let mut reader = BitReader::new(data);
        let mut previous = false;
        let mut patches = 0_usize;
        while let Some(flag) = self.mesh_bits(&mut reader, bpf) {
            let (points, corners) = match flag {
                0 => (control_points, 4),
                1..=3 => {
                    if !previous {
                        return false;
                    }
                    (control_points - 4, 2)
                }
                _ => break,
            };
            for _ in 0..points {
                if self.mesh_point(&mut reader, bits_coord, &bounds).is_none() {
                    return false;
                }
            }
            if !self.mesh_colors(&mut reader, bits_comp, color_components, corners) {
                return false;
            }
            previous = true;
            patches += 1;
            if !self.charge() {
                return false;
            }
        }
        self.findings.truncated.is_none() && patches > 0
    }

    fn color_space_components<'b>(&mut self, object: &Object<'b>, depth: usize) -> Option<u8> {
        if !self.depth_ok(depth) {
            return None;
        }
        let Object::Array(array) = object else {
            return match object {
                Object::Name(name) => color_space_name(name.as_str()),
                _ => None,
            };
        };
        let mut iter = array.flex_iter();
        let name = self.charged(|| iter.next::<Name<'b>>())?;
        match name.as_str() {
            "ICCBased" => {
                let stream = self.charged(|| iter.next::<Stream<'b>>())?;
                self.icc_components(&stream, depth)
            }
            "CalCMYK" | "DeviceCMYK" | "CMYK" => Some(4),
            "CalGray" => {
                let _ = self.charged(|| iter.next::<Dict<'b>>())?;
                Some(1)
            }
            "CalRGB" | "Lab" => {
                let _ = self.charged(|| iter.next::<Dict<'b>>())?;
                Some(3)
            }
            "DeviceRGB" | "RGB" => Some(3),
            "DeviceGray" | "G" => Some(1),
            "Indexed" | "I" => self.indexed_components(array, depth + 1),
            "Separation" => {
                let _ = self.charged(|| iter.next::<Name<'b>>())?;
                let alternate = self.charged(|| iter.next::<Object<'b>>())?;
                let _ = self.color_space_components(&alternate, depth + 1)?;
                let function = self.charged(|| iter.next::<Object<'b>>())?;
                Function::new(&function)?;
                Some(1)
            }
            "DeviceN" => {
                let names = self.charged(|| iter.next::<Array<'b>>())?;
                let mut count = 0_usize;
                for _ in names.iter::<Name<'b>>() {
                    if !self.charge() {
                        return None;
                    }
                    count += 1;
                }
                let components = u8::try_from(count).ok()?;
                if count == 0 || count > 32 {
                    return None;
                }
                let alternate = self.charged(|| iter.next::<Object<'b>>())?;
                let _ = self.color_space_components(&alternate, depth + 1)?;
                let function = self.charged(|| iter.next::<Object<'b>>())?;
                Function::new(&function)?;
                Some(components)
            }
            "Pattern" => {
                let base = self.charged(|| iter.next::<Object<'b>>());
                if self.findings.truncated.is_some() {
                    return None;
                }
                Some(
                    base.and_then(|base| self.color_space_components(&base, depth + 1))
                        .unwrap_or(3),
                )
            }
            _ => None,
        }
    }

    fn icc_components<'b>(&mut self, stream: &Stream<'b>, depth: usize) -> Option<u8> {
        let components = stream.dict().get::<usize>(b"N")?;
        if !self.charge() {
            return None;
        }
        let Ok(decoded) = stream.decoded_data() else {
            return None;
        };
        if self.icc_profile_valid(&decoded, components) {
            return u8::try_from(components).ok();
        }
        if self.findings.truncated.is_some() {
            return None;
        }
        if let Some(alternate) = stream.dict().get::<Object<'b>>(b"Alternate") {
            if let Some(found) = self.color_space_components(&alternate, depth + 1) {
                return Some(found);
            }
            if self.findings.truncated.is_some() {
                return None;
            }
        }
        match components {
            1 => Some(1),
            3 => Some(3),
            4 => Some(4),
            _ => None,
        }
    }

    fn icc_profile_valid(&mut self, data: &[u8], components: usize) -> bool {
        if data.len() < 132 || &data[36..40] != b"acsp" {
            return false;
        }
        if !matches!(data[8], 2..=4)
            || !matches!(
                &data[12..16],
                b"scnr" | b"mntr" | b"prtr" | b"link" | b"spac" | b"abst" | b"nmcl"
            )
        {
            return false;
        }
        let space = &data[16..20];
        let matches = match components {
            1 => space == b"GRAY",
            3 => space == b"RGB " || space == b"Lab ",
            4 => space == b"CMYK",
            _ => false,
        };
        if !matches {
            return false;
        }
        let tags = u32::from_be_bytes(data[128..132].try_into().unwrap_or_default()) as usize;
        let Some(end) = tags.checked_mul(12).and_then(|size| size.checked_add(132)) else {
            return false;
        };
        if tags == 0 || end > data.len() {
            return false;
        }
        for tag in data[132..end].as_chunks::<12>().0 {
            if !self.charge() {
                return false;
            }
            let offset = u32::from_be_bytes(tag[4..8].try_into().unwrap_or_default()) as usize;
            let size = u32::from_be_bytes(tag[8..12].try_into().unwrap_or_default()) as usize;
            if offset
                .checked_add(size)
                .is_none_or(|tag_end| tag_end > data.len())
            {
                return false;
            }
        }
        true
    }

    fn indexed_components<'b>(&mut self, array: &Array<'b>, depth: usize) -> Option<u8> {
        let mut iter = array.flex_iter();
        let _ = self.charged(|| iter.next::<Name<'b>>())?;
        let base = self.charged(|| iter.next::<Object<'b>>())?;
        let components = self.color_space_components(&base, depth + 1)?;
        let hival = self.charged(|| iter.next::<u32>())?.min(u32::from(u8::MAX)) as usize;
        let length = if let Some(stream) = self.charged(|| iter.next::<Stream<'b>>()) {
            if !self.charge() {
                return None;
            }
            stream.decoded_data().ok()?.len()
        } else {
            self.charged(|| iter.next::<hayro_current::hayro_syntax::object::String<'b>>())?
                .as_bytes()
                .len()
        };
        ((hival + 1).checked_mul(usize::from(components))? <= length).then_some(1)
    }

    fn image_drawable(
        &mut self,
        stream: &Stream<'_>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> bool {
        let dict = stream.dict();
        let Some((width, height, bpc)) = image_geometry(dict) else {
            return false;
        };
        if image_is_stencil(stream) {
            return mask_decodes(stream);
        }
        let (is_indexed, components) = self.image_color_space(dict, resources, depth);
        let Some(components) = components else {
            return false;
        };
        image_mask_valid(dict)
            && image_stream_decodes(stream, width, height, bpc, is_indexed, components)
    }

    fn image_color_space(
        &mut self,
        dict: &Dict<'_>,
        resources: &Resources<'a>,
        depth: usize,
    ) -> (bool, Option<u8>) {
        let Some(object) = dict
            .get::<Object<'_>>(b"CS")
            .or_else(|| dict.get::<Object<'_>>(b"ColorSpace"))
        else {
            return (false, None);
        };
        let direct = self.color_space_components(&object, depth + 1);
        if direct.is_some() {
            return (self.is_indexed_color_space(&object), direct);
        }
        if let Object::Name(name) = &object
            && let Some(resolved) = resources.get_color_space(name)
        {
            let components = self.color_space_components(&resolved, depth + 1);
            return (self.is_indexed_color_space(&resolved), components);
        }
        (false, None)
    }

    fn is_indexed_color_space(&mut self, object: &Object<'_>) -> bool {
        match object {
            Object::Name(name) => matches!(name.as_str(), "Indexed" | "I"),
            Object::Array(array) => {
                if !self.charge() {
                    return false;
                }
                array
                    .iter::<Name<'_>>()
                    .next()
                    .is_some_and(|name| matches!(name.as_str(), "Indexed" | "I"))
            }
            _ => false,
        }
    }
}

fn image_geometry(dict: &Dict<'_>) -> Option<(u32, u32, Option<u8>)> {
    let width = dict
        .get::<u32>(b"W")
        .or_else(|| dict.get::<u32>(b"Width"))?;
    let height = dict
        .get::<u32>(b"H")
        .or_else(|| dict.get::<u32>(b"Height"))?;
    if width == 0 || height == 0 {
        return None;
    }
    let bpc = dict
        .get::<u8>(b"BPC")
        .or_else(|| dict.get::<u8>(b"BitsPerComponent"));
    if bpc.is_some_and(|bpc| !matches!(bpc, 1..=16)) {
        return None;
    }
    Some((width, height, bpc))
}

fn image_stream_decodes(
    stream: &Stream<'_>,
    width: u32,
    height: u32,
    bpc: Option<u8>,
    is_indexed: bool,
    components: u8,
) -> bool {
    let params = ImageDecodeParams {
        is_indexed,
        bpc,
        num_components: Some(components),
        target_dimension: Some((1, 1)),
        width,
        height,
    };
    stream
        .decoded_image(&params)
        .is_ok_and(|decoded| !decoded.data.is_empty())
}

fn mask_decodes(stream: &Stream<'_>) -> bool {
    let Some((width, height, bpc)) = image_geometry(stream.dict()) else {
        return false;
    };
    let params = ImageDecodeParams {
        is_indexed: false,
        bpc,
        num_components: Some(1),
        target_dimension: Some((1, 1)),
        width,
        height,
    };
    let Ok(decoded) = stream.decoded_image(&params) else {
        return false;
    };
    !decoded.data.is_empty() && (bpc != Some(16) || decoded.data.len() >= 2)
}

fn image_mask_valid<'a>(dict: &Dict<'a>) -> bool {
    if dict.get::<u8>(b"SMaskInData") == Some(1) {
        return true;
    }
    let mask = dict
        .get::<Stream<'a>>(b"SMask")
        .or_else(|| dict.get::<Stream<'a>>(b"Mask"));
    let Some(mask) = mask else {
        return true;
    };
    mask_decodes(&mask)
}

fn color_space_name(name: &str) -> Option<u8> {
    match name {
        "DeviceRGB" | "RGB" | "Pattern" => Some(3),
        "DeviceGray" | "G" => Some(1),
        "DeviceCMYK" | "CMYK" | "CalCMYK" => Some(4),
        _ => None,
    }
}

enum Appearance<'a> {
    None,
    Unresolved,
    Drawn(Stream<'a>),
}

fn appearance<'a>(annot: &Dict<'a>) -> Appearance<'a> {
    let Some(ap) = annot.get::<Dict<'a>>(b"AP") else {
        return Appearance::None;
    };
    let Some(stream) = appearance_stream(annot, &ap) else {
        return Appearance::Unresolved;
    };
    let dict = stream.dict();
    if stream.decoded_data().is_ok() && dict.get::<[f32; 4]>(b"BBox").is_some() {
        Appearance::Drawn(stream)
    } else {
        Appearance::Unresolved
    }
}

fn appearance_stream<'a>(annot: &Dict<'a>, ap: &Dict<'a>) -> Option<Stream<'a>> {
    match ap.get::<Object<'a>>(b"N")? {
        Object::Stream(stream) => Some(stream),
        Object::Dict(states) => annot
            .get::<Name<'a>>(b"AS")
            .and_then(|state| states.get::<Stream<'a>>(state.as_ref()))
            .or_else(|| states.get::<Stream<'a>>(b"Off")),
        _ => None,
    }
}

fn path_id(dict: &Dict<'_>) -> PathId {
    let data = dict.data();
    PathId {
        object: dict.obj_id(),
        data: (data.as_ptr().addr(), data.len()),
    }
}

/// The tolerance hayro uses when deciding a shading's coordinates coincide.
const NEARLY_ZERO: f32 = 1.0 / 256.0;

fn nearly_zero(value: f32) -> bool {
    value.abs() <= NEARLY_ZERO
}

fn nearly_same(a: (f32, f32), b: (f32, f32)) -> bool {
    nearly_zero(a.0 - b.0) && nearly_zero(a.1 - b.1)
}

fn tiling_pattern(stream: Stream<'_>) -> Option<(Stream<'_>, bool)> {
    let dict = stream.dict();
    let bbox = dict.get::<Rect>(b"BBox")?;
    let x_step = dict.get::<f32>(b"XStep")?;
    let y_step = dict.get::<f32>(b"YStep")?;
    let stencil = dict.get::<u8>(b"PaintType")? != 1;
    if nearly_zero(x_step) || nearly_zero(y_step) || bbox.width() * bbox.height() == 0.0 {
        return None;
    }
    Some((stream, stencil))
}

fn image_is_stencil(stream: &Stream<'_>) -> bool {
    let dict = stream.dict();
    dict.get::<bool>(b"IM")
        .or_else(|| dict.get::<bool>(b"ImageMask"))
        .unwrap_or(false)
}

fn image_has_mask(stream: &Stream<'_>) -> bool {
    let dict = stream.dict();
    dict.get::<Object<'_>>(b"SMask").is_some()
        || dict.get::<Object<'_>>(b"SMaskInData").is_some()
        || dict.get::<Object<'_>>(b"Mask").is_some()
}

fn fallback_draws(bytes: &[u8]) -> bool {
    bytes.is_ascii()
        && bytes
            .iter()
            .any(|&code| code >= 32 && BaseEncoding::Standard.name(code).is_some())
}

fn blend_mode(name: &str) -> Option<bool> {
    Some(match name {
        "Normal" => false,
        "Multiply" | "Screen" | "Overlay" | "Darken" | "Lighten" | "ColorDodge" | "ColorBurn"
        | "HardLight" | "SoftLight" | "Difference" | "Exclusion" | "Hue" | "Saturation"
        | "Color" | "Luminosity" => true,
        _ => return None,
    })
}

fn text_mode(value: i64) -> u8 {
    match value {
        1..=7 => u8::try_from(value).unwrap_or(0),
        _ => 0,
    }
}

fn text_uses(mode: u8) -> (bool, bool) {
    match mode {
        1 | 5 => (false, true),
        2 | 6 => (true, true),
        0 | 4 => (true, false),
        _ => (false, false),
    }
}

fn paints(instruction: &TypedInstruction<'_, '_>) -> bool {
    matches!(
        instruction,
        TypedInstruction::StrokePath(_)
            | TypedInstruction::CloseAndStrokePath(_)
            | TypedInstruction::FillPathNonZero(_)
            | TypedInstruction::FillPathNonZeroCompatibility(_)
            | TypedInstruction::FillPathEvenOdd(_)
            | TypedInstruction::FillAndStrokeNonZero(_)
            | TypedInstruction::FillAndStrokeEvenOdd(_)
            | TypedInstruction::CloseFillAndStrokeNonZero(_)
            | TypedInstruction::CloseFillAndStrokeEvenOdd(_)
    )
}

fn paint_uses(instruction: &TypedInstruction<'_, '_>) -> (bool, bool) {
    match instruction {
        TypedInstruction::StrokePath(_) | TypedInstruction::CloseAndStrokePath(_) => (false, true),
        TypedInstruction::FillPathNonZero(_)
        | TypedInstruction::FillPathNonZeroCompatibility(_)
        | TypedInstruction::FillPathEvenOdd(_) => (true, false),
        TypedInstruction::FillAndStrokeNonZero(_)
        | TypedInstruction::FillAndStrokeEvenOdd(_)
        | TypedInstruction::CloseFillAndStrokeNonZero(_)
        | TypedInstruction::CloseFillAndStrokeEvenOdd(_) => (true, true),
        _ => (false, false),
    }
}
