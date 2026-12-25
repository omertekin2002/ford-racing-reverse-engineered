//! The `.UI` scripts that describe every menu, HUD and loading screen. Ports `engine/src/formats/uiScript.ts`.
//!
//! **Only for the older crates.** This grammar differs from the original's: it skips tags without a colon (CMPSL.UI), keeps
//! start colours that a later tag resets and has other defaults. The port reads scripts with
//! [`crate::data::Scanner`] and [`crate::data::Tags::Ui`] in `fr3-ui`, whose objects equal the original's.
//!
//! A script is a list of `:TAG` tokens and their arguments, separated by whitespace and commas, with `//` comments and
//! double-quoted tokens. `:TYPE` and `:INHERIT` start a node, the other tags set the current node's fields, and
//! `:S{*****>>>` / `:E}*****<<<` open and close a block of the current node's children. `:READ_SCRIPT_FILE` parses
//! another script in place, through the resolver the caller passes in, so nothing here touches the filesystem.
//!
//! Everything matches TypeScript exactly, quirks included: the same defaults, diagnostics and errors, tag and id
//! matching with JavaScript's `toUpperCase` and `toLowerCase` (see [`crate::text::to_upper_case`]), and numbers parsed
//! as JavaScript computes them (`Number.parseInt` and `Number.parseFloat` of the matched prefix, correctly rounded
//! whatever its length, `-0` kept, `& 0xff` with `ToInt32` semantics and `Math.round` ties toward +∞). The numeric
//! fields are `f64`s, as JavaScript numbers are: an integer field can hold `-0`, a fraction-free huge value or
//! infinity.
//!
//! TypeScript's nodes are shared objects: `:OBJECT_ID` indexes the current node itself, and a later `:INHERIT` of it
//! deep-copies the node as it is at that moment, children added so far included. The parser keeps its nodes in an
//! arena to reproduce that, and hands back an owned tree.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::js_map::JsMap;
use crate::text::{to_lower_case, to_upper_case};

/// A node's `:TYPE`, like TypeScript's `UiWidgetType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiWidgetType {
    Unknown,
    Area,
    Basic,
    Button,
    Graphic,
    Text,
    Screen,
    ListBox,
}

impl UiWidgetType {
    pub const ALL: [Self; 8] = [
        Self::Unknown,
        Self::Area,
        Self::Basic,
        Self::Button,
        Self::Graphic,
        Self::Text,
        Self::Screen,
        Self::ListBox,
    ];

    /// The name the scripts use, such as `UI_TYPE_LIST_BOX`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "UI_TYPE_UNKNOWN",
            Self::Area => "UI_TYPE_AREA",
            Self::Basic => "UI_TYPE_BASIC",
            Self::Button => "UI_TYPE_BUTTON",
            Self::Graphic => "UI_TYPE_GRAPHIC",
            Self::Text => "UI_TYPE_TEXT",
            Self::Screen => "UI_TYPE_SCREEN",
            Self::ListBox => "UI_TYPE_LIST_BOX",
        }
    }

    /// The type named exactly `name` (already uppercased), if any.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|widget_type| widget_type.name() == name)
    }
}

impl fmt::Display for UiWidgetType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// An RGBA colour, each channel already masked to a byte.
pub type RgbaColor = [u8; 4];
/// A pair of JavaScript numbers, such as a position or size.
pub type Vec2 = [f64; 2];

/// A `:CONNECTION`: which object focus moves to from `source_id` in each direction (`None` for an empty token or
/// `none` in any case).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiConnectionSpec {
    pub source_id: String,
    pub up: Option<String>,
    pub down: Option<String>,
    pub left: Option<String>,
    pub right: Option<String>,
}

/// Which tag declared a [`UiResourceDecl`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiResourceKind {
    /// `:CREATE_TEXTURE_GRAPHIC`.
    Graphic,
    /// `:CREATE_TEXTURE_GRAPHIC_COLLECTION`.
    Collection,
}

impl UiResourceKind {
    /// TypeScript's name for the kind: `graphic` or `collection`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Graphic => "graphic",
            Self::Collection => "collection",
        }
    }
}

