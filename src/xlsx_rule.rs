//! The canonical form of a workbook's conditional-format and data-validation rules: the one form
//! reading, fragments of a sheet and rendering all normalize a rule into, and the one fingerprint
//! the reader, writer and renderer compare rules by.

use quick_xml::events::{BytesRef, BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::names::{Scopes, uri_in_namespace};
use crate::operation::Failure;
use crate::support::{
    append_entity, attr, canonical_sqref, escaped_x_string_attribute, events, is_true, one_line,
    printed_x_string,
};
use crate::vocabulary::{
    canonical_word, vocabulary, xlsx_comparison_operators, xlsx_conditional_icon_default,
    xlsx_conditional_threshold_word, xlsx_data_bar_color_default,
};

/// The refusal a malformed rule walk answers: a rule element that never closes or cannot be read.
/// Like the package's malformed-part refusal, the input document's own state is the caller's to
/// fix, so the refusal is `usage`.
pub(crate) fn rule_malformed(name: &str) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_element_unclosed",
        &[("what", "the sheet part"), ("name", name)],
    ))
}

/// The vocabulary spelling of a comparison operator, trimmed, or `None` when it is not one.
pub(crate) fn canonical_comparison_operator(raw: &str) -> Option<&'static str> {
    canonical_word(xlsx_comparison_operators(), raw.trim())
}

/// The vocabulary's namespaces a rule of either family can be spelled in.
pub(crate) const RULE_NAMESPACE_KEYS: [&str; 3] = ["spreadsheetml", "x14", "xm"];

/// Whether `uri` is one the vocabulary states for a rule namespace.
pub(crate) fn is_rule_namespace(uri: &str) -> bool {
    RULE_NAMESPACE_KEYS
        .iter()
        .any(|key| uri_in_namespace(uri, key))
}

/// Whether `uri` is one of the extended rule namespaces.
fn is_extended_namespace(uri: &str) -> bool {
    ["x14", "xm"].iter().any(|key| uri_in_namespace(uri, key))
}

/// The namespace declarations in scope at a rule fragment, so the fragment parser resolves its
/// names as the worksheet's own walk did: the prefix the sheet root spells (used when a synthetic
/// part states no declaration for it) and each rule namespace's innermost binding. Bindings have
/// distinct prefixes: a prefix already in scope is never redeclared, and a synthetic binding whose
/// conventional prefix is taken gets a fresh one.
#[derive(Clone, Debug, Default)]
pub(crate) struct RuleNamespaces {
    root: String,
    bindings: Arc<Vec<(String, String)>>,
    declared: Arc<Vec<(String, String)>>,
}

impl RuleNamespaces {
    /// The bindings in scope below `layers`, with the sheet root's prefix `root_prefix` and the
    /// vocabulary's extended prefixes standing in for declarations a synthetic part leaves out.
    pub(crate) fn new(root_prefix: &str, layers: &[Vec<(String, String)>]) -> Self {
        let slices: Vec<&[(String, String)]> = layers.iter().map(Vec::as_slice).collect();
        Self::from_slices(root_prefix, &slices)
    }

    /// [`Self::new`] over shared scope slices, without copying the enclosing layer stack.
    pub(crate) fn from_slices(root_prefix: &str, layers: &[&[(String, String)]]) -> Self {
        let vocabulary = vocabulary();
        let all = flatten_layers(layers);
        let mut bindings: Vec<(String, String)> = all
            .iter()
            .filter(|(_, uri)| is_rule_namespace(uri))
            .cloned()
            .collect();
        let mut used: Vec<String> = all.iter().map(|(prefix, _)| prefix.clone()).collect();
        if !used.iter().any(|prefix| prefix == root_prefix) {
            bindings.push((
                root_prefix.to_string(),
                vocabulary.namespaces.uri("spreadsheetml", 0).to_string(),
            ));
            used.push(root_prefix.to_string());
        }
        for key in ["x14", "xm"] {
            if bindings.iter().any(|(_, uri)| uri_in_namespace(uri, key)) {
                continue;
            }
            let namespace = vocabulary.namespaces.get(key);
            let prefix = free_prefix(&namespace.prefix, &used);
            used.push(prefix.clone());
            bindings.push((prefix, namespace.uris[0].clone()));
        }
        Self {
            root: root_prefix.to_string(),
            bindings: Arc::new(bindings),
            declared: Arc::new(all),
        }
    }

    /// The bindings of a rule the engine builds itself: the sheet root's spreadsheetml prefix and
    /// the vocabulary's extended prefixes.
    pub(crate) fn synthetic(root_prefix: &str) -> Self {
        Self::new(root_prefix, &[])
    }

    /// The prefix the scope's spreadsheetml namespace is written under.
    pub(crate) fn main_prefix(&self) -> &str {
        if self.is_main_prefix(&self.root) {
            return &self.root;
        }
        self.bindings()
            .iter()
            .find(|(_, uri)| uri_in_namespace(uri, "spreadsheetml"))
            .map_or(self.root.as_str(), |(prefix, _)| prefix.as_str())
    }

    pub(crate) fn qualified(&self, local: &str) -> String {
        let prefix = self.main_prefix();
        if prefix.is_empty() {
            local.to_string()
        } else {
            format!("{prefix}:{local}")
        }
    }

    fn uri(&self, prefix: &str) -> Option<&str> {
        self.bindings()
            .iter()
            .find(|(known, _)| known == prefix)
            .map(|(_, uri)| uri.as_str())
    }

    fn extended_prefix(&self, key: &str) -> &str {
        self.bindings()
            .iter()
            .find(|(_, uri)| uri_in_namespace(uri, key))
            .map_or_else(
                || vocabulary().namespaces.get(key).prefix.as_str(),
                |(prefix, _)| prefix.as_str(),
            )
    }

    /// The prefix the scope binds the x14 namespace under.
    pub(crate) fn x14_prefix(&self) -> &str {
        self.extended_prefix("x14")
    }

    /// The prefix the scope binds the xm namespace under.
    pub(crate) fn xm_prefix(&self) -> &str {
        self.extended_prefix("xm")
    }

    /// Whether `prefix` is bound to one of the extended rule namespaces.
    pub(crate) fn is_extended_prefix(&self, prefix: &str) -> bool {
        self.uri(prefix).is_some_and(is_extended_namespace)
    }

