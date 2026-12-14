//! A `.UI` screen at run time: ports `engine/src/ui/uiRuntime.ts`'s `UiScreenInstance`, the node tree a front-end
//! screen is drawn from, with its animation clocks, focus, code-set texts, textures, sizes and list rows, and the
//! MENUBAR selection bar. [`UiScreen::draw_items`] resolves it into what `draw` paints, item for item as TypeScript's
//! `getDrawItems` does.

use std::collections::HashMap;

use fr3_formats::js_map::JsMap;
use fr3_formats::pcg::{UiTextureTarget, resolve_ui_texture_ref};
use fr3_formats::tlate::lookup_translation;
use fr3_formats::ui_script::{
    RgbaColor, UiNode, UiScriptLoaderOptions, UiWidgetType, Vec2, decode_ui_source, index_ui_templates, parse_ui_script,
};

use super::assets::UiAssets;

/// The virtual screen the scripts author pixel sizes in.
pub const UI_VIRTUAL_WIDTH: f64 = 640.0;
pub const UI_VIRTUAL_HEIGHT: f64 = 480.0;

/// `cellHeight` of each `fontbase.dat` slot, for list rows when a font is missing.
pub const FONTBASE_CELL_HEIGHTS: [f64; 6] = [26.0, 23.0, 17.0, 20.0, 48.0, 13.0];
/// Mean glyph advance of each slot, for word-wrapped list rows when a font is missing.
pub const FONTBASE_AVG_ADVANCE: [f64; 6] = [11.0, 12.0, 8.5, 10.0, 25.0, 7.0];

const DEFAULT_ICON: &str = "GRAPHICS\\GAME\\COMMON\\PC\\PCENTER.PSD";
const MAX_FRAME_STEP: f64 = 0.5;
const CLAMPED_FRAME_STEP: f64 = 0.05;

/// A rectangle in normalized screen space (0..1 across and down).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub const UNIT_RECT: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 1.0,
    height: 1.0,
};

impl UiRect {
    pub fn intersect(&self, b: &UiRect) -> UiRect {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        let right = (self.x + self.width).min(b.x + b.width);
        let bottom = (self.y + self.height).min(b.y + b.height);
        UiRect {
            x,
            y,
            width: (right - x).max(0.0),
            height: (bottom - y).max(0.0),
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.width > 0.0
            && self.height > 0.0
            && x >= self.x
            && x <= self.x + self.width
            && y >= self.y
            && y <= self.y + self.height
    }
}

/// Which way focus moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

const DIRECTIONS: [Direction; 4] = [Direction::Up, Direction::Down, Direction::Left, Direction::Right];

/// One row of a list box.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub text: String,
    /// RGBA 0..255; the list's FONT_COLOUR when `None`.
    pub colour: Option<RgbaColor>,
}

impl ListRow {
    pub fn new(text: impl Into<String>) -> ListRow {
        ListRow {
            text: text.into(),
            colour: None,
        }
    }
}

/// What one node paints, like TypeScript's `ResolvedUiDrawItem`.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawItem {
    pub id: String,
    pub rect: UiRect,
    pub texture: Option<UiTextureTarget>,
    pub color: [f64; 4],
    pub flip: [bool; 2],
    pub text: Option<String>,
    pub font: usize,
    pub text_color: [f64; 4],
    pub text_justify: f64,
    pub word_wrap: bool,
    pub highlighted: bool,
    pub enabled: bool,
    pub button: bool,
    /// `CLEAR 0` with no texture: fill `rect` with `color`.
    pub fill: bool,
    pub graphic_rect: UiRect,
    /// `[u0, v0, u1, v1]` of the texture's logical image, for `STRETCH_GRAPHIC 0` crops.
    pub uv_rect: Option<[f64; 4]>,
    pub text_rect: UiRect,
    /// `(list index in nodes, row)` for rows of a list box.
    pub list_row: Option<(String, usize)>,
    pub clip_rect: UiRect,
}