/// A `:CREATE_TEXTURE_GRAPHIC` or `:CREATE_TEXTURE_GRAPHIC_COLLECTION` declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct UiResourceDecl {
    pub kind: UiResourceKind,
    pub path: String,
    pub arg0: f64,
    pub arg1: f64,
}

/// A UI widget and its children, with every field TypeScript's `UiNode` has.
#[derive(Clone, Debug, PartialEq)]
pub struct UiNode {
    pub widget_type: UiWidgetType,
    pub object_id: String,
    /// The `:INHERIT` argument the node was made from.
    pub inherited_from: Option<String>,
    pub animation_type: f64,
    pub autosize: f64,
    pub clear: f64,
    pub drawable: f64,
    pub stretch_graphic: f64,
    /// `Math.trunc` of the parsed float.
    pub word_wrap: f64,
    pub flip_graphic: [f64; 2],
    pub font: f64,
    pub highlighted_font: f64,
    pub item_number: f64,
    /// `None` for `:TEXT 0`.
    pub text: Option<String>,
    pub text_justify: f64,
    /// `None` for an empty token or `none` in any case.
    pub texture_enum: Option<String>,
    pub colour: RgbaColor,
    pub colour_start: Option<RgbaColor>,
    pub colour_end: Option<RgbaColor>,
    pub highlighted_colour: RgbaColor,
    pub font_colour: RgbaColor,
    pub font_colour_start: Option<RgbaColor>,
    pub highlighted_font_colour: RgbaColor,
    pub highlighted_font_colour_start: Option<RgbaColor>,
    /// Positions, sizes, offsets and times are snapped to multiples of 1/4096.
    pub position_start: Vec2,
    pub position_end: Vec2,
    pub size: Vec2,
    pub size_start: Option<Vec2>,
    pub size_end: Option<Vec2>,
    pub justify_offset: Vec2,
    pub time_length: f64,
    pub offset_time: f64,
    pub children: Vec<UiNode>,
}

impl UiNode {
    /// A node with TypeScript's defaults (`createDefaultNode`).
    pub fn new(widget_type: UiWidgetType) -> Self {
        const WHITE: RgbaColor = [255; 4];
        Self {
            widget_type,
            object_id: String::new(),
            inherited_from: None,
            animation_type: 0.0,
            autosize: 0.0,
            clear: 1.0,
            drawable: 1.0,
            stretch_graphic: 0.0,
            word_wrap: 0.0,
            flip_graphic: [0.0, 0.0],
            font: 0.0,
            highlighted_font: 0.0,
            item_number: -1.0,
            text: None,
            text_justify: 0.0,
            texture_enum: None,
            colour: WHITE,
            colour_start: None,
            colour_end: None,
            highlighted_colour: WHITE,
            font_colour: WHITE,
            font_colour_start: None,
            highlighted_font_colour: WHITE,
            highlighted_font_colour_start: None,
            position_start: [0.0, 0.0],
            position_end: [0.0, 0.0],
            size: [1.0, 1.0],
            size_start: None,
            size_end: None,
            justify_offset: [0.0, 0.0],
            time_length: 0.0,
            offset_time: 0.0,
            children: Vec::new(),
        }
    }

    /// A copy of every field but the children.
    fn without_children(&self) -> Self {
        Self {
            widget_type: self.widget_type,
            object_id: self.object_id.clone(),
            inherited_from: self.inherited_from.clone(),
            animation_type: self.animation_type,
            autosize: self.autosize,
            clear: self.clear,
            drawable: self.drawable,
            stretch_graphic: self.stretch_graphic,
            word_wrap: self.word_wrap,
            flip_graphic: self.flip_graphic,
            font: self.font,
            highlighted_font: self.highlighted_font,
            item_number: self.item_number,
            text: self.text.clone(),
            text_justify: self.text_justify,
            texture_enum: self.texture_enum.clone(),
            colour: self.colour,
            colour_start: self.colour_start,
            colour_end: self.colour_end,
            highlighted_colour: self.highlighted_colour,
            font_colour: self.font_colour,
            font_colour_start: self.font_colour_start,
            highlighted_font_colour: self.highlighted_font_colour,
            highlighted_font_colour_start: self.highlighted_font_colour_start,
            position_start: self.position_start,
            position_end: self.position_end,
            size: self.size,
            size_start: self.size_start,
            size_end: self.size_end,
            justify_offset: self.justify_offset,
            time_length: self.time_length,
            offset_time: self.offset_time,
            children: Vec::new(),
        }
    }
}