    /// Whether `prefix` is bound to the spreadsheetml namespace.
    pub(crate) fn is_main_prefix(&self, prefix: &str) -> bool {
        self.uri(prefix)
            .is_some_and(|uri| uri_in_namespace(uri, "spreadsheetml"))
    }

    /// The namespace URI `prefix` is bound to, in the rule's own bindings or in the wider scope it
    /// was read in.
    pub(crate) fn namespace_uri(&self, prefix: &str) -> Option<&str> {
        self.uri(prefix).or_else(|| {
            self.declared
                .iter()
                .find(|(known, _)| known == prefix)
                .map(|(_, uri)| uri.as_str())
        })
    }

    /// The prefix and URI an extended rule namespace URI is rewritten under.
    pub(crate) fn extended_target(&self, uri: &str) -> Option<(String, String)> {
        ["x14", "xm"].into_iter().find_map(|key| {
            if !uri_in_namespace(uri, key) {
                return None;
            }
            let target = self.extended_prefix(key).to_string();
            let target_uri = self.uri(&target).unwrap_or(uri).to_string();
            Some((target, target_uri))
        })
    }

    /// Whether an unprefixed element in this scope is in the spreadsheetml namespace.
    pub(crate) fn default_is_main(&self) -> bool {
        let declared = self
            .declared
            .iter()
            .find(|(prefix, _)| prefix.is_empty())
            .map(|(_, uri)| uri.as_str());
        match declared {
            Some(uri) => uri_in_namespace(uri, "spreadsheetml"),
            None => self.declared.is_empty() && self.root.is_empty(),
        }
    }

    /// The declarations as layers the scoped string helpers accept.
    pub(crate) fn as_layers(&self) -> &[Vec<(String, String)>] {
        std::slice::from_ref(&*self.bindings)
    }

    pub(crate) fn bindings(&self) -> &[(String, String)] {
        self.bindings.as_slice()
    }
}

/// `conventional`, or a fresh prefix derived from it when something already uses it.
fn free_prefix(conventional: &str, used: &[String]) -> String {
    if !used.contains(&conventional.to_string()) {
        return conventional.to_string();
    }
    let mut index = 1usize;
    loop {
        let candidate = format!("{conventional}_{index}");
        if !used.contains(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// Each prefix's innermost binding across layers, ordered by its last declaration.
fn flatten_layers(layers: &[&[(String, String)]]) -> Vec<(String, String)> {
    let flat: Vec<(&str, &str)> = layers
        .iter()
        .flat_map(|layer| {
            layer
                .iter()
                .map(|(prefix, uri)| (prefix.as_str(), uri.as_str()))
        })
        .collect();
    let mut last: HashMap<&str, usize> = HashMap::new();
    for (index, (prefix, _)) in flat.iter().enumerate() {
        last.insert(*prefix, index);
    }
    let mut bindings = Vec::new();
    for (index, (prefix, uri)) in flat.iter().enumerate() {
        if last.get(*prefix) == Some(&index) {
            bindings.push(((*prefix).to_string(), (*uri).to_string()));
        }
    }
    bindings
}

fn valid_prefix(prefix: &str) -> bool {
    prefix.is_empty()
        || prefix
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `raw` wrapped in a neutral root that declares every vocabulary prefix it may use.
fn fragment_wrapper(raw: &str, namespaces: &RuleNamespaces) -> String {
    use std::fmt::Write as _;
    let mut declarations = String::new();
    for (prefix, uri) in namespaces.bindings() {
        if !is_rule_namespace(uri) || !valid_prefix(prefix) {
            continue;
        }
        if prefix.is_empty() {
            let _ = write!(
                declarations,
                " xmlns=\"{}\"",
                escaped_x_string_attribute(uri)
            );
        } else {
            let _ = write!(
                declarations,
                " xmlns:{prefix}=\"{}\"",
                escaped_x_string_attribute(uri)
            );
        }
    }
    format!("<fragment{declarations}>{raw}</fragment>")
}

/// Reads an attribute's value as its part states it, with XML entities undone.
type AttributeReader<'a> = &'a dyn Fn(&str) -> Option<String>;

/// An attribute's value as one line, trimmed.
pub(crate) fn attribute_line(
    scopes: &Scopes,
    event: &BytesStart<'_>,
    name: &str,
) -> Option<String> {
    attr(scopes, event, name).map(|value| one_line(value.trim().to_owned()))
}

fn line_of(get: AttributeReader<'_>, name: &str) -> Option<String> {
    get(name).map(|value| one_line(value.trim().to_owned()))
}

/// The one range resolution reading, writing and rendering share: the first candidate that states
/// a non-empty range, canonicalized. A candidate that is absent or empty states no range, so the
/// next enclosing scope supplies it; when none does the rule states no range.
#[must_use]
pub(crate) fn resolve_sqref(candidates: &[Option<&str>]) -> String {
    first_stated_sqref(candidates.iter().copied()).map_or_else(String::new, canonical_sqref)
}

/// The nearest candidate in a container stack that states a non-empty range, trimmed but not
/// canonicalized; the innermost entry is last.
#[must_use]
pub(crate) fn nearest_stated_sqref<'a>(
    stack: impl DoubleEndedIterator<Item = Option<&'a str>>,
) -> Option<&'a str> {
    first_stated_sqref(stack.rev())
}

fn first_stated_sqref<'a>(candidates: impl Iterator<Item = Option<&'a str>>) -> Option<&'a str> {
    candidates
        .flatten()
        .map(str::trim)
        .find(|range| !range.is_empty())
}

/// The printed colour a `<color>`-shaped element states: its rgb, else its theme or indexed word.
pub(crate) fn colour_text(scopes: &Scopes, event: &BytesStart<'_>) -> Option<String> {
    let get = |name: &str| attr(scopes, event, name);
    colour_of(&get)
}

fn colour_of(get: AttributeReader<'_>) -> Option<String> {
    if let Some(rgb) = line_of(get, "rgb").filter(|value| !value.is_empty()) {
        return Some(rgb);
    }
    if let Some(theme) = line_of(get, "theme") {
        return Some(
            vocabulary()
                .marks
                .format("xlsx_color_theme", &[("index", &theme)]),
        );
    }
    if let Some(indexed) = line_of(get, "indexed") {
        return Some(
            vocabulary()
                .marks
                .format("xlsx_color_indexed", &[("index", &indexed)]),
        );
    }
    None
}