struct Node {
    source: UiNode,
    parent: Option<usize>,
    links: [Option<usize>; 4],
    enabled: bool,
    visible: Option<bool>,
    raw_text: Option<String>,
    clock: f64,
    backwards: bool,
    size_override: Option<Vec2>,
    list_rows: Option<Vec<ListRow>>,
    texture_cleared: bool,
}

struct SelectionBar {
    bar: usize,
    left: Vec<usize>,
    right: Vec<usize>,
}

fn end_time(node: &UiNode) -> f64 {
    (node.offset_time + node.time_length.max(0.0)).max(0.0)
}

fn blend(start: f64, end: f64, t: f64) -> f64 {
    start + (end - start) * t
}

fn blend_color(start: RgbaColor, end: RgbaColor, t: f64) -> [f64; 4] {
    std::array::from_fn(|i| blend(f64::from(start[i]), f64::from(end[i]), t))
}

fn color(c: RgbaColor) -> [f64; 4] {
    c.map(f64::from)
}

/// The text box of a node: TypeScript's `justifiedTextRect` (fr3.exe `0x48eb80`).
pub fn justified_text_rect(rect: UiRect, justify: f64, offset: Vec2) -> UiRect {
    let j = if justify.is_nan() {
        0
    } else {
        justify.trunc().clamp(0.0, 8.0) as i32
    };
    let (h, v) = (j % 3, j / 3);
    let dx = match h {
        1 => offset[0] * rect.width,
        2 => -offset[0] * rect.width - 2.0 / UI_VIRTUAL_WIDTH,
        _ => 0.0,
    };
    let dy = match v {
        1 => offset[1] * rect.height,
        2 => -offset[1] * rect.height - 2.0 / UI_VIRTUAL_HEIGHT,
        _ => 0.0,
    };
    UiRect {
        x: rect.x + dx,
        y: rect.y + dy,
        ..rect
    }
}

/// fr3's word wrap: `|` and newlines break, then greedy space-separated words within `max_width`.
pub fn wrap_ui_text_lines(text: &str, max_width: f64, measure: &dyn Fn(&str) -> f64) -> Vec<String> {
    let mut lines = Vec::new();
    for segment in text.replace("\r\n", "|").replace('\n', "|").split('|') {
        if max_width.is_nan() || max_width <= 0.0 || !max_width.is_finite() {
            lines.push(segment.to_owned());
            continue;
        }
        let mut current = String::new();
        for word in segment.split(' ') {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && measure(&candidate) > max_width {
                lines.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = candidate;
            }
        }
        lines.push(current);
    }
    lines
}

/// A front-end screen from its `.UI` script.
pub struct UiScreen {
    /// The root's object id.
    pub id: String,
    nodes: Vec<Node>,
    ids: HashMap<String, Vec<usize>>,
    focus: Option<usize>,
    last_focus: Option<usize>,
    selection_bar: Option<SelectionBar>,
}

fn normalize(id: &str) -> String {
    id.to_ascii_lowercase()
}