/// What a script parses to, like TypeScript's `ParsedUiScript`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedUiScript {
    /// The nodes made outside any block (or in a block opened before the first node).
    pub roots: Vec<UiNode>,
    pub connections: Vec<UiConnectionSpec>,
    pub resources: Vec<UiResourceDecl>,
    /// What the parser skipped or recovered from, in order, worded as TypeScript words it.
    pub diagnostics: Vec<String>,
    /// How many `:E}*****<<<` closed an open block.
    pub balanced_blocks: usize,
}

/// Resolves a `:READ_SCRIPT_FILE` path (as written, backslashes and all) to the included script's text.
pub type ReadUiFile<'a> = &'a dyn Fn(&str) -> Option<String>;

/// How [`parse_ui_script`] resolves includes and templates, like TypeScript's `UiScriptLoaderOptions`.
#[derive(Clone, Copy)]
pub struct UiScriptLoaderOptions<'a> {
    /// Resolves `:READ_SCRIPT_FILE`. Without it the tag is skipped with its argument.
    pub read_file: Option<ReadUiFile<'a>>,
    /// Templates `:INHERIT` looks up first, keyed by lowercased object id (see [`index_ui_templates`]).
    pub templates: Option<&'a JsMap<String, UiNode>>,
    /// How many blocks may be open at once, and how deep includes may nest. TypeScript's default is 20.
    pub max_depth: usize,
}

impl Default for UiScriptLoaderOptions<'_> {
    fn default() -> Self {
        Self {
            read_file: None,
            templates: None,
            max_depth: 20,
        }
    }
}

impl fmt::Debug for UiScriptLoaderOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiScriptLoaderOptions")
            .field("read_file", &self.read_file.map(|_| "<fn>"))
            .field("templates", &self.templates.map(JsMap::len))
            .field("max_depth", &self.max_depth)
            .finish()
    }
}

/// Why a script could not be parsed: TypeScript throws for these, with the same messages.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// A block opened while `max_depth` blocks were already open.
    NestingDepth { max_depth: usize },
    /// A script included itself, directly or through others. `path` is the argument as written.
    CyclicInclude { path: String },
    /// An include nested `max_depth` includes deep.
    IncludeDepth { max_depth: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NestingDepth { max_depth } => write!(f, "UI nesting depth exceeded {max_depth}"),
            Self::CyclicInclude { path } => write!(f, "Cyclic :READ_SCRIPT_FILE include: {path}"),
            Self::IncludeDepth { max_depth } => write!(f, ":READ_SCRIPT_FILE depth exceeded {max_depth}"),
        }
    }
}

impl std::error::Error for Error {}

/// Decodes a script's bytes as `TextDecoder()` does (TypeScript's `vfs.readText`): one leading UTF-8 byte order mark
/// is dropped and each maximal invalid subsequence becomes U+FFFD.
pub fn decode_ui_source(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn is_separator(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b',')
}

/// Splits a script into tokens like TypeScript's `tokenizeUi`: whitespace and `,` separate them, `//` outside a token
/// in quotes comments out the rest of the line (and ends an unquoted token), and a `"` starts a token that runs to the
/// next `"`, or to the end of the input when there is none.
pub fn tokenize_ui(source: &str) -> Vec<&str> {
    // Every delimiter is ASCII, so byte offsets always fall on character boundaries.
    let bytes = source.as_bytes();
    let comment_at = |at: usize| bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'/');
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if is_separator(bytes[at]) {
            at += 1;
        } else if comment_at(at) {
            at += 2;
            while at < bytes.len() && !matches!(bytes[at], b'\n' | b'\r') {
                at += 1;
            }
        } else if bytes[at] == b'"' {
            let start = at + 1;
            at = start;
            while at < bytes.len() && bytes[at] != b'"' {
                at += 1;
            }
            tokens.push(&source[start..at]);
            at = (at + 1).min(bytes.len());
        } else {
            let start = at;
            while at < bytes.len() && !is_separator(bytes[at]) && !comment_at(at) {
                at += 1;
            }
            tokens.push(&source[start..at]);
        }
    }
    tokens
}