/// Whether a stated colour is a data bar's default fill, written with or without its alpha byte.
fn is_default_data_bar_colour(colour: &str) -> bool {
    let default = xlsx_data_bar_color_default();
    colour.eq_ignore_ascii_case(default)
        || colour.len() == default.len().saturating_add(2)
            && colour.is_char_boundary(2)
            && colour[..2].eq_ignore_ascii_case("FF")
            && colour[2..].eq_ignore_ascii_case(default)
}

/// A threshold as the reading prints it: its word, and its value when the kind states one.
pub(crate) fn threshold_text(raw_kind: &str, value: &str) -> String {
    let kind = match raw_kind {
        "autoMin" => "min",
        "autoMax" => "max",
        other => other,
    };
    let word = xlsx_conditional_threshold_word(kind).unwrap_or(kind);
    match kind {
        "min" | "max" => word.to_owned(),
        _ if value.is_empty() => word.to_owned(),
        _ => vocabulary().marks.format(
            "xlsx_cf_threshold_value",
            &[("word", word), ("value", value)],
        ),
    }
}

/// One `<cfRule>`: the attributes, formulas and thresholds its detail is built from.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the rule's flags are the format's own attributes"
)]
pub(crate) struct CfRule {
    pub(crate) range: String,
    pub(crate) kind: String,
    pub(crate) dxf_id: Option<String>,
    pub(crate) operator: Option<String>,
    pub(crate) text: Option<String>,
    pub(crate) time_period: Option<String>,
    pub(crate) above_average: Option<String>,
    pub(crate) equal_average: bool,
    pub(crate) bottom: bool,
    pub(crate) percent: bool,
    pub(crate) rank: Option<String>,
    pub(crate) icon_set: Option<String>,
    pub(crate) reverse: bool,
    pub(crate) show_value: bool,
    pub(crate) formulas: Vec<String>,
    pub(crate) thresholds: Vec<String>,
    pub(crate) colors: Vec<String>,
}

impl CfRule {
    fn from_attributes(get: AttributeReader<'_>) -> Self {
        Self {
            range: String::new(),
            kind: line_of(get, "type").unwrap_or_default(),
            dxf_id: line_of(get, "dxfId"),
            operator: line_of(get, "operator"),
            text: get("text").map(|value| printed_x_string(&value)),
            time_period: line_of(get, "timePeriod"),
            above_average: line_of(get, "aboveAverage"),
            equal_average: get("equalAverage").as_deref().is_some_and(is_true),
            bottom: get("bottom").as_deref().is_some_and(is_true),
            percent: get("percent").as_deref().is_some_and(is_true),
            rank: line_of(get, "rank"),
            icon_set: line_of(get, "iconSet"),
            reverse: get("reverse").as_deref().is_some_and(is_true),
            show_value: get("showValue").as_deref().is_none_or(is_true),
            formulas: Vec::new(),
            thresholds: Vec::new(),
            colors: Vec::new(),
        }
    }

    fn normalize(&mut self) {
        match self.kind.as_str() {
            "cellIs" => {
                if self.operator.as_deref().is_none_or(str::is_empty) {
                    self.operator = Some("equal".to_owned());
                }
            }
            "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
                let raw = self
                    .operator
                    .as_deref()
                    .filter(|operator| !operator.is_empty())
                    .unwrap_or(&self.kind);
                let token = match raw {
                    "contains" | "containsText" => "containsText",
                    "notContainsText" | "notContains" => "notContains",
                    other => other,
                };
                self.operator = Some(token.to_owned());
            }
            "aboveAverage" => {
                self.above_average = match self.above_average.as_deref() {
                    Some(value)
                        if value.eq_ignore_ascii_case("0")
                            || value.eq_ignore_ascii_case("false") =>
                    {
                        Some("0".to_owned())
                    }
                    _ => None,
                };
            }
            "iconSet" if self.icon_set.as_deref().is_none_or(str::is_empty) => {
                self.icon_set = Some(xlsx_conditional_icon_default().clone());
            }
            "dataBar" if self.colors.len() == 1 && is_default_data_bar_colour(&self.colors[0]) => {
                self.colors.clear();
            }
            _ => {}
        }
    }

    /// The rule's fields except its range, encoded so [`RuleBodyKey::at_range`] completes the
    /// canonical fingerprint once the range is known.
    fn encode(&self, key: &mut Fingerprint) {
        key.text(&self.kind);
        key.optional(self.dxf_id.as_deref());
        key.optional(self.operator.as_deref());
        key.optional(self.text.as_deref());
        key.optional(self.time_period.as_deref());
        key.optional(self.above_average.as_deref());
        key.flag(self.equal_average);
        key.flag(self.bottom);
        key.flag(self.percent);
        key.optional(self.rank.as_deref());
        key.optional(self.icon_set.as_deref());
        key.flag(self.reverse);
        key.flag(self.show_value);
        key.list(&self.formulas);
        key.list(&self.thresholds);
        key.list(&self.colors);
    }

    /// A canonical semantic fingerprint of the rule, its range included.
    #[must_use]
    pub(crate) fn fingerprint(&self) -> RuleFingerprint {
        self.body_key().at_range(&self.range)
    }

    /// The rule's fingerprint fields without its range, completed by [`RuleBodyKey::at_range`].
    #[must_use]
    pub(crate) fn body_key(&self) -> RuleBodyKey {
        let mut key = Fingerprint::new();
        self.encode(&mut key);
        RuleBodyKey(key.finish())
    }

    /// One `<cfRule>` element parsed into the canonical rule, under the namespaces of the sheet
    /// it came from.
    ///
    /// # Errors
    ///
    /// The element is malformed or does not hold a root `<cfRule>`.
    pub(crate) fn parse(
        element: &str,
        is_ext: bool,
        range: &str,
        namespaces: &RuleNamespaces,
    ) -> Result<Self, Failure> {
        parse_fragment::<Self>(element, range, namespaces, Some(is_ext))
    }
}