impl UiScreen {
    /// Loads `path` (`UI/GAMEF.UI`) with the common templates (`COMOBJ.UI`, `STD_OBJS.UI`), as `UiScreenInstance.load`
    /// does.
    pub fn load(assets: &UiAssets, path: &str) -> Result<UiScreen, String> {
        let source = assets
            .read_script(path)
            .ok_or_else(|| format!("missing UI script {path}"))?;
        let read = |p: &str| assets.read_script(p);
        let mut templates = JsMap::new();
        for common in ["UI/COMOBJ/COMOBJ.UI", "UI/STD_OBJS.UI"] {
            let Some(text) = assets.read_script(common) else {
                continue;
            };
            let parsed = parse_ui_script(
                &text,
                &UiScriptLoaderOptions {
                    read_file: Some(&read),
                    templates: Some(&templates),
                    max_depth: 20,
                },
            )
            .map_err(|e| format!("{common}: {e}"))?;
            index_ui_templates(&parsed.roots, &mut templates);
        }
        let parsed = parse_ui_script(
            &source,
            &UiScriptLoaderOptions {
                read_file: Some(&read),
                templates: Some(&templates),
                max_depth: 20,
            },
        )
        .map_err(|e| format!("{path}: {e}"))?;
        let mut screen = UiScreen {
            id: parsed.roots.first().map(|r| r.object_id.clone()).unwrap_or_default(),
            nodes: Vec::new(),
            ids: HashMap::new(),
            focus: None,
            last_focus: None,
            selection_bar: None,
        };
        for root in &parsed.roots {
            screen.add(root, None);
        }
        for spec in &parsed.connections {
            let sources = screen.ids.get(&normalize(&spec.source_id)).cloned().unwrap_or_default();
            for node in sources {
                for (d, target_id) in [&spec.up, &spec.down, &spec.left, &spec.right].into_iter().enumerate() {
                    let target = target_id.as_ref().and_then(|id| {
                        let candidates = screen.ids.get(&normalize(id))?;
                        candidates
                            .iter()
                            .copied()
                            .find(|&c| screen.nodes[c].parent == screen.nodes[node].parent)
                            .or_else(|| (candidates.len() == 1).then(|| candidates[0]))
                    });
                    screen.nodes[node].links[d] = target;
                }
            }
        }
        screen.repair_focus();
        screen.last_focus = screen.focus;
        Ok(screen)
    }

    fn add(&mut self, source: &UiNode, parent: Option<usize>) {
        let backwards = source.animation_type == 1.0 || source.animation_type == 4.0;
        let mut own = source.clone();
        own.children = Vec::new();
        let index = self.nodes.len();
        self.nodes.push(Node {
            clock: if backwards { end_time(&own) } else { 0.0 },
            source: own,
            parent,
            links: [None; 4],
            enabled: true,
            visible: None,
            raw_text: None,
            backwards,
            size_override: None,
            list_rows: None,
            texture_cleared: false,
        });
        if !source.object_id.is_empty() {
            self.ids.entry(normalize(&source.object_id)).or_default().push(index);
        }
        for child in &source.children {
            self.add(child, Some(index));
        }
    }

