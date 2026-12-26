//! Safe abstraction `EditorOps` over Scintilla 5 + Notepad++ host APIs, plus a full transactional
//! in-memory `MockEditor` (including `STYLE_HIDDEN`, undo/redo transactions, indicators, and clipboard)
//! for 100,000+ host unit, differential, and state-machine fuzz tests.

use crate::constants::*;
use crate::encoding::LineIter;
use crate::wcag::{ensure_wcag_contrast, is_dark_background, resolve_emphasis_color};

pub trait EditorOps {
    fn doc_len(&self) -> usize;
    fn codepage(&self) -> u32;
    fn system_acp(&self) -> u32 {
        65001
    }
    fn doc_pointer(&self) -> usize {
        0
    }

    /// Borrow-safe zero-copy read on `[start..end)` (in real Scintilla uses `SCI_GETRANGEPOINTER = 2643`).
    fn with_range<R>(&mut self, start: usize, end: usize, f: impl FnOnce(&[u8]) -> R) -> R;

    fn get_range_vec(&mut self, start: usize, end: usize) -> Vec<u8> {
        let s = start.min(self.doc_len());
        let e = end.clamp(s, self.doc_len());
        self.with_range(s, e, |b| b.to_vec())
    }

    fn current_pos(&self) -> usize;
    /// Returns `(caret_pos, sel_min, sel_max)` clamped to `[0..=doc_len]`.
    fn selection_bounds(&self) -> (usize, usize, usize);
    fn is_read_only(&self) -> bool;
    fn selections_count(&self) -> usize;
    /// Returns all `(start, end)` selection ranges (for multi-selection / rectangular `CopyPlain`).
    fn selection_ranges(&self) -> Vec<(usize, usize)> {
        let (_, s, e) = self.selection_bounds();
        vec![(s, e)]
    }
    /// Document EOL bytes (`b"\r\n"`, `b"\r"`, or `b"\n"`).
    fn eol_bytes(&self) -> &'static [u8] {
        b"\r\n"
    }

    fn line_count(&self) -> usize;
    fn line_from_position(&self, pos: usize) -> usize;
    fn position_from_line(&self, line: usize) -> usize;
    /// Content end position of `line` EXCLUDING trailing `\r\n`, `\n`, or `\r`.
    fn line_end_position(&self, line: usize) -> usize;

    /// Document line corresponding to the top visible display line (`SCI_DOCLINEFROMVISIBLE(SCI_GETFIRSTVISIBLELINE)`).
    fn first_visible_doc_line(&self) -> usize;
    /// Approximate document line span visible on screen.
    fn visible_doc_line_span(&self) -> usize;

    fn end_styled(&self) -> usize;
    fn style_at(&self, pos: usize) -> u8;
    fn apply_styling_ex(&mut self, start: usize, styles: &[u8]);
    fn seal_end_styled(&mut self, doc_len: usize);
    fn clear_document_style(&mut self);

    /// Replaces `[start..end)` using `SCI_SETTARGETRANGE` + `SCI_REPLACETARGET` (bypasses Scintilla 5's
    /// `STYLE_HIDDEN` `SCI_REPLACESEL` deletion protection!).
    fn replace_target(&mut self, start: usize, end: usize, replacement: &[u8]);
    fn insert_text(&mut self, pos: usize, text: &[u8]) {
        self.replace_target(pos, pos, text);
    }
    fn set_sel(&mut self, anchor: usize, caret: usize);

    fn begin_undo_action(&mut self);
    fn end_undo_action(&mut self);

    fn copy_text(&mut self, bytes: &[u8]);

    fn brace_highlight(&mut self, pos1: isize, pos2: isize);
    fn brace_bad_light(&mut self, pos: isize);
    fn brace_match(&self, pos: usize) -> isize;

    fn indicator_clear_range(&mut self, indic_id: usize, start: usize, len: usize);
    fn indicator_fill_range(&mut self, indic_id: usize, start: usize, len: usize);
    fn indicator_fill_ranges(&mut self, indic_id: usize, ranges: &[(usize, usize)]) {
        for &(start, len) in ranges {
            if len > 0 {
                self.indicator_fill_range(indic_id, start, len);
            }
        }
    }
    fn indicator_value_at(&self, indic_id: usize, pos: usize) -> i32;

    fn are_custom_styles_intact(&self) -> bool {
        true
    }
    fn theme_bg_fg(&self) -> ((u8, u8, u8), (u8, u8, u8));
    fn configure_styles(&mut self, cfg: &PluginConfig, indic_id: usize);
    fn set_status_bar(&mut self, text: &str);
}