/// The streaming builder the reader and renderer feed a worksheet walk's events into.
pub(crate) struct CfBuilder {
    rule: CfRule,
    is_ext: bool,
    base_range: String,
    formula_buf: String,
    formula_depth: usize,
    sqref_buf: String,
    sqref_depth: usize,
    sqref_first: Option<String>,
    cfvo_kind: Option<String>,
    cfvo_value: String,
    cfvo_child_depth: usize,
    depth: usize,
    open: Vec<CfFrame>,
    inert_depth: usize,
}

#[derive(Clone, Copy)]
enum CfFrame {
    Plain,
    Formula,
    CfvoChild,
    Cfvo,
    Sqref,
}

impl CfBuilder {
    pub(crate) fn new(
        scopes: &Scopes,
        event: &BytesStart<'_>,
        is_ext: bool,
        base_range: String,
    ) -> Self {
        let get = |name: &str| attr(scopes, event, name);
        let rule = CfRule::from_attributes(&get);
        Self {
            rule,
            is_ext,
            base_range,
            formula_buf: String::new(),
            formula_depth: 0,
            sqref_buf: String::new(),
            sqref_depth: 0,
            sqref_first: None,
            cfvo_kind: None,
            cfvo_value: String::new(),
            cfvo_child_depth: 0,
            depth: 0,
            open: Vec::new(),
            inert_depth: 0,
        }
    }

    pub(crate) fn open(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        if self.inert_depth > 0 {
            self.inert_depth = self.inert_depth.saturating_add(1);
            return;
        }
        let namespace = scopes.namespace(event.name().as_ref());
        let rule_namespace = if self.is_ext { "x14" } else { "spreadsheetml" };
        if local == "cfRule" && namespace == Some(rule_namespace) {
            self.inert_depth = 1;
            return;
        }
        let direct = self.depth == 0;
        self.depth = self.depth.saturating_add(1);
        if !matches!(namespace, Some("spreadsheetml" | "x14" | "xm")) {
            self.open.push(CfFrame::Plain);
            return;
        }
        match local {
            "formula" | "f" if self.cfvo_kind.is_some() => {
                self.cfvo_child_depth += 1;
                if self.cfvo_child_depth == 1 {
                    self.cfvo_value.clear();
                }
                self.open.push(CfFrame::CfvoChild);
            }
            "formula" | "f" if local == "formula" || self.is_ext => {
                if self.formula_depth == 0 {
                    self.formula_buf.clear();
                }
                self.formula_depth += 1;
                self.open.push(CfFrame::Formula);
            }
            "cfvo" => {
                self.cfvo_kind = attribute_line(scopes, event, "type");
                self.cfvo_value = attribute_line(scopes, event, "val").unwrap_or_default();
                self.cfvo_child_depth = 0;
                self.open.push(CfFrame::Cfvo);
            }
            "iconSet" => {
                if let Some(icon_set) = attribute_line(scopes, event, "iconSet") {
                    self.rule.icon_set = Some(icon_set);
                }
                if let Some(value) = attr(scopes, event, "reverse") {
                    self.rule.reverse = is_true(&value);
                }
                if let Some(value) = attr(scopes, event, "showValue") {
                    self.rule.show_value = is_true(&value);
                }
                self.open.push(CfFrame::Plain);
            }
            "dataBar" => {
                if let Some(value) = attr(scopes, event, "showValue") {
                    self.rule.show_value = is_true(&value);
                }
                self.open.push(CfFrame::Plain);
            }
            "color" | "fillColor" => {
                if let Some(color) = colour_text(scopes, event) {
                    self.rule.colors.push(color);
                }
                self.open.push(CfFrame::Plain);
            }
            "sqref" if self.is_ext && direct && namespace == Some("xm") => {
                if self.sqref_depth == 0 {
                    self.sqref_buf.clear();
                }
                self.sqref_depth += 1;
                self.open.push(CfFrame::Sqref);
            }
            _ => self.open.push(CfFrame::Plain),
        }
    }

    pub(crate) fn close(&mut self, _local: &str) {
        if self.inert_depth > 0 {
            self.inert_depth = self.inert_depth.saturating_sub(1);
            return;
        }
        self.depth = self.depth.saturating_sub(1);
        match self.open.pop().unwrap_or(CfFrame::Plain) {
            CfFrame::Plain => {}
            CfFrame::Cfvo => {
                if let Some(kind) = self.cfvo_kind.take() {
                    let value = one_line(self.cfvo_value.trim().to_owned());
                    self.rule.thresholds.push(threshold_text(&kind, &value));
                }
                self.cfvo_value.clear();
                self.cfvo_child_depth = 0;
            }
            CfFrame::CfvoChild => {
                self.cfvo_child_depth = self.cfvo_child_depth.saturating_sub(1);
            }
            CfFrame::Formula => {
                self.formula_depth = self.formula_depth.saturating_sub(1);
                if self.formula_depth == 0 {
                    self.rule
                        .formulas
                        .push(one_line(self.formula_buf.trim().to_owned()));
                }
            }
            CfFrame::Sqref => {
                self.sqref_depth = self.sqref_depth.saturating_sub(1);
                if self.sqref_depth == 0 && self.sqref_first.is_none() {
                    let text = one_line(self.sqref_buf.trim().to_owned());
                    if !text.is_empty() {
                        self.sqref_first = Some(text);
                    }
                }
            }
        }
    }

    pub(crate) fn text(&mut self, text: &str) {
        if self.inert_depth > 0 {
            return;
        }
        if self.cfvo_child_depth > 0 {
            self.cfvo_value.push_str(text);
        } else if self.formula_depth > 0 {
            self.formula_buf.push_str(text);
        } else if self.sqref_depth > 0 {
            self.sqref_buf.push_str(text);
        }
    }

    pub(crate) fn entity(&mut self, reference: &BytesRef<'_>) {
        if self.inert_depth > 0 {
            return;
        }
        if self.cfvo_child_depth > 0 {
            append_entity(&mut self.cfvo_value, reference);
        } else if self.formula_depth > 0 {
            append_entity(&mut self.formula_buf, reference);
        } else if self.sqref_depth > 0 {
            append_entity(&mut self.sqref_buf, reference);
        }
    }

    pub(crate) fn finish(mut self) -> (bool, CfRule) {
        self.rule.range = if self.is_ext {
            resolve_sqref(&[self.sqref_first.as_deref()])
        } else {
            resolve_sqref(&[Some(self.base_range.as_str())])
        };
        self.rule.normalize();
        (self.is_ext, self.rule)
    }
}