    /// Advances the animation clocks (`UiScreenInstance.update`).
    pub fn update(&mut self, delta: f64) {
        if !delta.is_finite() || delta <= 0.0 {
            return;
        }
        let dt = if delta > MAX_FRAME_STEP {
            CLAMPED_FRAME_STEP
        } else {
            delta
        };
        if self.focus != self.last_focus {
            self.on_focus_changed();
        }
        for node in &mut self.nodes {
            let source = &node.source;
            let end = end_time(source);
            if end <= 0.0 {
                continue;
            }
            let kind = source.animation_type;
            if node.backwards {
                node.clock -= dt;
                if node.clock < 0.0 {
                    node.clock = 0.0;
                    if kind == 4.0 || kind == 3.0 {
                        node.backwards = false;
                    }
                }
                continue;
            }
            node.clock += dt;
            if node.clock - source.offset_time > source.time_length.max(0.0) {
                if kind == 2.0 {
                    node.clock = 0.0;
                } else if kind == 3.0 || kind == 4.0 {
                    node.backwards = true;
                } else {
                    node.clock = end;
                }
            }
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        let mut parts: Vec<String> = id.split('/').map(normalize).collect();
        let leaf = parts.pop()?;
        let matches = self.ids.get(&leaf)?;
        if parts.is_empty() {
            return matches.first().copied();
        }
        matches.iter().copied().find(|&node| {
            let mut current = self.nodes[node].parent;
            for part in parts.iter().rev() {
                while let Some(c) = current {
                    if normalize(&self.nodes[c].source.object_id) == *part {
                        break;
                    }
                    current = self.nodes[c].parent;
                }
                let Some(c) = current else { return false };
                current = self.nodes[c].parent;
            }
            true
        })
    }

    fn is_within(&self, node: usize, root: usize) -> bool {
        let mut current = Some(node);
        while let Some(c) = current {
            if c == root {
                return true;
            }
            current = self.nodes[c].parent;
        }
        false
    }

    fn find_within(&self, root: usize, id: &str) -> Option<usize> {
        self.ids
            .get(&normalize(id))?
            .iter()
            .copied()
            .find(|&n| self.is_within(n, root))
    }

    pub fn has(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// Sets a node's text key (`"0"` clears it), looked up in the translation table when drawn.
    pub fn set_text(&mut self, id: &str, key: Option<&str>) -> bool {
        let Some(n) = self.find(id) else { return false };
        let node = &mut self.nodes[n];
        node.source.text = key.filter(|k| *k != "0").map(str::to_owned);
        node.raw_text = None;
        true
    }

    /// Sets a node's text as it is drawn (no translation).
    pub fn set_text_raw(&mut self, id: &str, text: Option<&str>) -> bool {
        let Some(n) = self.find(id) else { return false };
        let node = &mut self.nodes[n];
        node.source.text = None;
        node.raw_text = text.map(str::to_owned);
        true
    }

    pub fn set_texture(&mut self, id: &str, texture: Option<&str>) -> bool {
        let Some(n) = self.find(id) else { return false };
        let node = &mut self.nodes[n];
        node.source.texture_enum = texture.map(str::to_owned);
        node.texture_cleared = texture.is_none();
        true
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.nodes[n].visible = Some(visible);
        self.repair_focus();
        true
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.nodes[n].enabled = enabled;
        self.repair_focus();
        true
    }

    /// Shows and enables a node, or hides and disables it.
    pub fn reveal(&mut self, id: &str, on: bool) {
        self.set_visible(id, on);
        self.set_enabled(id, on);
    }

    /// Code-set position in parent units (both POSITION_START and POSITION_END).
    pub fn set_position(&mut self, id: &str, x: f64, y: f64) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.nodes[n].source.position_start = [x, y];
        self.nodes[n].source.position_end = [x, y];
        true
    }

    /// Code-set size in parent units; `None` restores the script's. A `None` height keeps the current one.
    pub fn set_size(&mut self, id: &str, width: Option<f64>, height: Option<f64>) -> bool {
        let Some(n) = self.find(id) else { return false };
        let node = &mut self.nodes[n];
        node.size_override = width.map(|w| {
            [
                w,
                height.unwrap_or(node.size_override.map_or(node.source.size[1], |s| s[1])),
            ]
        });
        true
    }

    /// Code-set FONT, highlighted or not (`setNodeFont`).
    pub fn set_font(&mut self, id: &str, font: usize) -> bool {
        let Some(n) = self.find(id) else { return false };
        let source = &mut self.nodes[n].source;
        source.font = font as f64;
        source.highlighted_font = font as f64;
        true
    }

    /// Code-set TEXT_JUSTIFY, the script's codes (`% 3`: 1 left, 2 right, 0 centre) (`setNodeTextJustify`).
    pub fn set_text_justify(&mut self, id: &str, justify: i32) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.nodes[n].source.text_justify = f64::from(justify);
        true
    }

    pub fn set_time_length(&mut self, id: &str, seconds: f64) -> bool {
        let Some(n) = self.find(id) else { return false };
        if !seconds.is_finite() {
            return false;
        }
        self.nodes[n].source.time_length = seconds;
        true
    }