fn ascii_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|byte| byte.is_ascii_digit()).count()
}

/// `Number.parseInt` or `Number.parseFloat` of a prefix the tolerant parsers matched: Rust's float parsing is correctly
/// rounded at any length, as V8's is, and keeps the sign of `-0`.
fn js_number(matched: &str) -> f64 {
    matched
        .parse()
        .expect("the tolerant parsers only match decimal literals Rust parses")
}

/// TypeScript's `parseIntTolerant`: `TEXT_JUSTIFY_CENTRE` (in any case JavaScript's `toUpperCase` maps to it) is 0, else
/// `Number.parseInt` of the leading `[+-]?\d+`, with a diagnostic when that is not the whole token and 0 when there is
/// none.
pub fn parse_int_tolerant(token: &str, diagnostics: &mut Vec<String>) -> f64 {
    if to_upper_case(token) == "TEXT_JUSTIFY_CENTRE" {
        return 0.0;
    }
    let bytes = token.as_bytes();
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = ascii_digits(&bytes[sign..]);
    if digits == 0 {
        diagnostics.push(format!("Non-integer token \"{token}\" defaulted to 0"));
        return 0.0;
    }
    let matched = &token[..sign + digits];
    if matched.len() != token.len() {
        diagnostics.push(format!("Recovered malformed integer token \"{token}\" -> {matched}"));
    }
    js_number(matched)
}

/// The length of the prefix `^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?` matches, if it matches.
fn float_prefix(bytes: &[u8]) -> Option<usize> {
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let integer = ascii_digits(&bytes[at..]);
    if integer > 0 {
        at += integer;
        if bytes.get(at) == Some(&b'.') {
            at += 1;
            at += ascii_digits(&bytes[at..]);
        }
    } else if bytes.get(at) == Some(&b'.') && bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
        at += 1;
        at += ascii_digits(&bytes[at..]);
    } else {
        return None;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exponent = at + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let digits = ascii_digits(&bytes[exponent..]);
        if digits > 0 {
            at = exponent + digits;
        }
    }
    Some(at)
}

/// TypeScript's `parseFloatTolerant`: `Number.parseFloat` of the leading decimal literal, with a diagnostic when that
/// is not the whole token and 0 when there is none, snapped to 1/4096 when `snap` is set.
pub fn parse_float_tolerant(token: &str, snap: bool, diagnostics: &mut Vec<String>) -> f64 {
    let Some(length) = float_prefix(token.as_bytes()) else {
        diagnostics.push(format!("Non-float token \"{token}\" defaulted to 0"));
        return 0.0;
    };
    let matched = &token[..length];
    if length != token.len() {
        diagnostics.push(format!("Recovered malformed float token \"{token}\" -> {matched}"));
    }
    let value = js_number(matched);
    if snap { snap4096(value) } else { value }
}

/// TypeScript's `parseByte`: `parseIntTolerant(token) & 0xff`, where `&` takes `ToInt32` of the number first
/// (infinity is 0, huge values wrap modulo 2^32).
pub fn parse_byte(token: &str, diagnostics: &mut Vec<String>) -> u8 {
    let value = parse_int_tolerant(token, diagnostics);
    if !value.is_finite() {
        return 0;
    }
    // ToInt32's low byte is the truncated value modulo 256, which `rem_euclid` computes exactly.
    value.trunc().rem_euclid(256.0) as u8
}

/// JavaScript's `Math.round`: the nearest integer, ties toward +∞, keeping `-0` and giving `-0` for values in
/// `[-0.5, -0)`.
pub fn js_round(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let floor = value.floor();
    // Exact: a double minus its floor is representable.
    let rounded = if value - floor >= 0.5 { floor + 1.0 } else { floor };
    if rounded == 0.0 && value < 0.0 { -0.0 } else { rounded }
}