/// One `<dataValidation>`: the attributes, messages and formulas its criteria and flags are built
/// from.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the validation's flags are the format's own attributes"
)]
pub(crate) struct ValidationRule {
    pub(crate) range: String,
    pub(crate) kind: Option<String>,
    pub(crate) operator: Option<String>,
    pub(crate) allow_blank: bool,
    pub(crate) show_drop_down: bool,
    pub(crate) show_input: bool,
    pub(crate) show_error: bool,
    pub(crate) prompt_title: Option<String>,
    pub(crate) prompt: Option<String>,
    pub(crate) error_style: Option<String>,
    pub(crate) error_title: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) formulas: [String; 2],
}

impl ValidationRule {
    fn from_attributes(get: AttributeReader<'_>) -> Self {
        Self {
            range: String::new(),
            kind: line_of(get, "type"),
            operator: line_of(get, "operator"),
            allow_blank: get("allowBlank").as_deref().is_some_and(is_true),
            show_drop_down: get("showDropDown").as_deref().is_some_and(is_true),
            show_input: get("showInputMessage").as_deref().is_some_and(is_true),
            show_error: get("showErrorMessage").as_deref().is_some_and(is_true),
            prompt_title: get("promptTitle").map(|value| printed_x_string(&value)),
            prompt: get("prompt").map(|value| printed_x_string(&value)),
            error_style: line_of(get, "errorStyle"),
            error_title: get("errorTitle").map(|value| printed_x_string(&value)),
            error: get("error").map(|value| printed_x_string(&value)),
            formulas: [String::new(), String::new()],
        }
    }

    fn normalize(&mut self) {
        match self.kind.as_deref() {
            Some("list" | "custom") => self.operator = None,
            _ => {
                if self.operator.as_deref() == Some("between") {
                    self.operator = None;
                }
            }
        }
        self.error_style = match self.error_style.as_deref().map(str::trim) {
            None | Some("") => Some("stop".to_owned()),
            Some(style) if style.eq_ignore_ascii_case("stop") => Some("stop".to_owned()),
            Some(style) => Some(style.to_owned()),
        };
    }

    /// A canonical semantic fingerprint of the validation, its range included.
    #[must_use]
    pub(crate) fn fingerprint(&self) -> RuleFingerprint {
        let mut key = Fingerprint::new();
        key.text(&self.range);
        key.optional(self.kind.as_deref());
        key.optional(self.operator.as_deref());
        key.flag(self.allow_blank);
        key.flag(self.show_drop_down);
        key.flag(self.show_input);
        key.flag(self.show_error);
        key.optional(self.prompt_title.as_deref());
        key.optional(self.prompt.as_deref());
        key.optional(self.error_style.as_deref());
        key.optional(self.error_title.as_deref());
        key.optional(self.error.as_deref());
        key.text(&self.formulas[0]);
        key.text(&self.formulas[1]);
        key.finish()
    }

    /// One `<dataValidation>` element parsed into the canonical validation, under the namespaces
    /// of the sheet it came from.
    ///
    /// # Errors
    ///
    /// The element is malformed or does not hold a root `<dataValidation>`.
    pub(crate) fn parse(
        element: &str,
        range: &str,
        namespaces: &RuleNamespaces,
    ) -> Result<Self, Failure> {
        parse_fragment::<Self>(element, range, namespaces, None)
    }
}

/// The streaming builder for a `<dataValidation>` element.
pub(crate) struct ValidationBuilder {
    rule: ValidationRule,
    is_ext: bool,
    attr_range: Option<String>,
    container_sqref: Option<String>,
    formula_target: Option<usize>,
    formula_depth: usize,
    next_f: usize,
    sqref_buf: String,
    sqref_depth: usize,
    sqref_first: Option<String>,
    depth: usize,
    open: Vec<ValidationFrame>,
    inert_depth: usize,
}

#[derive(Clone, Copy)]
enum ValidationFrame {
    Plain,
    Formula,
    Sqref,
}

impl ValidationBuilder {
    pub(crate) fn new(
        scopes: &Scopes,
        event: &BytesStart<'_>,
        is_ext: bool,
        container_sqref: Option<String>,
    ) -> Self {
        let get = |name: &str| attr(scopes, event, name);
        let rule = ValidationRule::from_attributes(&get);
        Self {
            rule,
            is_ext,
            attr_range: line_of(&get, "sqref"),
            container_sqref,
            formula_target: None,
            formula_depth: 0,
            next_f: 0,
            sqref_buf: String::new(),
            sqref_depth: 0,
            sqref_first: None,
            depth: 0,
            open: Vec::new(),
            inert_depth: 0,
        }
    }

    pub(crate) fn open(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        if self.inert_depth > 0 {
            self.inert_depth = self.inert_depth.saturating_add(1);
            return;
        }
        let namespace = scopes.namespace(event.name().as_ref());
        let rule_namespace = if self.is_ext { "x14" } else { "spreadsheetml" };
        if local == "dataValidation" && namespace == Some(rule_namespace) {
            self.inert_depth = 1;
            return;
        }
        let direct = self.depth == 0;
        self.depth = self.depth.saturating_add(1);
        let main_namespace = if self.is_ext { "x14" } else { "spreadsheetml" };
        let formula_namespace = if self.is_ext { "xm" } else { "spreadsheetml" };
        match local {
            "formula1" | "formula2" if direct && namespace == Some(main_namespace) => {
                let index = usize::from(local != "formula1");
                if self.formula_depth == 0 {
                    self.formula_target = Some(index);
                    self.rule.formulas[index].clear();
                }
                self.formula_depth += 1;
                self.open.push(ValidationFrame::Formula);
            }
            "f" if namespace == Some(formula_namespace) && (direct || self.formula_depth > 0) => {
                if self.formula_depth == 0 {
                    let index = self.next_f.min(1);
                    self.next_f = self.next_f.saturating_add(1);
                    self.formula_target = Some(index);
                    self.rule.formulas[index].clear();
                }
                self.formula_depth += 1;
                self.open.push(ValidationFrame::Formula);
            }
            "sqref" if self.is_ext && direct && namespace == Some("xm") => {
                if self.sqref_depth == 0 {
                    self.sqref_buf.clear();
                }
                self.sqref_depth += 1;
                self.open.push(ValidationFrame::Sqref);
            }
            _ => self.open.push(ValidationFrame::Plain),
        }
    }