#[derive(Debug, Clone)]
struct UndoSnapshot {
    buf: Vec<u8>,
    anchor: usize,
    caret: usize,
}

#[derive(Debug, Clone)]
pub struct MockEditor {
    pub buf: Vec<u8>,
    pub styles: Vec<u8>,
    pub warn_indic: Vec<bool>,
    pub indic_bits: Vec<u64>,
    pub style_visible: [bool; 256],
    pub style_bold: [bool; 256],
    pub style_underline: [bool; 256],
    pub style_size: [i32; 256],
    pub style_fore: [(u8, u8, u8); 256],
    pub style_back: [(u8, u8, u8); 256],
    pub cp: u32,
    pub sys_acp: u32,
    pub anchor: usize,
    pub caret: usize,
    pub end_styled_pos: usize,
    pub read_only: bool,
    pub selections: usize,
    pub extra_selections: Vec<(usize, usize)>,
    pub first_vis_doc_line: usize,
    pub vis_lines: usize,
    pub bg_rgb: (u8, u8, u8),
    pub fg_rgb: (u8, u8, u8),
    pub base_font_size: i32,
    pub clipboard: Vec<u8>,
    pub status_bar: String,
    pub brace_hl: (isize, isize),
    pub styling_ex_calls: usize,
    undo_depth: usize,
    pending_undo_base: Option<UndoSnapshot>,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
}

impl Default for MockEditor {
    fn default() -> Self {
        Self::new(b"", 65001)
    }
}