/// TypeScript's `snap4096`: `Math.round(value * 4096) / 4096`.
pub fn snap4096(value: f64) -> f64 {
    js_round(value * 4096.0) / 4096.0
}

/// TypeScript's `indexUiTemplates`: adds each node with an object id to `map` under its lowercased id unless the id is
/// already there, siblings before their children, so a top-level template is never shadowed by a nested node with the
/// same id. TypeScript stores the nodes themselves; this stores copies, which is the same since templates are never
/// changed once indexed.
pub fn index_ui_templates(nodes: &[UiNode], map: &mut JsMap<String, UiNode>) {
    for node in nodes {
        if !node.object_id.is_empty() {
            let key = to_lower_case(&node.object_id);
            if !map.contains_key(&key) {
                map.set(key, node.clone());
            }
        }
    }
    for node in nodes {
        index_ui_templates(&node.children, map);
    }
}

/// TypeScript's `cloneUiNode`: a deep copy.
pub fn clone_ui_node(node: &UiNode) -> UiNode {
    node.clone()
}

/// TypeScript's `collectUiNodes`: every node, each before its children (depth-first, in order).
pub fn collect_ui_nodes(roots: &[UiNode]) -> Vec<&UiNode> {
    let mut out = Vec::new();
    let mut stack: Vec<&UiNode> = roots.iter().rev().collect();
    while let Some(node) = stack.pop() {
        out.push(node);
        stack.extend(node.children.iter().rev());
    }
    out
}

/// Parses a script like TypeScript's `parseUiScript`. See the module docs.
///
/// # Errors
///
/// [`Error`] where TypeScript throws: a block opened `max_depth` deep, or an include that is cyclic or nested
/// `max_depth` deep.
pub fn parse_ui_script(source: &str, options: &UiScriptLoaderOptions<'_>) -> Result<ParsedUiScript, Error> {
    let mut parser = Parser {
        options,
        arena: Arena::default(),
        roots: Vec::new(),
        local_index: HashMap::new(),
        connections: Vec::new(),
        resources: Vec::new(),
        diagnostics: Vec::new(),
        include_stack: HashSet::new(),
        balanced_blocks: 0,
        parent_stack: Vec::new(),
    };
    parser.parse_tokens(&tokenize_ui(source), 0)?;
    if !parser.parent_stack.is_empty() {
        let open = parser.parent_stack.len();
        parser.diagnostics.push(format!("Unclosed UI blocks remaining: {open}"));
    }
    Ok(ParsedUiScript {
        roots: parser.arena.into_trees(&parser.roots),
        connections: parser.connections,
        resources: parser.resources,
        diagnostics: parser.diagnostics,
        balanced_blocks: parser.balanced_blocks,
    })
}

/// The parse's nodes, each with its children's indexes. A child is always allocated after its parent, which
/// [`Arena::into_trees`] relies on.
#[derive(Default)]
struct Arena {
    nodes: Vec<UiNode>,
    children: Vec<Vec<usize>>,
}

impl Arena {
    fn alloc(&mut self, node: UiNode) -> usize {
        self.nodes.push(node);
        self.children.push(Vec::new());
        self.nodes.len() - 1
    }

    /// `cloneUiNode` of a node of this parse, as it is now.
    fn clone_subtree(&mut self, from: usize) -> usize {
        let root = self.alloc(self.nodes[from].clone());
        let mut stack = vec![(from, root)];
        while let Some((from, to)) = stack.pop() {
            for at in 0..self.children[from].len() {
                let child = self.children[from][at];
                let copy = self.alloc(self.nodes[child].clone());
                self.children[to].push(copy);
                stack.push((child, copy));
            }
        }
        root
    }

    /// `cloneUiNode` of a template.
    fn import(&mut self, template: &UiNode) -> usize {
        let root = self.alloc(template.without_children());
        let mut stack = vec![(template, root)];
        while let Some((from, to)) = stack.pop() {
            for child in &from.children {
                let copy = self.alloc(child.without_children());
                self.children[to].push(copy);
                stack.push((child, copy));
            }
        }
        root
    }