    pub(crate) fn close(&mut self, _local: &str) {
        if self.inert_depth > 0 {
            self.inert_depth = self.inert_depth.saturating_sub(1);
            return;
        }
        self.depth = self.depth.saturating_sub(1);
        match self.open.pop().unwrap_or(ValidationFrame::Plain) {
            ValidationFrame::Plain => {}
            ValidationFrame::Formula => {
                self.formula_depth = self.formula_depth.saturating_sub(1);
                if self.formula_depth == 0
                    && let Some(index) = self.formula_target.take()
                {
                    self.rule.formulas[index] =
                        one_line(self.rule.formulas[index].trim().to_owned());
                }
            }
            ValidationFrame::Sqref => {
                self.sqref_depth = self.sqref_depth.saturating_sub(1);
                if self.sqref_depth == 0 && self.sqref_first.is_none() {
                    let text = one_line(self.sqref_buf.trim().to_owned());
                    if !text.is_empty() {
                        self.sqref_first = Some(text);
                    }
                }
            }
        }
    }

    pub(crate) fn text(&mut self, text: &str) {
        if self.inert_depth > 0 {
            return;
        }
        if self.formula_depth > 0
            && let Some(index) = self.formula_target
        {
            self.rule.formulas[index].push_str(text);
        } else if self.sqref_depth > 0 {
            self.sqref_buf.push_str(text);
        }
    }

    pub(crate) fn entity(&mut self, reference: &BytesRef<'_>) {
        if self.inert_depth > 0 {
            return;
        }
        if self.formula_depth > 0 {
            if let Some(index) = self.formula_target {
                append_entity(&mut self.rule.formulas[index], reference);
            }
        } else if self.sqref_depth > 0 {
            append_entity(&mut self.sqref_buf, reference);
        }
    }

    pub(crate) fn finish(mut self) -> (bool, ValidationRule) {
        self.rule.range = if self.is_ext {
            resolve_sqref(&[
                self.sqref_first.as_deref(),
                self.attr_range.as_deref(),
                self.container_sqref.as_deref(),
            ])
        } else {
            resolve_sqref(&[self.attr_range.as_deref()])
        };
        self.rule.normalize();
        (self.is_ext, self.rule)
    }
}

/// A rule's canonical fingerprint: a digest, so keeping one key costs a fixed size whatever the
/// rule states.
pub(crate) type RuleFingerprint = [u8; 32];