    /// Restarts a node's animation, and its subtree's.
    pub fn restart_animation(&mut self, id: &str) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.restart(n);
        true
    }

    fn restart(&mut self, root: usize) {
        for n in 0..self.nodes.len() {
            if n == root || self.is_within(n, root) {
                let node = &mut self.nodes[n];
                node.backwards = node.source.animation_type == 1.0 || node.source.animation_type == 4.0;
                node.clock = if node.backwards { end_time(&node.source) } else { 0.0 };
            }
        }
    }

    pub fn set_list_items(&mut self, id: &str, rows: Vec<ListRow>) -> bool {
        let Some(n) = self.find(id) else { return false };
        self.nodes[n].list_rows = Some(rows);
        true
    }

    /// Drives the MENUBAR selection bar as fr3.exe does (`enableSelectionBar`).
    pub fn enable_selection_bar(&mut self, bar_id: &str) -> bool {
        let Some(bar) = self.find(bar_id) else { return false };
        let pick = |screen: &UiScreen, names: &[&str]| -> Vec<usize> {
            names.iter().filter_map(|name| screen.find_within(bar, name)).collect()
        };
        for n in pick(self, &["MENUBAR_ICON", "MENUBAR_ICON2"]) {
            self.nodes[n].source.texture_enum = Some(DEFAULT_ICON.to_owned());
        }
        for n in pick(self, &["MENUBAR_PULSE", "MENUBAR_PULSE2"]) {
            self.nodes[n].source.time_length = 0.266667;
            self.nodes[n].source.animation_type = 2.0;
        }
        self.selection_bar = Some(SelectionBar {
            bar,
            left: pick(self, &["MENUBAR_PULSE", "MENUBAR_ICON"]),
            right: pick(self, &["MENUBAR_PULSE2", "MENUBAR_ICON2"]),
        });
        self.on_focus_changed();
        true
    }

    pub fn set_focus(&mut self, id: Option<&str>) -> bool {
        let Some(id) = id else {
            self.focus = None;
            return true;
        };
        let found = self
            .ids
            .get(&normalize(id))
            .and_then(|nodes| nodes.iter().copied().find(|&n| self.can_focus(n)));
        match found {
            Some(n) => {
                self.focus = Some(n);
                true
            }
            None => false,
        }
    }

    pub fn focused_id(&self) -> Option<&str> {
        self.focus.map(|n| self.nodes[n].source.object_id.as_str())
    }

    /// Moves focus along the script's connections, or else to the nearest button that way.
    pub fn move_focus(&mut self, direction: Direction) {
        let Some(origin) = self.focus else {
            self.repair_focus();
            return;
        };
        let d = DIRECTIONS.iter().position(|x| *x == direction).unwrap_or(0);
        if let Some(mut candidate) = self.nodes[origin].links[d] {
            let mut visited = vec![origin];
            loop {
                if self.can_focus(candidate) {
                    self.focus = Some(candidate);
                    break;
                }
                visited.push(candidate);
                match self.nodes[candidate].links[d] {
                    Some(next) if !visited.contains(&next) => candidate = next,
                    _ => break,
                }
            }
            return;
        }
        let rects = self.resolve_rects(&|_| None);
        let from = rects[origin];
        let mut nearest = f64::INFINITY;
        for (n, &to) in rects.iter().enumerate().take(self.nodes.len()) {
            if n == origin || !self.can_focus(n) {
                continue;
            }
            let dx = to.x - from.x + (to.width - from.width) / 2.0;
            let dy = to.y - from.y + (to.height - from.height) / 2.0;
            let ahead = match direction {
                Direction::Up => -dy,
                Direction::Down => dy,
                Direction::Left => -dx,
                Direction::Right => dx,
            };
            if ahead <= 0.0 {
                continue;
            }
            let distance = dx.hypot(dy);
            if distance < nearest {
                nearest = distance;
                self.focus = Some(n);
            }
        }
    }

    /// The focusable button under a point (normalized), topmost first.
    pub fn hit_test(&self, assets: &UiAssets, x: f64, y: f64) -> Option<&str> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return None;
        }
        let rects = self.resolve_rects(&|key| assets.texture_size(key));
        (0..self.nodes.len())
            .rev()
            .find(|&n| self.can_focus(n) && rects[n].contains(x, y))
            .map(|n| self.nodes[n].source.object_id.as_str())
    }

    /// Focuses the button under a point; returns its id.
    pub fn pointer_move(&mut self, assets: &UiAssets, x: f64, y: f64) -> Option<String> {
        let hit = self.hit_test(assets, x, y).map(str::to_owned)?;
        self.set_focus(Some(&hit));
        Some(hit)
    }

    /// Every texture the screen shows now (script and code-set).
    pub fn texture_refs(&self) -> Vec<UiTextureTarget> {
        let mut out: Vec<UiTextureTarget> = Vec::new();
        for n in 0..self.nodes.len() {
            if let Some(t) = self.texture(n)
                && !out.iter().any(|o| o.registered_key == t.registered_key)
            {
                out.push(t);
            }
        }
        out
    }

    /// Every texture the script and its templates could show, hidden nodes included (for packing).
    pub fn all_texture_refs(&self) -> Vec<UiTextureTarget> {
        self.texture_refs()
    }

    pub fn node_rect(&self, assets: &UiAssets, id: &str) -> Option<UiRect> {
        let n = self.find(id)?;
        Some(self.resolve_rects(&|key| assets.texture_size(key))[n])
    }

    fn texture(&self, n: usize) -> Option<UiTextureTarget> {
        self.nodes[n]
            .source
            .texture_enum
            .as_deref()
            .and_then(resolve_ui_texture_ref)
    }

    fn is_visible(&self, n: usize) -> bool {
        let mut current = Some(n);
        while let Some(c) = current {
            let node = &self.nodes[c];
            if !node.visible.unwrap_or(node.source.drawable != 0.0) {
                return false;
            }
            current = node.parent;
        }
        true
    }

    fn ancestors_visible(&self, n: usize) -> bool {
        let Some(bar) = &self.selection_bar else {
            return true;
        };
        if self.focus.is_none() && self.is_within(n, bar.bar) {
            return false;
        }
        if bar.left.contains(&n) || bar.right.contains(&n) {
            let right = self.focus.is_some_and(|f| {
                let j = self.nodes[f].source.text_justify;
                j.is_finite() && (j as i64) % 3 == 2
            });
            return if right {
                bar.right.contains(&n)
            } else {
                bar.left.contains(&n)
            };
        }
        true
    }

    fn can_focus(&self, n: usize) -> bool {
        let node = &self.nodes[n];
        node.source.widget_type == UiWidgetType::Button
            && !node.source.object_id.is_empty()
            && node.enabled
            && self.is_visible(n)
    }

    fn repair_focus(&mut self) {
        if self.focus.is_none_or(|f| !self.can_focus(f)) {
            self.focus = (0..self.nodes.len()).find(|&n| self.can_focus(n));
        }
    }

    fn on_focus_changed(&mut self) {
        self.last_focus = self.focus;
        if let Some(bar) = self.selection_bar.as_ref().map(|b| b.bar) {
            self.restart(bar);
        }
    }

    fn progress(&self, n: usize) -> f64 {
        let s = &self.nodes[n].source;
        if s.time_length <= 0.0 {
            return 0.0;
        }
        ((self.nodes[n].clock - s.offset_time) / s.time_length).clamp(0.0, 1.0)
    }

    fn resolve_rects(&self, size: &dyn Fn(&str) -> Option<(u32, u32)>) -> Vec<UiRect> {
        let mut rects: Vec<UiRect> = Vec::with_capacity(self.nodes.len());
        for (n, node) in self.nodes.iter().enumerate() {
            let s = &node.source;
            let parent = node.parent.map_or(UNIT_RECT, |p| rects[p]);
            let t = self.progress(n);
            let start = s.size_start.unwrap_or(s.size);
            let end = s.size_end.unwrap_or(s.size);
            let x = parent.x + blend(s.position_start[0], s.position_end[0], t) * parent.width;
            let y = parent.y + blend(s.position_start[1], s.position_end[1], t) * parent.height;
            let pixels = if s.autosize != 0.0 {
                self.texture(n).and_then(|t| size(&t.registered_key))
            } else {
                None
            };
            let (width, height) = if let Some(o) = node.size_override {
                (o[0] * parent.width, o[1] * parent.height)
            } else if let Some((w, h)) = pixels {
                (f64::from(w) / UI_VIRTUAL_WIDTH, f64::from(h) / UI_VIRTUAL_HEIGHT)
            } else {
                (
                    blend(start[0], end[0], t) * parent.width,
                    blend(start[1], end[1], t) * parent.height,
                )
            };
            rects.push(UiRect { x, y, width, height });
        }
        if let Some(bar) = &self.selection_bar
            && let Some(focus) = self.focus
        {
            let target = rects[focus];
            let bar_rect = rects[bar.bar];
            let (dx, dy) = (target.x - bar_rect.x, target.y - bar_rect.y);
            for (n, rect) in rects.iter_mut().enumerate() {
                if self.is_within(n, bar.bar) {
                    rect.x += dx;
                    rect.y += dy;
                }
            }
        }
        rects
    }

    fn list_row_line_count(&self, assets: &UiAssets, text: &str, font: usize, word_wrap: bool, width_px: f64) -> usize {
        if !word_wrap {
            return text.replace("\r\n", "|").replace('\n', "|").split('|').count().max(1);
        }
        let average = FONTBASE_AVG_ADVANCE
            .get(font)
            .copied()
            .unwrap_or(FONTBASE_CELL_HEIGHTS.get(font).copied().unwrap_or(20.0) * 0.5);
        let measure = |line: &str| {
            assets
                .measure_text(font, line)
                .unwrap_or(line.encode_utf16().count() as f64 * average)
        };
        wrap_ui_text_lines(text, width_px, &measure).len().max(1)
    }

    /// What the screen paints now, in paint order (`getDrawItems`).
    pub fn draw_items(&self, assets: &UiAssets) -> Vec<DrawItem> {
        let size = |key: &str| assets.texture_size(key);
        let rects = self.resolve_rects(&size);
        let mut clips: Vec<UiRect> = Vec::with_capacity(self.nodes.len());
        for (n, node) in self.nodes.iter().enumerate() {
            let parent = node.parent.map_or(UNIT_RECT, |p| clips[p]);
            clips.push(rects[n].intersect(&parent));
        }
        let mut items = Vec::new();
        for (n, node) in self.nodes.iter().enumerate() {
            if !self.is_visible(n) || !self.ancestors_visible(n) {
                continue;
            }
            let source = &node.source;
            let texture = self.texture(n);
            let key = source.text.as_deref().filter(|k| *k != "TXT_SYSTEM_INVALID");
            let text = node
                .raw_text
                .clone()
                .or_else(|| key.map(|k| lookup_translation(&assets.translation, k).unwrap_or(k).to_owned()));
            let button = self.can_focus(n);
            let clear = source.clear != 0.0;
            let code_cleared = source.widget_type == UiWidgetType::Screen && node.texture_cleared;
            let fill = !clear && texture.is_none() && source.widget_type != UiWidgetType::Text && !code_cleared;
            let is_list =
                source.widget_type == UiWidgetType::ListBox && node.list_rows.as_ref().is_some_and(|r| !r.is_empty());
            if texture.is_none() && text.is_none() && !button && !fill && !is_list {
                continue;
            }
            let pixel_size = texture.as_ref().and_then(|t| size(&t.registered_key));
            if source.autosize != 0.0 && texture.is_some() && pixel_size.is_none() && node.size_override.is_none() {
                continue;
            }
            let highlighted = self.focus == Some(n) || (self.focus.is_some() && self.focus == node.parent);
            let progress = self.progress(n);
            let (text_color, text_color_start) = if highlighted {
                (source.highlighted_font_colour, source.highlighted_font_colour_start)
            } else {
                (source.font_colour, source.font_colour_start)
            };
            let default_white = source.highlighted_colour == [255; 4];
            let use_highlight = highlighted && !(fill && default_white);
            let color = if use_highlight {
                color(source.highlighted_colour)
            } else {
                blend_color(
                    source.colour_start.unwrap_or(source.colour),
                    source.colour_end.unwrap_or(source.colour),
                    progress,
                )
            };
            let rect = rects[n];
            let stretch = source.stretch_graphic != 0.0;
            let mut graphic_rect = rect;
            let mut uv_rect = None;
            if let Some((w, h)) = pixel_size
                && !stretch
                && w > 0
                && h > 0
                && f64::from(w) <= UI_VIRTUAL_WIDTH
                && f64::from(h) <= UI_VIRTUAL_HEIGHT
            {
                let (w, h) = (f64::from(w), f64::from(h));
                let width = rect.width.min(w / UI_VIRTUAL_WIDTH).max(0.0);
                let height = rect.height.min(h / UI_VIRTUAL_HEIGHT).max(0.0);
                graphic_rect = UiRect {
                    x: rect.x,
                    y: rect.y,
                    width,
                    height,
                };
                let u1 = (width * UI_VIRTUAL_WIDTH / w).min(1.0);
                let v1 = (height * UI_VIRTUAL_HEIGHT / h).min(1.0);
                if u1 < 1.0 - 1e-9 || v1 < 1.0 - 1e-9 {
                    uv_rect = Some([0.0, 0.0, u1, v1]);
                }
            }
            let font = if highlighted {
                source.highlighted_font
            } else {
                source.font
            };
            let clip_rect = if source.widget_type == UiWidgetType::Text && source.word_wrap == 0.0 {
                node.parent.map_or(UNIT_RECT, |p| clips[p])
            } else {
                clips[n]
            };
            let item = DrawItem {
                id: source.object_id.clone(),
                rect,
                texture,
                color,
                flip: [source.flip_graphic[0] != 0.0, source.flip_graphic[1] != 0.0],
                text,
                font: font.max(0.0) as usize,
                text_color: blend_color(text_color_start.unwrap_or(text_color), text_color, progress),
                text_justify: source.text_justify,
                word_wrap: source.word_wrap != 0.0,
                highlighted,
                enabled: node.enabled,
                button,
                fill,
                graphic_rect,
                uv_rect,
                text_rect: justified_text_rect(rect, source.text_justify, source.justify_offset),
                list_row: None,
                clip_rect,
            };
            let rows = if is_list {
                self.list_row_items(assets, n, &item)
            } else {
                Vec::new()
            };
            items.push(item);
            items.extend(rows);
        }
        items
    }

    fn list_row_items(&self, assets: &UiAssets, n: usize, list: &DrawItem) -> Vec<DrawItem> {
        let node = &self.nodes[n];
        let rows = node.list_rows.as_deref().unwrap_or_default();
        let font = node.source.font.max(0.0) as usize;
        let line_height = assets
            .font_line_height(font)
            .unwrap_or(FONTBASE_CELL_HEIGHTS.get(font).copied().unwrap_or(20.0));
        let row_height = line_height / UI_VIRTUAL_HEIGHT;
        let mut y = list.rect.y;
        let bottom = list.rect.y + list.rect.height + 1e-9;
        let list_clip = list.clip_rect;
        let row_clip = list_clip.intersect(&UiRect {
            x: list.rect.x,
            y: list_clip.y,
            width: list.rect.width,
            height: list_clip.height,
        });
        let width_px = list.text_rect.width * UI_VIRTUAL_WIDTH;
        let mut items = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let lines = self.list_row_line_count(assets, &row.text, font, list.word_wrap, width_px);
            let height = row_height * lines as f64;
            if y + height > bottom {
                continue;
            }
            let rect = UiRect {
                x: list.rect.x,
                y,
                width: list.rect.width,
                height,
            };
            y += height;
            items.push(DrawItem {
                id: format!("{}#{index}", list.id),
                rect,
                graphic_rect: rect,
                texture: None,
                fill: false,
                text: Some(row.text.clone()),
                font,
                text_color: color(row.colour.unwrap_or(node.source.font_colour)),
                text_rect: justified_text_rect(rect, list.text_justify, node.source.justify_offset),
                button: false,
                highlighted: false,
                uv_rect: None,
                list_row: Some((list.id.clone(), index)),
                clip_rect: row_clip,
                ..list.clone()
            });
        }
        items
    }
}

/// Reads a `.UI` script's bytes as text (`decodeUiSource`).
pub fn decode_script(bytes: &[u8]) -> String {
    decode_ui_source(bytes)
}