    /// The owned trees under `roots`. Each node has one parent and a higher index than it, so building from the last
    /// index down finds every child already built.
    fn into_trees(self, roots: &[usize]) -> Vec<UiNode> {
        let mut built: Vec<Option<UiNode>> = self.nodes.into_iter().map(Some).collect();
        for (index, children) in self.children.into_iter().enumerate().rev() {
            let children = children
                .into_iter()
                .map(|child| built[child].take().expect("each node has one parent"))
                .collect();
            if let Some(node) = built[index].as_mut() {
                node.children = children;
            }
        }
        roots
            .iter()
            .map(|&root| built[root].take().expect("each root is attached once"))
            .collect()
    }
}

/// The tokens of one script, read like TypeScript's `next()`: an empty token past the end.
struct Tokens<'t, 's> {
    tokens: &'t [&'s str],
    at: usize,
}

impl<'s> Tokens<'_, 's> {
    fn next(&mut self) -> &'s str {
        let token = self.tokens.get(self.at).copied().unwrap_or("");
        self.at = (self.at + 1).min(self.tokens.len());
        token
    }
}

struct Parser<'o, 'a> {
    options: &'o UiScriptLoaderOptions<'a>,
    arena: Arena,
    roots: Vec<usize>,
    /// Nodes by lowercased `:OBJECT_ID`, the last one set winning.
    local_index: HashMap<String, usize>,
    connections: Vec<UiConnectionSpec>,
    resources: Vec<UiResourceDecl>,
    diagnostics: Vec<String>,
    /// The normalized paths of the includes being parsed.
    include_stack: HashSet<String>,
    balanced_blocks: usize,
    /// The nodes whose blocks are open (`None` for a block opened with no current node), shared by includes.
    parent_stack: Vec<Option<usize>>,
}

/// The integer field a tag sets.
fn int_field<'n>(node: &'n mut UiNode, tag: &str) -> &'n mut f64 {
    match tag {
        "ANIMATION_TYPE" => &mut node.animation_type,
        "AUTOSIZE" => &mut node.autosize,
        "CLEAR" => &mut node.clear,
        "DRAWABLE" => &mut node.drawable,
        "STRETCH_GRAPHIC" => &mut node.stretch_graphic,
        "FONT" => &mut node.font,
        "HIGHLIGHTED_FONT" => &mut node.highlighted_font,
        "ITEM_NUMBER" => &mut node.item_number,
        "TEXT_JUSTIFY" => &mut node.text_justify,
        _ => unreachable!("not an integer tag: {tag}"),
    }
}

/// The time field a tag sets.
fn time_field<'n>(node: &'n mut UiNode, tag: &str) -> &'n mut f64 {
    match tag {
        "TIME_LENGTH" => &mut node.time_length,
        _ => &mut node.offset_time,
    }
}

/// Sets the colour field a tag names.
fn set_colour(node: &mut UiNode, tag: &str, colour: RgbaColor) {
    match tag {
        "COLOUR" => node.colour = colour,
        "COLOUR_START" => node.colour_start = Some(colour),
        "COLOUR_END" => node.colour_end = Some(colour),
        "HIGHLIGHTED_COLOUR" => node.highlighted_colour = colour,
        "FONT_COLOUR" => node.font_colour = colour,
        "FONT_COLOUR_START" => node.font_colour_start = Some(colour),
        "HIGHLIGHTED_FONT_COLOUR" => node.highlighted_font_colour = colour,
        "HIGHLIGHTED_FONT_COLOUR_START" => node.highlighted_font_colour_start = Some(colour),
        _ => unreachable!("not a colour tag: {tag}"),
    }
}

/// Sets the pair field a tag names.
fn set_vec2(node: &mut UiNode, tag: &str, value: Vec2) {
    match tag {
        "POSITION_START" => node.position_start = value,
        "POSITION_END" => node.position_end = value,
        "SIZE" => node.size = value,
        "SIZE_START" => node.size_start = Some(value),
        "SIZE_END" => node.size_end = Some(value),
        "JUSTIFY_OFFSET" => node.justify_offset = value,
        _ => unreachable!("not a pair tag: {tag}"),
    }
}