/// The streaming builder contract the fragment parser drives: one walk for both rule families.
trait RuleBuilder {
    type Rule;
    fn open_element(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str);
    fn close_element(&mut self, local: &str);
    fn text(&mut self, text: &str);
    fn entity(&mut self, reference: &BytesRef<'_>);
    fn finish(self) -> Self::Rule;
}

impl RuleBuilder for CfBuilder {
    type Rule = CfRule;
    fn open_element(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        self.open(scopes, event, local);
    }
    fn close_element(&mut self, local: &str) {
        self.close(local);
    }
    fn text(&mut self, text: &str) {
        self.text(text);
    }
    fn entity(&mut self, reference: &BytesRef<'_>) {
        self.entity(reference);
    }
    fn finish(self) -> CfRule {
        CfBuilder::finish(self).1
    }
}

impl RuleBuilder for ValidationBuilder {
    type Rule = ValidationRule;
    fn open_element(&mut self, scopes: &Scopes, event: &BytesStart<'_>, local: &str) {
        self.open(scopes, event, local);
    }
    fn close_element(&mut self, local: &str) {
        self.close(local);
    }
    fn text(&mut self, text: &str) {
        self.text(text);
    }
    fn entity(&mut self, reference: &BytesRef<'_>) {
        self.entity(reference);
    }
    fn finish(self) -> ValidationRule {
        ValidationBuilder::finish(self).1
    }
}

/// One rule element kind the fragment parser reads.
trait FragmentRule: Sized {
    const LOCAL: &'static str;
    type Builder: RuleBuilder<Rule = Self>;
    fn builder(scopes: &Scopes, event: &BytesStart<'_>, is_ext: bool, range: &str)
    -> Self::Builder;
    fn parsed(self, range: &str) -> Self;
}

impl FragmentRule for CfRule {
    const LOCAL: &'static str = "cfRule";
    type Builder = CfBuilder;
    fn builder(scopes: &Scopes, event: &BytesStart<'_>, is_ext: bool, range: &str) -> CfBuilder {
        let base_range = if is_ext {
            String::new()
        } else {
            range.to_string()
        };
        CfBuilder::new(scopes, event, is_ext, base_range)
    }
    fn parsed(mut self, range: &str) -> Self {
        self.range = canonical_sqref(range);
        self.normalize();
        self
    }
}

impl FragmentRule for ValidationRule {
    const LOCAL: &'static str = "dataValidation";
    type Builder = ValidationBuilder;
    fn builder(
        scopes: &Scopes,
        event: &BytesStart<'_>,
        is_ext: bool,
        _range: &str,
    ) -> ValidationBuilder {
        ValidationBuilder::new(scopes, event, is_ext, None)
    }
    fn parsed(mut self, range: &str) -> Self {
        self.range = canonical_sqref(range);
        self.normalize();
        self
    }
}

/// The one streaming fragment parser both rule families share: it finds the root element under the
/// sheet's namespaces, feeds its children to the family's builder, ignores elements nested inside a
/// same-name rule and refuses malformed or cut markup.
fn parse_fragment<R: FragmentRule>(
    element: &str,
    range: &str,
    namespaces: &RuleNamespaces,
    expect_ext: Option<bool>,
) -> Result<R, Failure> {
    let wrapped = fragment_wrapper(element, namespaces);
    let mut root_is_ext: Option<bool> = None;
    let mut builder: Option<R::Builder> = None;
    let mut found: Option<R> = None;
    let mut depth = 0usize;
    let mut nested = 0usize;
    let (ending, _) = events(wrapped.as_bytes(), |scopes, event| {
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                let local = start.local_name();
                let local = local.as_ref();
                let kind = namespace_kind_of(scopes.namespace(start.name().as_ref()));
                if let Some(open_builder) = builder.as_mut() {
                    if !empty && local == R::LOCAL && kind == root_is_ext {
                        nested = nested.saturating_add(1);
                    }
                    open_builder.open_element(scopes, &start, local);
                    if empty {
                        open_builder.close_element(local);
                    }
                } else if depth == 1
                    && local == R::LOCAL
                    && kind.is_some()
                    && expect_ext.is_none_or(|expected| kind == Some(expected))
                {
                    if empty {
                        found =
                            Some(R::builder(scopes, &start, kind == Some(true), range).finish());
                        return false;
                    }
                    root_is_ext = kind;
                    builder = Some(R::builder(scopes, &start, kind == Some(true), range));
                }
                if !empty {
                    depth = depth.saturating_add(1);
                }
            }
            Event::Text(text) => {
                if let Some(open_builder) = builder.as_mut() {
                    open_builder.text(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(open_builder) = builder.as_mut() {
                    open_builder.entity(&reference);
                }
            }
            Event::End(end) => {
                let local = end.local_name();
                let local = local.as_ref();
                if let Some(open_builder) = builder.as_mut() {
                    let kind = namespace_kind_of(scopes.namespace(end.name().as_ref()));
                    if local == R::LOCAL && kind == root_is_ext {
                        if nested > 0 {
                            nested = nested.saturating_sub(1);
                            open_builder.close_element(local);
                        } else {
                            let rule = builder.take().expect("a builder is open").finish();
                            found = Some(rule);
                            return false;
                        }
                    } else {
                        open_builder.close_element(local);
                    }
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        true
    });
    let Some(rule) = found else {
        return Err(rule_malformed(R::LOCAL));
    };
    if ending.fault.is_some() || ending.cut {
        return Err(rule_malformed(R::LOCAL));
    }
    Ok(rule.parsed(range))
}

/// The namespace kind of a rule element, or `None` when it is not a rule namespace.
fn namespace_kind_of(namespace: Option<&str>) -> Option<bool> {
    match namespace {
        Some("spreadsheetml") => Some(false),
        Some("x14") => Some(true),
        _ => None,
    }
}

/// A rule's fingerprint fields without its range, completed when the range becomes known.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RuleBodyKey(RuleFingerprint);

impl RuleBodyKey {
    /// The rule's full canonical fingerprint over `range`.
    #[must_use]
    pub(crate) fn at_range(&self, range: &str) -> RuleFingerprint {
        let mut key = Fingerprint::new();
        key.text(range);
        key.append(&self.0);
        key.finish()
    }
}

/// A canonical semantic fingerprint of a rule: every field encoded with its length so two
/// different rules never share one, and an omitted field differs from an empty one.
struct Fingerprint(Vec<u8>);

impl Fingerprint {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn text(&mut self, value: &str) {
        use std::io::Write as _;
        let _ = write!(self.0, "{}:", value.len());
        self.0.extend_from_slice(value.as_bytes());
    }

    fn append(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn optional(&mut self, value: Option<&str>) {
        match value {
            Some(value) => {
                self.0.push(b'+');
                self.text(value);
            }
            None => self.0.push(b'-'),
        }
    }

    fn flag(&mut self, value: bool) {
        self.0.push(if value { b'1' } else { b'0' });
    }

    fn list(&mut self, values: &[String]) {
        use std::io::Write as _;
        let _ = write!(self.0, "[{}]", values.len());
        for value in values {
            self.text(value);
        }
    }

    #[must_use]
    fn finish(self) -> RuleFingerprint {
        use sha2::Digest as _;
        let digest = sha2::Sha256::digest(&self.0);
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        out
    }
}

/// Which rule family a worksheet states: conditional formats or data validations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExtKind {
    Conditional,
    Validation,
}

/// The role an element plays in the extended rule block
/// `extLst/ext/container/[entry/]rule`, or in a rule's own `xm:sqref` child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExtRole {
    ExtLst,
    Ext,
    Container(ExtKind),
    Entry,
    Rule(ExtKind),
    EntrySqref,
    RuleSqref,
}

/// The one shared walk that decides which extended rules exist for the reader, the writer and the
/// renderer: the first spreadsheetml `extLst`, its direct `ext` children, each `ext`'s direct
/// extended container and any conditional containers nested directly in a conditional container,
/// their direct entries or rules, and a rule's or entry's direct `xm:sqref`. Elements outside that
/// chain — a nested entry or rule, a wrapper between levels, a later `extLst` — are not rules for
/// any of the three.
#[derive(Default)]
pub(crate) struct ExtWalk {
    depth: usize,
    first_ext_lst: bool,
    roles: Vec<(usize, ExtRole)>,
}

impl ExtWalk {
    fn in_namespace(namespace: Option<&str>, key: &str) -> bool {
        namespace.is_some_and(|uri| uri_in_namespace(uri, key))
    }

    /// Feed one start or empty element, answering the role it holds.
    pub(crate) fn enter(
        &mut self,
        namespace: Option<&str>,
        local: &str,
        empty: bool,
    ) -> Option<ExtRole> {
        let parent = self.depth.checked_sub(1).and_then(|parent| {
            self.roles
                .last()
                .filter(|(depth, _)| *depth == parent)
                .map(|(_, role)| *role)
        });
        let main = Self::in_namespace(namespace, "spreadsheetml");
        let role = match (namespace, local, parent) {
            (_, "extLst", _) if main && !self.first_ext_lst => {
                self.first_ext_lst = true;
                Some(ExtRole::ExtLst)
            }
            (_, "ext", Some(ExtRole::ExtLst)) if main => Some(ExtRole::Ext),
            (
                _,
                "conditionalFormattings",
                Some(ExtRole::Ext | ExtRole::Container(ExtKind::Conditional)),
            ) if Self::in_namespace(namespace, "x14") => {
                Some(ExtRole::Container(ExtKind::Conditional))
            }
            (_, "dataValidations", Some(ExtRole::Ext)) if Self::in_namespace(namespace, "x14") => {
                Some(ExtRole::Container(ExtKind::Validation))
            }
            (_, "conditionalFormatting", Some(ExtRole::Container(ExtKind::Conditional)))
                if Self::in_namespace(namespace, "x14") =>
            {
                Some(ExtRole::Entry)
            }
            (_, "cfRule", Some(ExtRole::Entry)) if Self::in_namespace(namespace, "x14") => {
                Some(ExtRole::Rule(ExtKind::Conditional))
            }
            (_, "dataValidation", Some(ExtRole::Container(ExtKind::Validation)))
                if Self::in_namespace(namespace, "x14") =>
            {
                Some(ExtRole::Rule(ExtKind::Validation))
            }
            (_, "sqref", Some(ExtRole::Entry)) if Self::in_namespace(namespace, "xm") => {
                Some(ExtRole::EntrySqref)
            }
            (_, "sqref", Some(ExtRole::Rule(_))) if Self::in_namespace(namespace, "xm") => {
                Some(ExtRole::RuleSqref)
            }
            _ => None,
        };
        if !empty {
            if let Some(role) = role {
                self.roles.push((self.depth, role));
            }
            self.depth = self.depth.saturating_add(1);
        }
        role
    }

    /// Feed one end element, answering the role it closes when it closes a recognised one.
    pub(crate) fn leave(&mut self) -> Option<ExtRole> {
        let depth = self.depth.checked_sub(1)?;
        self.depth = depth;
        if self.roles.last().is_some_and(|(open, _)| *open == depth) {
            self.roles.pop().map(|(_, role)| role)
        } else {
            None
        }
    }
}

/// The namespace URI an element's name resolves to for the shared extended-rule walk: what the
/// part declares, or the vocabulary's own URI for the conventional prefix a synthetic part spells
/// undeclared.
pub(crate) fn walk_namespace_uri<'a>(scopes: &'a Scopes, name: &str) -> Option<&'a str> {
    if let Some(uri) = scopes.namespace_uri(name) {
        return Some(uri);
    }
    let (prefix, _) = name.split_once(':')?;
    RULE_NAMESPACE_KEYS.into_iter().find_map(|key| {
        let namespace = vocabulary().namespaces.get(key);
        (namespace.prefix == prefix).then(|| vocabulary().namespaces.uri(key, 0))
    })
}

/// The namespace URI of an element in a writer's synthetic part: a bare name is spreadsheetml when
/// the part's root is unprefixed, and a dialect-resolved name otherwise.
pub(crate) fn writer_namespace_uri<'a>(
    scopes: &'a Scopes,
    name: &str,
    root_prefix: &str,
) -> Option<&'a str> {
    if let Some(uri) = walk_namespace_uri(scopes, name) {
        return Some(uri);
    }
    if root_prefix.is_empty() && !name.contains(':') {
        return Some(vocabulary().namespaces.uri("spreadsheetml", 0));
    }
    None
}