impl MockEditor {
    pub fn new(initial: &[u8], cp: u32) -> Self {
        let n = initial.len();
        Self {
            buf: initial.to_vec(),
            styles: vec![0; n],
            warn_indic: vec![false; n],
            indic_bits: vec![0; n],
            style_visible: [true; 256],
            style_bold: [false; 256],
            style_underline: [false; 256],
            style_size: [10; 256],
            style_fore: [(0, 0, 0); 256],
            style_back: [(255, 255, 255); 256],
            cp,
            sys_acp: 65001,
            anchor: 0,
            caret: 0,
            end_styled_pos: 0,
            read_only: false,
            selections: 1,
            extra_selections: Vec::new(),
            first_vis_doc_line: 0,
            vis_lines: 60,
            bg_rgb: (255, 255, 255),
            fg_rgb: (0, 0, 0),
            base_font_size: 10,
            clipboard: Vec::new(),
            status_bar: String::new(),
            brace_hl: (-2, -2),
            styling_ex_calls: 0,
            undo_depth: 0,
            pending_undo_base: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn set_text_raw(&mut self, bytes: &[u8]) {
        self.buf = bytes.to_vec();
        self.styles = vec![0; bytes.len()];
        self.warn_indic = vec![false; bytes.len()];
        self.indic_bits = vec![0; bytes.len()];
        self.anchor = 0;
        self.caret = 0;
        self.end_styled_pos = 0;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(UndoSnapshot {
            buf: self.buf.clone(),
            anchor: self.anchor,
            caret: self.caret,
        });
        self.buf = prev.buf;
        self.styles = vec![0; self.buf.len()];
        self.warn_indic = vec![false; self.buf.len()];
        self.indic_bits = vec![0; self.buf.len()];
        self.anchor = prev.anchor.min(self.buf.len());
        self.caret = prev.caret.min(self.buf.len());
        self.end_styled_pos = 0;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(UndoSnapshot {
            buf: self.buf.clone(),
            anchor: self.anchor,
            caret: self.caret,
        });
        self.buf = next.buf;
        self.styles = vec![0; self.buf.len()];
        self.warn_indic = vec![false; self.buf.len()];
        self.indic_bits = vec![0; self.buf.len()];
        self.anchor = next.anchor.min(self.buf.len());
        self.caret = next.caret.min(self.buf.len());
        self.end_styled_pos = 0;
        true
    }

    fn all_lines(&self) -> Vec<(usize, usize, usize)> {
        if self.buf.is_empty() {
            return vec![(0, 0, 0)];
        }
        let mut v: Vec<(usize, usize, usize)> = LineIter::new(&self.buf)
            .map(|(_, s, ce, next)| (s, ce, next))
            .collect();
        // Scintilla counts a trailing empty line after a final `\n` or `\r`!
        if self.buf.last().is_some_and(|&b| b == b'\n' || b == b'\r') {
            let n = self.buf.len();
            v.push((n, n, n));
        }
        v
    }
}

impl EditorOps for MockEditor {
    fn doc_len(&self) -> usize {
        self.buf.len()
    }

    fn codepage(&self) -> u32 {
        self.cp
    }

    fn system_acp(&self) -> u32 {
        self.sys_acp
    }

    fn with_range<R>(&mut self, start: usize, end: usize, f: impl FnOnce(&[u8]) -> R) -> R {
        let s = start.min(self.buf.len());
        let e = end.clamp(s, self.buf.len());
        f(&self.buf[s..e])
    }

    fn current_pos(&self) -> usize {
        self.caret.min(self.buf.len())
    }

    fn selection_bounds(&self) -> (usize, usize, usize) {
        let n = self.buf.len();
        let c = self.caret.min(n);
        let a = self.anchor.min(n);
        if a <= c { (c, a, c) } else { (c, c, a) }
    }

    fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn selections_count(&self) -> usize {
        self.selections.max(if self.extra_selections.is_empty() { 1 } else { self.extra_selections.len() })
    }

    fn selection_ranges(&self) -> Vec<(usize, usize)> {
        let n = self.buf.len();
        if !self.extra_selections.is_empty() {
            return self
                .extra_selections
                .iter()
                .map(|&(a, b)| {
                    let lo = a.min(b).min(n);
                    let hi = a.max(b).min(n);
                    (lo, hi)
                })
                .collect();
        }
        let (_, s, e) = self.selection_bounds();
        vec![(s, e)]
    }

    fn line_count(&self) -> usize {
        self.all_lines().len()
    }

    fn line_from_position(&self, pos: usize) -> usize {
        let p = pos.min(self.buf.len());
        let lines = self.all_lines();
        for (idx, &(s, _, next)) in lines.iter().enumerate() {
            if idx + 1 == lines.len() || (p >= s && p < next) {
                return idx;
            }
        }
        0
    }

    fn position_from_line(&self, line: usize) -> usize {
        let lines = self.all_lines();
        lines.get(line).map_or(self.buf.len(), |t| t.0)
    }

    fn line_end_position(&self, line: usize) -> usize {
        let lines = self.all_lines();
        lines.get(line).map_or(self.buf.len(), |t| t.1)
    }

    fn first_visible_doc_line(&self) -> usize {
        self.first_vis_doc_line
    }

    fn visible_doc_line_span(&self) -> usize {
        self.vis_lines
    }

    fn end_styled(&self) -> usize {
        self.end_styled_pos.min(self.buf.len())
    }

    fn style_at(&self, pos: usize) -> u8 {
        self.styles.get(pos).copied().unwrap_or(0)
    }

    fn apply_styling_ex(&mut self, start: usize, styles: &[u8]) {
        self.styling_ex_calls += 1;
        let s = start.min(self.styles.len());
        let take = styles.len().min(self.styles.len().saturating_sub(s));
        self.styles[s..s + take].copy_from_slice(&styles[..take]);
        self.end_styled_pos = s + take;
    }

    fn seal_end_styled(&mut self, doc_len: usize) {
        self.end_styled_pos = doc_len.min(self.buf.len());
    }

    fn clear_document_style(&mut self) {
        self.styles.fill(0);
        self.warn_indic.fill(false);
        self.indic_bits.fill(0);
        self.end_styled_pos = 0;
    }

    fn replace_target(&mut self, start: usize, end: usize, replacement: &[u8]) {
        if self.read_only {
            return;
        }
        let s = start.min(self.buf.len());
        let e = end.clamp(s, self.buf.len());
        if self.undo_depth == 0 {
            self.undo_stack.push(UndoSnapshot {
                buf: self.buf.clone(),
                anchor: self.anchor,
                caret: self.caret,
            });
            self.redo_stack.clear();
        } else if self.pending_undo_base.is_none() {
            self.pending_undo_base = Some(UndoSnapshot {
                buf: self.buf.clone(),
                anchor: self.anchor,
                caret: self.caret,
            });
        }
        self.buf.splice(s..e, replacement.iter().copied());
        self.styles.splice(s..e, core::iter::repeat(0).take(replacement.len()));
        self.warn_indic
            .splice(s..e, core::iter::repeat(false).take(replacement.len()));
        self.indic_bits
            .splice(s..e, core::iter::repeat(0u64).take(replacement.len()));
        self.end_styled_pos = self.end_styled_pos.min(s);
        let delta = (replacement.len() as isize) - ((e - s) as isize);
        let adjust = |p: usize| -> usize {
            if p <= s {
                p
            } else if p <= e {
                s + replacement.len()
            } else {
                ((p as isize) + delta).max(0) as usize
            }
        };
        self.anchor = adjust(self.anchor);
        self.caret = adjust(self.caret);
    }

    fn set_sel(&mut self, anchor: usize, caret: usize) {
        self.anchor = anchor.min(self.buf.len());
        self.caret = caret.min(self.buf.len());
    }

    fn begin_undo_action(&mut self) {
        self.undo_depth += 1;
    }

    fn end_undo_action(&mut self) {
        if self.undo_depth > 0 {
            self.undo_depth -= 1;
            if self.undo_depth == 0 {
                if let Some(snap) = self.pending_undo_base.take() {
                    if snap.buf != self.buf {
                        self.undo_stack.push(snap);
                        self.redo_stack.clear();
                    }
                }
            }
        }
    }

    fn copy_text(&mut self, bytes: &[u8]) {
        self.clipboard = bytes.to_vec();
    }

    fn brace_highlight(&mut self, pos1: isize, pos2: isize) {
        self.brace_hl = (pos1, pos2);
    }

    fn brace_bad_light(&mut self, _pos: isize) {}

    fn brace_match(&self, pos: usize) -> isize {
        let Some(&b) = self.buf.get(pos) else {
            return -1;
        };
        let (target, forward) = match b {
            b'(' => (b')', true),
            b'[' => (b']', true),
            b'{' => (b'}', true),
            b')' => (b'(', false),
            b']' => (b'[', false),
            b'}' => (b'{', false),
            _ => return -1,
        };
        let st = self.style_at(pos);
        let mut depth = 0i32;
        if forward {
            for i in pos..self.buf.len() {
                if self.style_at(i) != st {
                    continue;
                }
                if self.buf[i] == b {
                    depth += 1;
                } else if self.buf[i] == target {
                    depth -= 1;
                    if depth == 0 {
                        return i as isize;
                    }
                }
            }
        } else {
            for i in (0..=pos).rev() {
                if self.style_at(i) != st {
                    continue;
                }
                if self.buf[i] == b {
                    depth += 1;
                } else if self.buf[i] == target {
                    depth -= 1;
                    if depth == 0 {
                        return i as isize;
                    }
                }
            }
        }
        -1
    }

    fn indicator_clear_range(&mut self, indic_id: usize, start: usize, len: usize) {
        let s = start.min(self.indic_bits.len());
        let e = (s + len).min(self.indic_bits.len());
        let bit = 1u64 << (indic_id & 63);
        for i in s..e {
            self.indic_bits[i] &= !bit;
            self.warn_indic[i] = self.indic_bits[i] != 0;
        }
    }

    fn indicator_fill_range(&mut self, indic_id: usize, start: usize, len: usize) {
        let s = start.min(self.indic_bits.len());
        let e = (s + len).min(self.indic_bits.len());
        let bit = 1u64 << (indic_id & 63);
        for i in s..e {
            self.indic_bits[i] |= bit;
            self.warn_indic[i] = true;
        }
    }

    fn indicator_value_at(&self, indic_id: usize, pos: usize) -> i32 {
        let bit = 1u64 << (indic_id & 63);
        i32::from(self.indic_bits.get(pos).copied().unwrap_or(0) & bit != 0)
    }

    #[inline]
    fn are_custom_styles_intact(&self) -> bool {
        !self.style_visible[STYLE_HIDDEN as usize]
    }

    fn theme_bg_fg(&self) -> ((u8, u8, u8), (u8, u8, u8)) {
        (self.bg_rgb, self.fg_rgb)
    }

    fn configure_styles(&mut self, cfg: &PluginConfig, _indic_id: usize) {
        let (bg, fg) = self.theme_bg_fg();
        let is_dark = is_dark_background(bg);
        let blue = resolve_emphasis_color(
            if is_dark { cfg.dark_blue_rgb } else { cfg.light_blue_rgb },
            bg,
            cfg.wcag_auto_adjust,
        );
        let red = resolve_emphasis_color(
            if is_dark { cfg.dark_red_rgb } else { cfg.light_red_rgb },
            bg,
            cfg.wcag_auto_adjust,
        );
        let dim = ensure_wcag_contrast(
            if is_dark { cfg.dark_dim_rgb } else { cfg.light_dim_rgb },
            bg,
            4.5,
        );
        let large_sz = self.base_font_size + cfg.large_font_delta.max(1);

        for st in ALL_CUSTOM_STYLES {
            let idx = st as usize;
            self.style_back[idx] = bg;
            self.style_fore[idx] = fg;
            self.style_size[idx] = self.base_font_size;
            self.style_bold[idx] = false;
            self.style_underline[idx] = false;
            self.style_visible[idx] = true;
        }
        for st in [STYLE_BLUE, STYLE_BLUE_LARGE_UL, STYLE_BLUE_BOLD, STYLE_BLUE_LARGE_UL_BOLD] {
            self.style_fore[st as usize] = blue;
        }
        for st in [STYLE_RED, STYLE_RED_LARGE_UL, STYLE_RED_BOLD, STYLE_RED_LARGE_UL_BOLD] {
            self.style_fore[st as usize] = red;
        }
        for st in [
            STYLE_BLUE_LARGE_UL,
            STYLE_RED_LARGE_UL,
            STYLE_BLUE_LARGE_UL_BOLD,
            STYLE_RED_LARGE_UL_BOLD,
            STYLE_LARGE_UL,
            STYLE_LARGE_UL_BOLD,
        ] {
            self.style_size[st as usize] = large_sz;
            self.style_underline[st as usize] = true;
        }
        if cfg.color_bold {
            for st in [STYLE_BLUE, STYLE_RED, STYLE_BLUE_LARGE_UL, STYLE_RED_LARGE_UL] {
                self.style_bold[st as usize] = true;
            }
        }
        for st in [
            STYLE_BOLD,
            STYLE_BLUE_BOLD,
            STYLE_RED_BOLD,
            STYLE_BLUE_LARGE_UL_BOLD,
            STYLE_RED_LARGE_UL_BOLD,
            STYLE_LARGE_UL_BOLD,
        ] {
            self.style_bold[st as usize] = true;
        }
        self.style_visible[STYLE_HIDDEN as usize] = false;
        self.style_fore[STYLE_DIM_MARKER as usize] = dim;
        self.style_visible[STYLE_DIM_MARKER as usize] = true;
    }

    fn set_status_bar(&mut self, text: &str) {
        self.status_bar.clear();
        self.status_bar.push_str(text);
    }
}