/// `None` for an empty token or `none` in any case, as `:CONNECTION` and `:TEXTURE_ENUM` read them.
fn none_if_empty(token: &str) -> Option<String> {
    (!token.is_empty() && to_lower_case(token) != "none").then(|| token.to_owned())
}

impl Parser<'_, '_> {
    /// Attaches a new node to the innermost open block's node, or to the roots, and makes it current.
    fn attach(&mut self, node: usize, current: &mut Option<usize>) {
        match self.parent_stack.last().copied().flatten() {
            Some(parent) => self.arena.children[parent].push(node),
            None => self.roots.push(node),
        }
        *current = Some(node);
    }

    /// TypeScript's `parseTokens`: parses one script's tokens and returns its last current node.
    fn parse_tokens(&mut self, tokens: &[&str], depth: usize) -> Result<Option<usize>, Error> {
        let max_depth = self.options.max_depth;
        let mut current: Option<usize> = None;
        let mut tokens = Tokens { tokens, at: 0 };
        while tokens.at < tokens.tokens.len() {
            let raw = tokens.next();
            if !raw.starts_with(':') {
                self.diagnostics.push(format!("Ignored non-tag token \"{raw}\""));
                continue;
            }
            // Recovers a doubled leading colon (`::OBJECT_ID` in 3DDEBUG/CAMDISP.UI).
            let tag = to_upper_case(raw.trim_start_matches(':'));
            match tag.as_str() {
                "S{*****>>>" => {
                    if self.parent_stack.len() >= max_depth {
                        return Err(Error::NestingDepth { max_depth });
                    }
                    self.parent_stack.push(current);
                }
                "E}*****<<<" => match self.parent_stack.pop() {
                    Some(parent) => {
                        current = parent;
                        self.balanced_blocks += 1;
                    }
                    None => self.diagnostics.push("Unmatched closing block :E}*****<<<".to_owned()),
                },
                "TYPE" => {
                    let widget_type =
                        UiWidgetType::from_name(&to_upper_case(tokens.next())).unwrap_or(UiWidgetType::Unknown);
                    let node = self.arena.alloc(UiNode::new(widget_type));
                    self.attach(node, &mut current);
                }
                "INHERIT" => {
                    let target = tokens.next();
                    let key = to_lower_case(target);
                    let node = match self.options.templates.and_then(|templates| templates.get(&key)) {
                        Some(template) => self.arena.import(template),
                        None => match self.local_index.get(&key) {
                            Some(&local) => self.arena.clone_subtree(local),
                            None => self.arena.alloc(UiNode::new(UiWidgetType::Basic)),
                        },
                    };
                    self.arena.nodes[node].inherited_from = Some(target.to_owned());
                    self.attach(node, &mut current);
                }
                "READ_SCRIPT_FILE" => {
                    let path = tokens.next();
                    if let Some(read_file) = self.options.read_file {
                        let normalized = to_lower_case(&path.replace('\\', "/"));
                        if self.include_stack.contains(&normalized) {
                            return Err(Error::CyclicInclude { path: path.to_owned() });
                        }
                        if depth >= max_depth {
                            return Err(Error::IncludeDepth { max_depth });
                        }
                        match read_file(path) {
                            None => self.diagnostics.push(format!("Missing included UI script: {path}")),
                            Some(included) => {
                                self.include_stack.insert(normalized.clone());
                                let result = self.parse_tokens(&tokenize_ui(&included), depth + 1)?;
                                self.include_stack.remove(&normalized);
                                if result.is_some() {
                                    current = result;
                                }
                            }
                        }
                    }
                }
                "CONNECTION" => {
                    let source_id = tokens.next().to_owned();
                    let [up, down, left, right] = [(); 4].map(|()| none_if_empty(tokens.next()));
                    self.connections.push(UiConnectionSpec {
                        source_id,
                        up,
                        down,
                        left,
                        right,
                    });
                }
                "CREATE_TEXTURE_GRAPHIC" | "CREATE_TEXTURE_GRAPHIC_COLLECTION" => {
                    let path = tokens.next().to_owned();
                    let arg0 = parse_int_tolerant(tokens.next(), &mut self.diagnostics);
                    let arg1 = parse_int_tolerant(tokens.next(), &mut self.diagnostics);
                    let kind = if tag == "CREATE_TEXTURE_GRAPHIC" {
                        UiResourceKind::Graphic
                    } else {
                        UiResourceKind::Collection
                    };
                    self.resources.push(UiResourceDecl { kind, path, arg0, arg1 });
                }
                "OBJECT_ID" => {
                    let id = tokens.next();
                    if let Some(node) = current {
                        self.arena.nodes[node].object_id = id.to_owned();
                        if !id.is_empty() {
                            self.local_index.insert(to_lower_case(id), node);
                        }
                    }
                }
                "ANIMATION_TYPE" | "AUTOSIZE" | "CLEAR" | "DRAWABLE" | "STRETCH_GRAPHIC" | "FONT"
                | "HIGHLIGHTED_FONT" | "ITEM_NUMBER" | "TEXT_JUSTIFY" => {
                    let token = tokens.next();
                    if let Some(node) = current {
                        *int_field(&mut self.arena.nodes[node], &tag) =
                            parse_int_tolerant(token, &mut self.diagnostics);
                    }
                }
                "WORD_WRAP" => {
                    let token = tokens.next();
                    if let Some(node) = current {
                        self.arena.nodes[node].word_wrap =
                            parse_float_tolerant(token, false, &mut self.diagnostics).trunc();
                    }
                }
                "FLIP_GRAPHIC" => {
                    let x = parse_int_tolerant(tokens.next(), &mut self.diagnostics);
                    let y = parse_int_tolerant(tokens.next(), &mut self.diagnostics);
                    if let Some(node) = current {
                        self.arena.nodes[node].flip_graphic = [x, y];
                    }
                }
                "TEXT" => {
                    let value = tokens.next();
                    if let Some(node) = current {
                        self.arena.nodes[node].text = (value != "0").then(|| value.to_owned());
                    }
                }
                "TEXTURE_ENUM" => {
                    let value = tokens.next();
                    if let Some(node) = current {
                        self.arena.nodes[node].texture_enum = none_if_empty(value);
                    }
                }
                "COLOUR"
                | "COLOUR_START"
                | "COLOUR_END"
                | "HIGHLIGHTED_COLOUR"
                | "FONT_COLOUR"
                | "FONT_COLOUR_START"
                | "HIGHLIGHTED_FONT_COLOUR"
                | "HIGHLIGHTED_FONT_COLOUR_START" => {
                    let colour = [(); 4].map(|()| parse_byte(tokens.next(), &mut self.diagnostics));
                    if let Some(node) = current {
                        set_colour(&mut self.arena.nodes[node], &tag, colour);
                    }
                }
                "POSITION_START" | "POSITION_END" | "SIZE" | "SIZE_START" | "SIZE_END" | "JUSTIFY_OFFSET" => {
                    let value = [(); 2].map(|()| parse_float_tolerant(tokens.next(), true, &mut self.diagnostics));
                    if let Some(node) = current {
                        set_vec2(&mut self.arena.nodes[node], &tag, value);
                    }
                }
                "TIME_LENGTH" | "OFFSET_TIME" => {
                    let token = tokens.next();
                    if let Some(node) = current {
                        *time_field(&mut self.arena.nodes[node], &tag) =
                            parse_float_tolerant(token, true, &mut self.diagnostics);
                    }
                }
                // Registered no-op tags that take no arguments in the PC loader.
                "HIGHLIGHTED_POSITION"
                | "HIGHLIGHTED_POSITION_START"
                | "HIGHLIGHTED_SIZE"
                | "HIGHLIGHTED_SIZE_START"
                | "UNKNOWN" => {}
                _ => self.diagnostics.push(format!("Unknown UI tag :{tag}")),
            }
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests;