/// The admission policy a sheet's conditional-format and data-validation rules share: one rule per
/// range and canonical fingerprint, a base rule replaces its pending extended copy, a copy of an
/// already-known rule is dropped, and at most `max` distinct rules are kept. Every rule entry past
/// the bound is counted once in `left_out` with a running counter, so a duplicate among the skipped
/// entries counts as another entry and the bookkeeping stays bounded by `max`.
pub(crate) struct RuleLedger<T> {
    max: usize,
    pub(crate) kept: Vec<T>,
    pub(crate) left_out: usize,
    kept_fingerprints: HashSet<RuleFingerprint>,
    pending: HashMap<RuleFingerprint, usize>,
}

/// What admitting one base rule entry did.
pub(crate) enum BaseAdmission<T> {
    /// The rule was stored.
    Kept,
    /// The rule replaced its pending extended copy, which is handed back.
    Replaced(T),
    /// A copy of an already-kept rule was dropped without counting it out.
    Duplicate,
    /// The rule was over the sheet's bound and counted in `left_out`.
    LeftOut,
}

/// What admitting one extended rule entry did.
pub(crate) enum ExtAdmission {
    /// The rule was stored.
    Kept,
    /// A copy of an already-kept rule was dropped without counting it out.
    Duplicate,
    /// The rule was over the sheet's bound and counted in `left_out`.
    LeftOut,
}

impl<T> RuleLedger<T> {
    pub(crate) fn new(max: usize) -> Self {
        Self {
            max,
            kept: Vec::new(),
            left_out: 0,
            kept_fingerprints: HashSet::new(),
            pending: HashMap::new(),
        }
    }

    pub(crate) fn push_base(&mut self, fingerprint: RuleFingerprint, rule: T) -> BaseAdmission<T> {
        self.push_base_with(fingerprint, || rule)
    }

    /// Admit a base rule, building it only when it is kept or replaces its pending extended copy.
    pub(crate) fn push_base_with(
        &mut self,
        fingerprint: RuleFingerprint,
        rule: impl FnOnce() -> T,
    ) -> BaseAdmission<T> {
        if let Some(index) = self.pending.remove(&fingerprint) {
            let previous = self.kept.remove(index);
            for pending in self.pending.values_mut() {
                if *pending > index {
                    *pending -= 1;
                }
            }
            self.kept.push(rule());
            return BaseAdmission::Replaced(previous);
        }
        if self.kept_fingerprints.contains(&fingerprint) {
            return BaseAdmission::Duplicate;
        }
        if self.kept.len() < self.max {
            self.kept_fingerprints.insert(fingerprint);
            self.kept.push(rule());
            BaseAdmission::Kept
        } else {
            self.left_out = self.left_out.saturating_add(1);
            BaseAdmission::LeftOut
        }
    }

    pub(crate) fn push_extended(&mut self, fingerprint: RuleFingerprint, rule: T) -> ExtAdmission {
        self.push_extended_with(fingerprint, || rule)
    }

    /// Admit an extended rule, building it only when it is kept.
    pub(crate) fn push_extended_with(
        &mut self,
        fingerprint: RuleFingerprint,
        rule: impl FnOnce() -> T,
    ) -> ExtAdmission {
        if self.kept_fingerprints.contains(&fingerprint) {
            return ExtAdmission::Duplicate;
        }
        if self.kept.len() < self.max {
            let index = self.kept.len();
            self.kept_fingerprints.insert(fingerprint);
            self.pending.insert(fingerprint, index);
            self.kept.push(rule());
            ExtAdmission::Kept
        } else {
            self.left_out = self.left_out.saturating_add(1);
            ExtAdmission::LeftOut
        }
    }
}
