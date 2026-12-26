//! Incremental Scintilla 5 Controller (`MessengerController`).
//!
//! Combines `SCN_MODIFIED` (`SC_MOD_INSERTTEXT | SC_MOD_DELETETEXT`) exact edit tracking,
//! `ChunkedDocIndex` $O(K + \log L)$ incremental line splices, single-call `SCI_SETSTYLINGEX`
//! contiguous byte-buffer writes, Word-Wrap-safe `SCI_DOCLINEFROMVISIBLE` viewport repair,
//! minimal cursor-move Smart Reveal diffing, and split-view (`main` / `second`) isolation.

use crate::constants::*;
use crate::editor::EditorOps;
use crate::encoding::*;
use crate::index::{CachedLine, ChunkedDocIndex, ChunkedDocIndexBuilder, InlineSpans, InlineWarnings};
use crate::parser::*;
use crate::shortcuts::{execute_shortcut_action, ShortcutAction};

const MAX_CACHED_VIEWS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewCacheKey {
    pub buffer_id: usize,
    pub view_slot: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct ModEditEvent {
    pub pos: usize,
    pub old_len: usize,
    pub new_len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThemeSig {
    bg: (u8, u8, u8),
    fg: (u8, u8, u8),
    large_font_delta: i32,
    reveal_mode: RevealMode,
    warn_missing_space: bool,
    allow_multiline: bool,
    color_bold: bool,
    wcag_auto_adjust: bool,
    light_blue_rgb: (u8, u8, u8),
    light_red_rgb: (u8, u8, u8),
    light_dim_rgb: (u8, u8, u8),
    dark_blue_rgb: (u8, u8, u8),
    dark_red_rgb: (u8, u8, u8),
    dark_dim_rgb: (u8, u8, u8),
    warn_amber_rgb: (u8, u8, u8),
}

#[derive(Debug, Clone)]
struct ViewDocCache {
    key: ViewCacheKey,
    doc_ptr: usize,
    eff_cp: u32,
    theme_sig: ThemeSig,
    index: ChunkedDocIndex,
    /// Pending coalesced edit bounding box `(min_pos, max_old_end, net_byte_delta)` since last style pass.
    pending_edit: Option<(usize, usize, isize)>,
    /// Lines that were rendered with `STYLE_DIM_MARKER` (revealed) on the previous UI tick.
    revealed_lines: Vec<usize>,
    last_touch_tick: u64,
    dirty_full: bool,
}

pub struct MessengerController {
    pub config: PluginConfig,
    pub warn_indic_id: usize,
    caches: Vec<ViewDocCache>,
    manual_force_buffers: Vec<usize>,
    styled_buffers: Vec<(usize, u8)>,
    last_status: String,
    tick: u64,
    scratch_styles: Vec<u8>,
    scratch_runs: Vec<StyleRun>,
    scratch_abs_spans: Vec<Span>,
    scratch_parse_spans: Vec<Span>,
    scratch_parse_warns: Vec<WarningSpan>,
}

impl Default for MessengerController {
    fn default() -> Self {
        Self::new(PluginConfig::default())
    }
}

impl MessengerController {
    pub fn new(config: PluginConfig) -> Self {
        Self {
            config,
            warn_indic_id: INDIC_SPACE_WARN_DEFAULT,
            caches: Vec::with_capacity(MAX_CACHED_VIEWS),
            manual_force_buffers: Vec::new(),
            styled_buffers: Vec::new(),
            last_status: String::new(),
            tick: 0,
            scratch_styles: Vec::with_capacity(65_536),
            scratch_runs: Vec::with_capacity(256),
            scratch_abs_spans: Vec::with_capacity(16),
            scratch_parse_spans: Vec::with_capacity(16),
            scratch_parse_warns: Vec::with_capacity(8),
        }
    }

    pub fn is_target_plain_text_buffer(lang_type: i32, filename_lower: &str) -> bool {
        if lang_type != L_TEXT && lang_type != L_ASCII {
            return false;
        }
        if filename_lower.is_empty() || filename_lower.ends_with(".txt") || filename_lower.ends_with(".log") {
            // Note: `.log` vs `.txt`: let's match `messenger_theme.py` strictly:
            // `.txt` OR untitled (`new 1`, no extension)! Never auto-style `.md`, `.json`, `.csv`, `.ini` even if opened as L_TEXT!
            if filename_lower.ends_with(".log") {
                return false;
            }
            return true;
        }
        let base = filename_lower
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(filename_lower);
        let Some((_, ext)) = base.rsplit_once('.') else {
            return true;
        };
        !matches!(
            ext,
            "log" | "md" | "markdown" | "ini" | "cfg" | "conf" | "json" | "jsonl"
                | "csv" | "tsv" | "xml" | "yml" | "yaml" | "toml" | "html" | "htm"
                | "css" | "js" | "jsx" | "ts" | "tsx" | "py" | "rs" | "c" | "cpp"
                | "cc" | "h" | "hpp" | "java" | "kt" | "cs" | "go" | "rb" | "php"
                | "sql" | "bat" | "cmd" | "ps1" | "sh" | "reg" | "diff" | "patch"
        )
    }

    fn set_status_dedup(&mut self, ed: &mut impl EditorOps, msg: &str) {
        if self.last_status != msg {
            self.last_status.clear();
            self.last_status.push_str(msg);
            ed.set_status_bar(msg);
        }
    }

    pub fn invalidate_buffer(&mut self, buffer_id: usize) {
        self.caches.retain(|c| c.key.buffer_id != buffer_id);
        self.manual_force_buffers.retain(|&b| b != buffer_id);
        self.styled_buffers.retain(|&(b, _)| b != buffer_id);
    }

    pub fn clear_status_cache(&mut self) {
        self.last_status.clear();
    }

    pub fn status_cache_str(&self) -> &str {
        &self.last_status
    }

    pub fn restore_status_cache(&mut self, prev: String) {
        self.last_status = prev;
    }

    pub fn invalidate_all(&mut self) {
        self.caches.clear();
        self.last_status.clear();
        self.shrink_scratch_buffers();
    }

    /// Full memory release called on `NPPN_SHUTDOWN` so zero heap capacity stays pinned on DLL unload.
    pub fn shutdown_cleanup(&mut self) {
        self.caches = Vec::new();
        self.styled_buffers = Vec::new();
        self.manual_force_buffers = Vec::new();
        self.last_status = String::new();
        self.scratch_styles = Vec::new();
        self.scratch_runs = Vec::new();
        self.scratch_abs_spans = Vec::new();
        self.scratch_parse_spans = Vec::new();
        self.scratch_parse_warns = Vec::new();
    }

    /// Releases oversized transient scratch buffers (> 1 MiB styles or > 4096 dense-line spans/warnings)
    /// so RSS is never pinned even after a 10MB scan or a 1MB single huge dense line,
    /// while avoiding allocation thrashing on typical <= 1 MiB plain-text documents.
    #[inline]
    fn shrink_scratch_buffers(&mut self) {
        if self.scratch_styles.capacity() > 1_048_576 {
            self.scratch_styles = Vec::with_capacity(65_536);
        } else {
            self.scratch_styles.clear();
        }
        if self.scratch_runs.capacity() > 4096 {
            self.scratch_runs = Vec::with_capacity(256);
        } else {
            self.scratch_runs.clear();
        }
        if self.scratch_abs_spans.capacity() > 4096 {
            self.scratch_abs_spans = Vec::with_capacity(64);
        } else {
            self.scratch_abs_spans.clear();
        }
        if self.scratch_parse_spans.capacity() > 4096 {
            self.scratch_parse_spans = Vec::with_capacity(64);
        } else {
            self.scratch_parse_spans.clear();
        }
        if self.scratch_parse_warns.capacity() > 4096 {
            self.scratch_parse_warns = Vec::with_capacity(64);
        } else {
            self.scratch_parse_warns.clear();
        }
    }

    #[inline]
    pub fn scratch_styles_capacity(&self) -> usize {
        self.scratch_styles.capacity()
    }

    #[inline]
    pub fn cached_view_count(&self) -> usize {
        self.caches.len()
    }

    #[inline]
    pub fn styled_buffer_count(&self) -> usize {
        self.styled_buffers.len()
    }

    #[inline]
    pub fn manual_force_count(&self) -> usize {
        self.manual_force_buffers.len()
    }

    pub fn is_buffer_manually_forced(&self, buffer_id: usize) -> bool {
        self.manual_force_buffers.contains(&buffer_id)
    }

    pub fn set_manual_force_buffer(&mut self, buffer_id: usize, forced: bool) {
        if forced {
            if !self.manual_force_buffers.contains(&buffer_id) {
                self.manual_force_buffers.push(buffer_id);
            }
        } else {
            self.manual_force_buffers.retain(|&b| b != buffer_id);
        }
    }

    /// Records exact `SCN_MODIFIED` (`SC_MOD_INSERTTEXT` / `SC_MOD_DELETETEXT`) byte deltas in $O(1)$!
    /// Never calls mutating Scintilla APIs inside `SCN_MODIFIED` (strict Scintilla 5 contract!).
    pub fn on_scn_modified(&mut self, key: ViewCacheKey, doc_ptr: usize, ev: ModEditEvent) {
        let delta = (ev.new_len as isize) - (ev.old_len as isize);
        for c in &mut self.caches {
            let same_view = c.key == key;
            let sibling_shared_doc = c.key != key && (c.key.buffer_id == key.buffer_id || (doc_ptr != 0 && c.doc_ptr == doc_ptr));
            if same_view {
                if self.config.allow_multiline {
                    c.dirty_full = true;
                } else {
                    match &mut c.pending_edit {
                        None => {
                            c.pending_edit = Some((ev.pos, ev.pos + ev.old_len, delta));
                        }
                        Some((min_p, max_old_e, acc_delta)) => {
                            // Map subsequent edit in the same batch back to pre-batch coordinate space
                            if ev.pos < *min_p {
                                *min_p = ev.pos;
                            }
                            let mapped_old_end = ((ev.pos + ev.old_len) as isize - *acc_delta).max(*min_p as isize) as usize;
                            if mapped_old_end > *max_old_e {
                                *max_old_e = mapped_old_end;
                            }
                            *acc_delta += delta;
                        }
                    }
                }
            } else if sibling_shared_doc {
                // Cloned split view shares the underlying Scintilla Document*; mark sibling dirty!
                c.dirty_full = true;
            }
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn build_cached_line_ws(
        ws: &mut ParseWorkspace,
        raw: &[u8],
        l_start: usize,
        l_ce: usize,
        l_next: usize,
        eff_cp: u32,
        warn_on: bool,
        scratch_spans: &mut Vec<Span>,
        scratch_warns: &mut Vec<WarningSpan>,
    ) -> CachedLine {
        let mask = if l_ce > l_start + 1 {
            scan_marker_mask_swar(&raw[l_start..l_ce])
        } else {
            0
        };
        if mask == 0 {
            scratch_spans.clear();
            scratch_warns.clear();
            return CachedLine::empty(l_next - l_start, l_ce - l_start);
        }
        parse_segment_ws_into(ws, raw, l_start, l_ce, eff_cp, mask, scratch_spans);
        if warn_on {
            find_missing_space_warnings_ws_into(ws, raw, l_start, l_ce, scratch_spans, eff_cp, mask, scratch_warns);
        } else {
            scratch_warns.clear();
        }
        CachedLine {
            byte_len: l_next - l_start,
            content_len: l_ce - l_start,
            rel_spans: InlineSpans::from_abs_slice(scratch_spans, l_start),
            rel_warnings: InlineWarnings::from_abs_slice(scratch_warns, l_start),
        }
    }

    #[inline]
    fn paint_single_abs_span(
        buf_base: usize,
        os: usize,
        oe: usize,
        cs: usize,
        ce: usize,
        flag: u8,
        ctx: RevealContext,
        style_buf: &mut [u8],
    ) -> bool {
        let buf_len = style_buf.len();
        let revealed = should_reveal_span(os, ce, ctx);
        let m_st = if revealed { STYLE_DIM_MARKER } else { STYLE_HIDDEN };
        let b_st = bitmask_to_style(flag);
        let s1 = os.saturating_sub(buf_base).min(buf_len);
        let e1 = oe.saturating_sub(buf_base).min(buf_len);
        if e1 > s1 {
            style_buf[s1..e1].fill(m_st);
        }
        let s2 = oe.saturating_sub(buf_base).min(buf_len);
        let e2 = cs.saturating_sub(buf_base).min(buf_len);
        if e2 > s2 {
            style_buf[s2..e2].fill(b_st);
        }
        let s3 = cs.saturating_sub(buf_base).min(buf_len);
        let e3 = ce.saturating_sub(buf_base).min(buf_len);
        if e3 > s3 {
            style_buf[s3..e3].fill(m_st);
        }
        revealed
    }

    /// Paints one line's `InlineSpans` directly into `style_buf` (aligned at `buf_base`) with zero per-line
    /// `Vec<Span>` allocations. Returns `true` if any span on this line was revealed (`STYLE_DIM_MARKER`).
    #[inline]
    fn paint_rel_spans_into_buf(
        buf_base: usize,
        l_start: usize,
        l_next: usize,
        rel_spans: &InlineSpans,
        ctx: RevealContext,
        style_buf: &mut [u8],
        scratch_abs_spans: &mut Vec<Span>,
        scratch_runs: &mut Vec<StyleRun>,
    ) -> bool {
        match rel_spans {
            InlineSpans::Empty => false,
            InlineSpans::One(cs_rel) => Self::paint_single_abs_span(
                buf_base,
                l_start + cs_rel.o_start as usize,
                l_start + cs_rel.o_end as usize,
                l_start + cs_rel.c_start as usize,
                l_start + cs_rel.c_end as usize,
                cs_rel.flag,
                ctx,
                style_buf,
            ),
            InlineSpans::Tiny { count, spans } => {
                let sl = &spans[..(*count as usize).min(3)];
                let buf_len = style_buf.len();
                let mut disjoint_ordered = true;
                if sl.len() > 1 {
                    let mut prev_ce = sl[0].c_end();
                    for sp in &sl[1..] {
                        if sp.o_start() < prev_ce {
                            disjoint_ordered = false;
                            break;
                        }
                        prev_ce = sp.c_end();
                    }
                }
                if disjoint_ordered {
                    let mut any_revealed = false;
                    for sp in sl.iter() {
                        if Self::paint_single_abs_span(
                            buf_base,
                            l_start + sp.o_start(),
                            l_start + sp.o_end(),
                            l_start + sp.c_start(),
                            l_start + sp.c_end(),
                            sp.flag,
                            ctx,
                            style_buf,
                        ) {
                            any_revealed = true;
                        }
                    }
                    return any_revealed;
                }
                scratch_abs_spans.clear();
                let mut any_revealed = false;
                for sp in sl.iter() {
                    let os = l_start + sp.o_start();
                    let ce = l_start + sp.c_end();
                    if !any_revealed && should_reveal_span(os, ce, ctx) {
                        any_revealed = true;
                    }
                    scratch_abs_spans.push(Span {
                        o_start: os,
                        o_end: l_start + sp.o_end(),
                        c_start: l_start + sp.c_start(),
                        c_end: ce,
                        flag: sp.flag,
                    });
                }
                scratch_runs.clear();
                spans_to_runs(l_start, l_next, scratch_abs_spans, ctx, scratch_runs);
                for r in scratch_runs.iter() {
                    if r.style == STYLE_DEFAULT_TEXT {
                        continue;
                    }
                    let s = r.start.saturating_sub(buf_base).min(buf_len);
                    let e = (r.start + r.len).saturating_sub(buf_base).min(buf_len);
                    if e > s {
                        style_buf[s..e].fill(r.style);
                    }
                }
                any_revealed
            }
            InlineSpans::Many(sl) => {
                let buf_len = style_buf.len();
                let mut disjoint_ordered = true;
                let mut prev_ce = sl[0].c_end;
                for sp in &sl[1..] {
                    if sp.o_start < prev_ce {
                        disjoint_ordered = false;
                        break;
                    }
                    prev_ce = sp.c_end;
                }
                if disjoint_ordered {
                    let mut any_revealed = false;
                    for sp in sl.iter() {
                        if Self::paint_single_abs_span(
                            buf_base,
                            l_start + sp.o_start as usize,
                            l_start + sp.o_end as usize,
                            l_start + sp.c_start as usize,
                            l_start + sp.c_end as usize,
                            sp.flag,
                            ctx,
                            style_buf,
                        ) {
                            any_revealed = true;
                        }
                    }
                    return any_revealed;
                }
                scratch_abs_spans.clear();
                let mut any_revealed = false;
                for sp in sl.iter() {
                    let os = l_start + sp.o_start as usize;
                    let ce = l_start + sp.c_end as usize;
                    if !any_revealed && should_reveal_span(os, ce, ctx) {
                        any_revealed = true;
                    }
                    scratch_abs_spans.push(Span {
                        o_start: os,
                        o_end: l_start + sp.o_end as usize,
                        c_start: l_start + sp.c_start as usize,
                        c_end: ce,
                        flag: sp.flag,
                    });
                }
                scratch_runs.clear();
                spans_to_runs(l_start, l_next, scratch_abs_spans, ctx, scratch_runs);
                for r in scratch_runs.iter() {
                    if r.style == STYLE_DEFAULT_TEXT {
                        continue;
                    }
                    let s = r.start.saturating_sub(buf_base).min(buf_len);
                    let e = (r.start + r.len).saturating_sub(buf_base).min(buf_len);
                    if e > s {
                        style_buf[s..e].fill(r.style);
                    }
                }
                any_revealed
            }
            InlineSpans::ManyLarge(sl) => {
                let buf_len = style_buf.len();
                scratch_abs_spans.clear();
                let mut any_revealed = false;
                for sp in sl.iter() {
                    let os = l_start + sp.o_start;
                    let ce = l_start + sp.c_end;
                    if !any_revealed && should_reveal_span(os, ce, ctx) {
                        any_revealed = true;
                    }
                    scratch_abs_spans.push(Span {
                        o_start: os,
                        o_end: l_start + sp.o_end,
                        c_start: l_start + sp.c_start,
                        c_end: ce,
                        flag: sp.flag,
                    });
                }
                scratch_runs.clear();
                spans_to_runs(l_start, l_next, scratch_abs_spans, ctx, scratch_runs);
                for r in scratch_runs.iter() {
                    if r.style == STYLE_DEFAULT_TEXT {
                        continue;
                    }
                    let s = r.start.saturating_sub(buf_base).min(buf_len);
                    let e = (r.start + r.len).saturating_sub(buf_base).min(buf_len);
                    if e > s {
                        style_buf[s..e].fill(r.style);
                    }
                }
                any_revealed
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_line_range_from_index(
        ed: &mut impl EditorOps,
        index: &ChunkedDocIndex,
        lo_line: usize,
        hi_line: usize,
        active_line: isize,
        caret_pos: isize,
        sel_s: isize,
        sel_e: isize,
        reveal_mode: RevealMode,
        warn_on: bool,
        warn_indic_id: usize,
        scratch_runs: &mut Vec<StyleRun>,
        scratch_styles: &mut Vec<u8>,
        scratch_abs_spans: &mut Vec<Span>,
        revealed_out: &mut Vec<usize>,
    ) {
        let lc = index.line_count();
        let lo = lo_line.min(lc);
        let hi = hi_line.clamp(lo, lc);
        if lo >= hi {
            return;
        }
        let range_start = index.line_start(lo);
        let range_end = index.line_start(hi);
        if range_end <= range_start {
            return;
        }
        let total_len = range_end - range_start;
        scratch_styles.clear();
        scratch_styles.resize(total_len, STYLE_DEFAULT_TEXT);
        let mut warnings_abs: Vec<(usize, usize)> = Vec::new();

        index.for_each_line_in_range(lo, hi, |ln, l_start, l_next, entry| {
            if !entry.rel_spans.is_empty() {
                let ctx = RevealContext {
                    span_line: ln as isize,
                    active_line,
                    caret_pos,
                    sel_start: sel_s,
                    sel_end: sel_e,
                    reveal_mode,
                };
                if Self::paint_rel_spans_into_buf(
                    range_start,
                    l_start,
                    l_next,
                    &entry.rel_spans,
                    ctx,
                    scratch_styles,
                    scratch_abs_spans,
                    scratch_runs,
                ) {
                    revealed_out.push(ln);
                }
            }
            if warn_on {
                entry.rel_warnings.for_each(|w| {
                    if w.len > 0 {
                        warnings_abs.push((l_start + w.start, w.len));
                    }
                });
            }
        });

        ed.apply_styling_ex(range_start, scratch_styles);
        ed.indicator_clear_range(warn_indic_id, range_start, total_len);
        if warn_on && !warnings_abs.is_empty() {
            ed.indicator_fill_ranges(warn_indic_id, &warnings_abs);
        }
    }

    fn suppress_hidden_brace_highlight(ed: &mut impl EditorOps, caret_pos: usize, doc_len: usize) {
        for cand in [caret_pos.wrapping_sub(1), caret_pos] {
            if cand >= doc_len {
                continue;
            }
            let mut hit_hidden = ed.style_at(cand) == STYLE_HIDDEN;
            if !hit_hidden {
                let opp = ed.brace_match(cand);
                if opp >= 0 && (opp as usize) < doc_len && ed.style_at(opp as usize) == STYLE_HIDDEN {
                    hit_hidden = true;
                }
            }
            if hit_hidden {
                ed.brace_highlight(-1, -1);
                ed.brace_bad_light(-1);
                return;
            }
        }
    }

    /// Main styling synchronization entry point for active view `key`.
    pub fn sync_view(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
        force_full: bool,
    ) {
        self.tick = self.tick.wrapping_add(1);
        let is_target = Self::is_target_plain_text_buffer(lang_type, filename_lower);

        if !self.config.enabled || !is_target {
            let doc_ptr = ed.doc_pointer();
            if let Some(pos) = self.styled_buffers.iter().position(|&k| k == (key.buffer_id, key.view_slot)) {
                self.styled_buffers.swap_remove(pos);
                // Clear our styles whenever the Scintilla lexer is plain text (L_TEXT or L_ASCII; never wipe syntax lexers!)
                if lang_type == L_TEXT || lang_type == L_ASCII {
                    ed.clear_document_style();
                }
            }
            // Mark this cache AND any sibling split-view sharing the same Scintilla Document dirty
            // so re-enabling restores BOTH span lines and warning-only lines across all views!
            for c in &mut self.caches {
                if c.key == key
                    || c.key.buffer_id == key.buffer_id
                    || (doc_ptr != 0 && c.doc_ptr == doc_ptr)
                {
                    c.dirty_full = true;
                    c.revealed_lines.clear();
                }
            }
            return;
        }

        let doc_len = ed.doc_len();
        let is_manual_forced = self.manual_force_buffers.contains(&key.buffer_id);
        if doc_len > self.config.max_auto_style_bytes && !is_manual_forced {
            let doc_ptr = ed.doc_pointer();
            let prev_cached_len = self
                .caches
                .iter()
                .filter(|c| c.key == key || c.key.buffer_id == key.buffer_id || (doc_ptr != 0 && c.doc_ptr == doc_ptr))
                .map(|c| c.index.byte_len())
                .max()
                .unwrap_or(0);
            if let Some(pos) = self.styled_buffers.iter().position(|&k| k == (key.buffer_id, key.view_slot)) {
                self.styled_buffers.swap_remove(pos);
                let clear_len = ed.end_styled().max(prev_cached_len).min(doc_len);
                if clear_len > 0 {
                    if lang_type == L_TEXT || lang_type == L_ASCII {
                        if clear_len == doc_len && doc_len <= self.config.max_auto_style_bytes.saturating_mul(2) {
                            ed.clear_document_style();
                        } else {
                            self.scratch_styles.clear();
                            self.scratch_styles.resize(clear_len, STYLE_DEFAULT_TEXT);
                            ed.apply_styling_ex(0, &self.scratch_styles);
                        }
                    }
                    ed.indicator_clear_range(self.warn_indic_id, 0, clear_len);
                }
            }
            self.caches.retain(|c| {
                !(c.key == key || c.key.buffer_id == key.buffer_id || (doc_ptr != 0 && c.doc_ptr == doc_ptr))
            });
            if self.scratch_styles.capacity() > 262_144 {
                self.scratch_styles.clear();
                self.scratch_styles.shrink_to(65_536);
            }
            let mb = (doc_len as f64) / (1024.0 * 1024.0);
            let msg = format!(
                "[사내메신저 테마: 대용량 보호 ({mb:.1}MB)] 멈춤 방지를 위해 자동 서식이 생략되었습니다 (플러그인 메뉴에서 켜기 가능)"
            );
            self.set_status_dedup(ed, &msg);
            return;
        }

        let eff_cp = resolve_effective_codepage(ed.codepage(), ed.system_acp());
        let (bg, fg) = ed.theme_bg_fg();
        let theme_sig = ThemeSig {
            bg,
            fg,
            large_font_delta: self.config.large_font_delta,
            reveal_mode: self.config.reveal_mode,
            warn_missing_space: self.config.warn_missing_space,
            allow_multiline: self.config.allow_multiline,
            color_bold: self.config.color_bold,
            wcag_auto_adjust: self.config.wcag_auto_adjust,
            light_blue_rgb: self.config.light_blue_rgb,
            light_red_rgb: self.config.light_red_rgb,
            light_dim_rgb: self.config.light_dim_rgb,
            dark_blue_rgb: self.config.dark_blue_rgb,
            dark_red_rgb: self.config.dark_red_rgb,
            dark_dim_rgb: self.config.dark_dim_rgb,
            warn_amber_rgb: self.config.warn_amber_rgb,
        };
        let (caret_pos, sel_s, sel_e) = ed.selection_bounds();
        let active_line = ed.line_from_position(caret_pos) as isize;
        let pre_end_styled = ed.end_styled();
        let doc_ptr = ed.doc_pointer();

        if !self.styled_buffers.contains(&(key.buffer_id, key.view_slot)) {
            self.styled_buffers.push((key.buffer_id, key.view_slot));
        }

        if doc_len == 0 {
            ed.configure_styles(&self.config, self.warn_indic_id);
            self.caches.retain(|c| c.key != key);
            self.emit_enabled_status(ed);
            return;
        }

        // Multiline paragraph mode uses direct full-buffer parse (isolated per blank-line paragraph).
        if self.config.allow_multiline {
            // Evict any stale single-line `ChunkedDocIndex` for this document (including split-view siblings)
            // so switching `allow_multiline: 0 -> 1 -> edit -> 0` can never reuse a stale cache!
            self.caches.retain(|c| {
                c.key != key && c.key.buffer_id != key.buffer_id && !(doc_ptr != 0 && c.doc_ptr == doc_ptr)
            });
            ed.configure_styles(&self.config, self.warn_indic_id);
            let eff_mode = if self.config.reveal_mode == RevealMode::Line {
                RevealMode::Smart
            } else {
                self.config.reveal_mode
            };
            let ctx = RevealContext {
                span_line: 0,
                active_line,
                caret_pos: caret_pos as isize,
                sel_start: sel_s as isize,
                sel_end: sel_e as isize,
                reveal_mode: eff_mode,
            };
            let warn_on = self.config.warn_missing_space;
            self.scratch_runs.clear();
            self.scratch_parse_warns.clear();
            ed.with_range(0, doc_len, |raw| {
                let spans = parse_multiline_paragraphs(raw, eff_cp);
                spans_to_runs(0, doc_len, &spans, ctx, &mut self.scratch_runs);
                write_runs_to_style_buffer(0, doc_len, &self.scratch_runs, &mut self.scratch_styles);
                if warn_on {
                    for (_, l_s, l_ce, _) in LineIter::new(raw) {
                        for w in find_missing_space_warnings(raw, l_s, l_ce, &spans, eff_cp) {
                            if w.len > 0 {
                                self.scratch_parse_warns.push(w);
                            }
                        }
                    }
                }
            });
            ed.apply_styling_ex(0, &self.scratch_styles);
            ed.indicator_clear_range(self.warn_indic_id, 0, doc_len);
            if warn_on {
                for w in &self.scratch_parse_warns {
                    ed.indicator_fill_range(self.warn_indic_id, w.start, w.len);
                }
            }
            self.shrink_scratch_buffers();
            ed.seal_end_styled(doc_len);
            Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);
            self.emit_enabled_status(ed);
            return;
        }

        // Hardware truth check: did Notepad++ (`activateBuffer` / `defineDocType` / `SCI_STYLECLEARALL`)
        // reset our custom style slots `61..=73` on this Scintilla HWND while we were in another tab or window?
        let hwnd_styles_wiped = !ed.are_custom_styles_intact();

        // Check existing line-indexed cache for `(buffer_id, view_slot)`
        let cache_pos = self.caches.iter().position(|c| c.key == key);
        let mut need_full_rebuild = force_full || cache_pos.is_none();
        let mut styles_configured = false;

        if let Some(cidx) = cache_pos {
            let c = &self.caches[cidx];
            if c.dirty_full
                || c.eff_cp != eff_cp
                || (doc_ptr != 0 && c.doc_ptr != doc_ptr)
                || (c.pending_edit.is_none() && c.index.byte_len() != doc_len)
                || (hwnd_styles_wiped && c.pending_edit.is_some())
            {
                need_full_rebuild = true;
            }
            if c.theme_sig != theme_sig || hwnd_styles_wiped {
                ed.configure_styles(&self.config, self.warn_indic_id);
                styles_configured = true;
                if c.theme_sig.warn_missing_space != theme_sig.warn_missing_space
                    || c.theme_sig.allow_multiline != theme_sig.allow_multiline
                    || (c.theme_sig.reveal_mode != theme_sig.reveal_mode && c.pending_edit.is_some())
                {
                    need_full_rebuild = true;
                }
            }
        } else {
            ed.configure_styles(&self.config, self.warn_indic_id);
            styles_configured = true;
        }

        if let (false, Some(cidx)) = (need_full_rebuild, cache_pos) {
            let pending = self.caches[cidx].pending_edit.take();
            let prev_theme_sig = self.caches[cidx].theme_sig;
            self.caches[cidx].theme_sig = theme_sig;
            self.caches[cidx].last_touch_tick = self.tick;

            if let Some((min_pos, max_old_end, net_delta)) = pending {
                let expected_len = ((self.caches[cidx].index.byte_len() as isize) + net_delta).max(0) as usize;
                if expected_len == doc_len {
                    // Incremental $O(K + \log L)$ window splice!
                    let old_lc = self.caches[cidx].index.line_count();
                    let (mut lo_ln, _) = self.caches[cidx].index.line_at_offset(min_pos);
                    // Include previous line if edit touched index 0 of `lo_ln` (e.g. `\r` + `\n` split/join!)
                    if lo_ln > 0 {
                        lo_ln -= 1;
                    }
                    let (old_end_ln, _) = self.caches[cidx].index.line_at_offset(max_old_end);
                    let old_hi_ln = (old_end_ln + 2).min(old_lc);

                    let win_start = self.caches[cidx].index.line_start(lo_ln);
                    let old_win_end = self.caches[cidx].index.line_start(old_hi_ln);
                    let new_win_end = ((old_win_end as isize) + net_delta).clamp(win_start as isize, doc_len as isize) as usize;

                    let warn_on = self.config.warn_missing_space;
                    let mut new_entries: Vec<CachedLine> = Vec::new();
                    ed.with_range(win_start, new_win_end, |win_slice| {
                        with_parse_workspace(|ws| {
                            for (_, l_s, l_ce, l_next) in LineIter::new(win_slice) {
                                new_entries.push(Self::build_cached_line_ws(
                                    ws,
                                    win_slice,
                                    l_s,
                                    l_ce,
                                    l_next,
                                    eff_cp,
                                    warn_on,
                                    &mut self.scratch_parse_spans,
                                    &mut self.scratch_parse_warns,
                                ));
                            }
                        });
                        if new_win_end == doc_len && win_slice.last().is_some_and(|&b| b == b'\n' || b == b'\r') {
                            new_entries.push(CachedLine::empty(0, 0));
                        }
                    });

                    let new_cnt = new_entries.len();
                    let line_delta = (new_cnt as isize) - ((old_hi_ln - lo_ln) as isize);
                    self.caches[cidx].index.splice_lines(lo_ln, old_hi_ln, new_entries);

                    if self.caches[cidx].index.byte_len() == doc_len {
                        // Collect previously revealed lines from BOTH this view and any sibling split view sharing `doc_ptr`/`buffer_id`
                        let mut prev_rev = core::mem::take(&mut self.caches[cidx].revealed_lines);
                        for (si, sib) in self.caches.iter_mut().enumerate() {
                            if si != cidx && (sib.key.buffer_id == key.buffer_id || (doc_ptr != 0 && sib.doc_ptr == doc_ptr)) {
                                prev_rev.extend(sib.revealed_lines.drain(..));
                            }
                        }
                        let mut to_restyle: Vec<usize> = Vec::new();
                        for old_rl in prev_rev.drain(..) {
                            if old_rl < lo_ln {
                                to_restyle.push(old_rl);
                            } else if old_rl >= old_hi_ln {
                                let shifted = ((old_rl as isize) + line_delta).max(0) as usize;
                                to_restyle.push(shifted);
                            }
                        }

                        let mut new_revealed = Vec::new();
                        Self::emit_line_range_from_index(
                            ed,
                            &self.caches[cidx].index,
                            lo_ln,
                            lo_ln + new_cnt,
                            active_line,
                            caret_pos as isize,
                            sel_s as isize,
                            sel_e as isize,
                            self.config.reveal_mode,
                            warn_on,
                            self.warn_indic_id,
                            &mut self.scratch_runs,
                            &mut self.scratch_styles,
                            &mut self.scratch_abs_spans,
                            &mut new_revealed,
                        );

                        // Also include active caret/selection span lines and any `[new_win_end .. pre_end_styled)` LexNull wipe repair!
                        self.refresh_reveal_and_unsealed_lines(
                            ed,
                            cidx,
                            lo_ln,
                            lo_ln + new_cnt,
                            new_win_end,
                            &to_restyle,
                            &mut new_revealed,
                            pre_end_styled,
                            doc_len,
                            active_line,
                            caret_pos,
                            sel_s,
                            sel_e,
                        );
                        self.caches[cidx].revealed_lines = new_revealed;
                        self.shrink_scratch_buffers();
                        ed.seal_end_styled(doc_len);
                        Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);
                        self.emit_enabled_status(ed);
                        return;
                    }
                }
            } else {
                // Zero-edit UI tick (tab switch return, Alt+Tab window focus return, cursor move, or scroll)!
                let doc_styles_wiped = hwnd_styles_wiped
                    || self.caches[cidx]
                        .index
                        .first_span_marker_offset()
                        .is_some_and(|off| {
                            off < doc_len && !matches!(ed.style_at(off), STYLE_HIDDEN | STYLE_DIM_MARKER)
                        });
                if doc_styles_wiped {
                    // Notepad++ / LexNull wiped style slots or character style bytes while switching tabs/windows:
                    // repaint the entire document `[0..lc)` directly from our cached `ChunkedDocIndex` in ONE pass!
                    let lc = self.caches[cidx].index.line_count();
                    let mut new_revealed = Vec::new();
                    Self::emit_line_range_from_index(
                        ed,
                        &self.caches[cidx].index,
                        0,
                        lc,
                        active_line,
                        caret_pos as isize,
                        sel_s as isize,
                        sel_e as isize,
                        self.config.reveal_mode,
                        self.config.warn_missing_space,
                        self.warn_indic_id,
                        &mut self.scratch_runs,
                        &mut self.scratch_styles,
                        &mut self.scratch_abs_spans,
                        &mut new_revealed,
                    );
                    new_revealed.sort_unstable();
                    new_revealed.dedup();
                    self.caches[cidx].revealed_lines = new_revealed;
                    self.shrink_scratch_buffers();
                    ed.seal_end_styled(doc_len);
                    Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);
                    self.emit_enabled_status(ed);
                    return;
                }
                let reveal_mode_changed = prev_theme_sig.reveal_mode != theme_sig.reveal_mode;
                let mut prev_rev = core::mem::take(&mut self.caches[cidx].revealed_lines);
                for (si, sib) in self.caches.iter_mut().enumerate() {
                    if si != cidx && (sib.key.buffer_id == key.buffer_id || (doc_ptr != 0 && sib.doc_ptr == doc_ptr)) {
                        prev_rev.extend(sib.revealed_lines.drain(..));
                        if reveal_mode_changed {
                            // Style bytes (72 vs 73) live in the shared Scintilla Document, so reflect
                            // the full-document reveal_mode repaint in sibling caches while preserving
                            // per-view RGB/font signature fields so the other pane still configures styles!
                            sib.theme_sig.reveal_mode = theme_sig.reveal_mode;
                        }
                    }
                }
                let mut candidate_lines: Vec<usize> = Vec::new();

                if reveal_mode_changed {
                    let lc = self.caches[cidx].index.line_count();
                    self.caches[cidx].index.collect_span_lines_in_range(0, lc, &mut candidate_lines);
                } else {
                    candidate_lines.extend(prev_rev.drain(..));
                    let sel_lo_ln = ed.line_from_position(sel_s);
                    let sel_hi_ln = ed.line_from_position(sel_e) + 1;
                    let mut sel_span_lns = Vec::new();
                    self.caches[cidx]
                        .index
                        .collect_span_lines_in_range(sel_lo_ln, sel_hi_ln, &mut sel_span_lns);
                    candidate_lines.extend(sel_span_lns);

                    let mut seal_target = doc_len;
                    if pre_end_styled < doc_len {
                        let (unsealed_lo, _) = self.caches[cidx].index.line_at_offset(pre_end_styled);
                        let lc = self.caches[cidx].index.line_count();
                        let vis_lo = ed.first_visible_doc_line();
                        let vis_hi = (vis_lo + ed.visible_doc_line_span() + 8).min(lc);
                        let mut unsealed_spans = Vec::new();
                        self.caches[cidx]
                            .index
                            .collect_span_lines_in_range(unsealed_lo, lc, &mut unsealed_spans);
                        if unsealed_spans.len() <= 512 {
                            candidate_lines.extend(unsealed_spans);
                        } else {
                            for ln in unsealed_spans {
                                if ln <= vis_hi {
                                    candidate_lines.push(ln);
                                }
                            }
                            if vis_hi < lc {
                                seal_target = self.caches[cidx].index.line_start(vis_hi).max(pre_end_styled);
                            }
                        }
                    }

                    candidate_lines.sort_unstable();
                    candidate_lines.dedup();

                    let mut new_revealed = Vec::new();
                    let warn_on = self.config.warn_missing_space;
                    for ln in candidate_lines {
                        Self::emit_line_range_from_index(
                            ed,
                            &self.caches[cidx].index,
                            ln,
                            ln + 1,
                            active_line,
                            caret_pos as isize,
                            sel_s as isize,
                            sel_e as isize,
                            self.config.reveal_mode,
                            warn_on,
                            self.warn_indic_id,
                            &mut self.scratch_runs,
                            &mut self.scratch_styles,
                            &mut self.scratch_abs_spans,
                            &mut new_revealed,
                        );
                    }
                    new_revealed.sort_unstable();
                    new_revealed.dedup();
                    self.caches[cidx].revealed_lines = new_revealed;
                    self.shrink_scratch_buffers();
                    ed.seal_end_styled(seal_target);
                    Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);
                    self.emit_enabled_status(ed);
                    return;
                }

                candidate_lines.sort_unstable();
                candidate_lines.dedup();

                let mut new_revealed = Vec::new();
                let warn_on = self.config.warn_missing_space;
                for ln in candidate_lines {
                    Self::emit_line_range_from_index(
                        ed,
                        &self.caches[cidx].index,
                        ln,
                        ln + 1,
                        active_line,
                        caret_pos as isize,
                        sel_s as isize,
                        sel_e as isize,
                        self.config.reveal_mode,
                        warn_on,
                        self.warn_indic_id,
                        &mut self.scratch_runs,
                        &mut self.scratch_styles,
                        &mut self.scratch_abs_spans,
                        &mut new_revealed,
                    );
                }
                new_revealed.sort_unstable();
                new_revealed.dedup();
                self.caches[cidx].revealed_lines = new_revealed;
                self.shrink_scratch_buffers();
                ed.seal_end_styled(doc_len);
                Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);
                self.emit_enabled_status(ed);
                return;
            }
        }

        // Full document scan & streaming `ChunkedDocIndexBuilder` + SINGLE `SCI_SETSTYLINGEX` call!
        // Zero 100k flat `Vec<CachedLine>` allocation, zero per-line `Vec<Span>` heap allocs for 0/1-span lines,
        // single `configure_styles` call, and pin-free RSS shrink!
        if !styles_configured {
            ed.configure_styles(&self.config, self.warn_indic_id);
        }
        let warn_on = self.config.warn_missing_space;
        let reveal_mode = self.config.reveal_mode;
        let mut idx_builder = ChunkedDocIndexBuilder::with_estimated_bytes(doc_len);
        let mut revealed_lines: Vec<usize> = Vec::new();
        let mut all_warnings: Vec<(usize, usize)> = Vec::new();
        self.scratch_styles.clear();
        self.scratch_styles.resize(doc_len, STYLE_DEFAULT_TEXT);

        ed.with_range(0, doc_len, |raw| {
            with_parse_workspace(|ws| {
            for (ln, l_s, l_ce, l_next) in LineIter::new(raw) {
                let entry = Self::build_cached_line_ws(
                    ws,
                    raw,
                    l_s,
                    l_ce,
                    l_next,
                    eff_cp,
                    warn_on,
                    &mut self.scratch_parse_spans,
                    &mut self.scratch_parse_warns,
                );
                if !self.scratch_parse_spans.is_empty() {
                    let line_rev: Option<bool> = match reveal_mode {
                        RevealMode::Never => Some(false),
                        RevealMode::Always => Some(true),
                        RevealMode::Line => Some(ln as isize == active_line),
                        RevealMode::Smart => {
                            if l_next < sel_s || l_s > sel_e {
                                Some(false)
                            } else {
                                None
                            }
                        }
                    };
                    let spans = &self.scratch_parse_spans;
                    let mut disjoint_ordered = true;
                    if spans.len() > 1 {
                        let mut prev_ce = spans[0].c_end;
                        for sp in &spans[1..] {
                            if sp.o_start < prev_ce {
                                disjoint_ordered = false;
                                break;
                            }
                            prev_ce = sp.c_end;
                        }
                    }
                    let buf_len = self.scratch_styles.len();
                    let line_revealed = if disjoint_ordered {
                        if let Some(rev) = line_rev {
                            let m_st = if rev { STYLE_DIM_MARKER } else { STYLE_HIDDEN };
                            for sp in spans.iter() {
                                let os = sp.o_start.min(buf_len);
                                let oe = sp.o_end.min(buf_len);
                                let cs = sp.c_start.min(buf_len);
                                let ce = sp.c_end.min(buf_len);
                                if oe > os { self.scratch_styles[os..oe].fill(m_st); }
                                if cs > oe { self.scratch_styles[oe..cs].fill(bitmask_to_style(sp.flag)); }
                                if ce > cs { self.scratch_styles[cs..ce].fill(m_st); }
                            }
                            rev
                        } else {
                            let ctx = RevealContext {
                                span_line: ln as isize,
                                active_line,
                                caret_pos: caret_pos as isize,
                                sel_start: sel_s as isize,
                                sel_end: sel_e as isize,
                                reveal_mode,
                            };
                            let mut any_rev = false;
                            for sp in spans.iter() {
                                if Self::paint_single_abs_span(
                                    0, sp.o_start, sp.o_end, sp.c_start, sp.c_end, sp.flag, ctx, &mut self.scratch_styles
                                ) {
                                    any_rev = true;
                                }
                            }
                            any_rev
                        }
                    } else {
                        let ctx = RevealContext {
                            span_line: ln as isize,
                            active_line,
                            caret_pos: caret_pos as isize,
                            sel_start: sel_s as isize,
                            sel_end: sel_e as isize,
                            reveal_mode,
                        };
                        let mut any_rev = false;
                        for sp in spans.iter() {
                            if !any_rev && should_reveal_span(sp.o_start, sp.c_end, ctx) {
                                any_rev = true;
                            }
                        }
                        self.scratch_runs.clear();
                        spans_to_runs(l_s, l_next, spans, ctx, &mut self.scratch_runs);
                        for r in self.scratch_runs.iter() {
                            if r.style != STYLE_DEFAULT_TEXT {
                                let s = r.start.min(buf_len);
                                let e = (r.start + r.len).min(buf_len);
                                if e > s {
                                    self.scratch_styles[s..e].fill(r.style);
                                }
                            }
                        }
                        any_rev
                    };
                    if line_revealed {
                        revealed_lines.push(ln);
                    }
                }
                if warn_on {
                    entry.rel_warnings.for_each(|w| {
                        if w.len > 0 {
                            all_warnings.push((l_s + w.start, w.len));
                        }
                    });
                }
                idx_builder.push(entry);
            }
            });
            if raw.last().is_some_and(|&b| b == b'\n' || b == b'\r') {
                idx_builder.push(CachedLine::empty(0, 0));
            }
        });

        ed.apply_styling_ex(0, &self.scratch_styles);
        self.shrink_scratch_buffers();
        ed.indicator_clear_range(self.warn_indic_id, 0, doc_len);
        if warn_on && !all_warnings.is_empty() {
            ed.indicator_fill_ranges(self.warn_indic_id, &all_warnings);
        }
        ed.seal_end_styled(doc_len);
        Self::suppress_hidden_brace_highlight(ed, caret_pos, doc_len);

        let new_cache = ViewDocCache {
            key,
            doc_ptr,
            eff_cp,
            theme_sig,
            index: idx_builder.finish(),
            pending_edit: None,
            revealed_lines,
            last_touch_tick: self.tick,
            dirty_full: false,
        };
        // Synchronize sibling split-views sharing the same Scintilla Document:
        // this full rebuild just repainted all styles/indicators with `eff_cp` and `theme_sig`,
        // so sibling caches must drop stale `revealed_lines` and mark `dirty_full` if their
        // codepage/theme signature differs.
        for sib in &mut self.caches {
            if sib.key != key
                && (sib.key.buffer_id == key.buffer_id || (doc_ptr != 0 && sib.doc_ptr == doc_ptr))
            {
                sib.revealed_lines.clear();
                if sib.eff_cp != eff_cp || sib.theme_sig != theme_sig {
                    sib.dirty_full = true;
                }
            }
        }
        if let Some(cidx) = self.caches.iter().position(|c| c.key == key) {
            self.caches[cidx] = new_cache;
        } else {
            if self.caches.len() >= MAX_CACHED_VIEWS {
                if let Some((evict_idx, _)) = self
                    .caches
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, c)| c.last_touch_tick)
                {
                    self.caches.swap_remove(evict_idx);
                }
            }
            self.caches.push(new_cache);
        }

        self.emit_enabled_status(ed);
    }

    #[allow(clippy::too_many_arguments)]
    fn refresh_reveal_and_unsealed_lines(
        &mut self,
        ed: &mut impl EditorOps,
        cidx: usize,
        already_lo: usize,
        already_hi: usize,
        new_win_end: usize,
        prev_revealed_outside: &[usize],
        new_revealed: &mut Vec<usize>,
        pre_end_styled: usize,
        doc_len: usize,
        active_line: isize,
        caret_pos: usize,
        sel_s: usize,
        sel_e: usize,
    ) {
        let mut extra_lines: Vec<usize> = prev_revealed_outside.to_vec();
        let sel_lo = ed.line_from_position(sel_s);
        let sel_hi = ed.line_from_position(sel_e) + 1;
        let mut sel_spans = Vec::new();
        self.caches[cidx]
            .index
            .collect_span_lines_in_range(sel_lo, sel_hi, &mut sel_spans);
        extra_lines.extend(sel_spans);

        // Scintilla's `CellBuffer` shifts all style bytes after `new_win_end` in lockstep on insert/delete.
        // Only if `LexNull` ran before `sync_view` (`pre_end_styled > new_win_end`) were `[new_win_end .. pre_end_styled)`
        // bytes reset to `STYLE_DEFAULT (0)`. Repair that exact `[already_hi .. wiped_hi)` range + verify visible viewport!
        let lc = self.caches[cidx].index.line_count();
        if pre_end_styled > new_win_end {
            let (wiped_ln, _) = self.caches[cidx].index.line_at_offset(pre_end_styled.min(doc_len));
            let wiped_hi = (wiped_ln + 1).min(lc);
            if wiped_hi > already_hi {
                let mut wiped_spans = Vec::new();
                self.caches[cidx]
                    .index
                    .collect_span_lines_in_range(already_hi, wiped_hi, &mut wiped_spans);
                extra_lines.extend(wiped_spans);
            }
        }

        // Defense-in-depth $O(1)$-per-visible-line check across the active viewport (`<= ~60` lines)
        let vis_lo = ed.first_visible_doc_line().saturating_sub(2);
        let vis_hi = (vis_lo + ed.visible_doc_line_span() + 6).min(lc);
        let mut vis_spans = Vec::new();
        self.caches[cidx]
            .index
            .collect_span_lines_in_range(vis_lo, vis_hi, &mut vis_spans);
        for ln in vis_spans {
            if ln >= already_lo && ln < already_hi {
                continue;
            }
            if let Some((l_s, _, entry)) = self.caches[cidx].index.get_line(ln) {
                if let Some(sp0) = entry.rel_spans.first_span() {
                    let st = ed.style_at(l_s + sp0.o_start);
                    if st != STYLE_HIDDEN && st != STYLE_DIM_MARKER {
                        extra_lines.push(ln);
                    }
                }
            }
        }

        extra_lines.sort_unstable();
        extra_lines.dedup();
        let warn_on = self.config.warn_missing_space;
        for ln in extra_lines {
            if ln >= already_lo && ln < already_hi {
                continue;
            }
            Self::emit_line_range_from_index(
                ed,
                &self.caches[cidx].index,
                ln,
                ln + 1,
                active_line,
                caret_pos as isize,
                sel_s as isize,
                sel_e as isize,
                self.config.reveal_mode,
                warn_on,
                self.warn_indic_id,
                &mut self.scratch_runs,
                &mut self.scratch_styles,
                &mut self.scratch_abs_spans,
                new_revealed,
            );
        }
        new_revealed.sort_unstable();
        new_revealed.dedup();
    }

    fn emit_enabled_status(&mut self, ed: &mut impl EditorOps) {
        let msg = format!(
            "[사내메신저 테마: 켜짐 ({})] (( 파랑 )) | [[ 빨강 ]] | ((( 큰 파랑+밑줄 ))) | [[[ 큰 빨강+밑줄 ]]] | **굵은 볼드체**",
            self.config.reveal_mode.label_ko()
        );
        self.set_status_dedup(ed, &msg);
    }

    /// Runs a shortcut command (`Ctrl+Alt+1..6`) with a post-mutation `SCN_MODIFIED` drain hook so
    /// re-entrant Win32 `replace_target` edits use the $O(K + \log L)$ incremental splice fast path!
    pub fn run_shortcut_with_drain(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
        action: ShortcutAction,
        drain_modifications: impl FnOnce(&mut Self),
    ) -> Option<Vec<u8>> {
        if action == ShortcutAction::CopyPlain {
            self.last_status.clear();
            let (_, sel_s, sel_e) = ed.selection_bounds();
            let doc_len = ed.doc_len();
            // Zero-parse $O(N)$ block-skipping `memcpy` fast path when copying the entire document and `ChunkedDocIndex` is clean!
            let is_single_empty = ed.selections_count() <= 1 && sel_s == sel_e;
            if is_single_empty && doc_len > 0 && !self.config.allow_multiline {
                let eff_cp = resolve_effective_codepage(ed.codepage(), ed.system_acp());
                let doc_ptr = ed.doc_pointer();
                if let Some(c) = self.caches.iter().find(|c| {
                    c.key == key
                        && !c.dirty_full
                        && c.pending_edit.is_none()
                        && c.eff_cp == eff_cp
                        && (doc_ptr == 0 || c.doc_ptr == doc_ptr)
                        && c.index.byte_len() == doc_len
                }) {
                    let mut stripped = Vec::with_capacity(doc_len);
                    ed.with_range(0, doc_len, |raw| {
                        c.index.strip_all_into(raw, &mut stripped);
                    });
                    ed.copy_text(&stripped);
                    let detail = if doc_len > stripped.len() {
                        "강조 기호 자동 제거됨"
                    } else {
                        "제거할 강조 기호 없음"
                    };
                    ed.set_status_bar(&format!("[사내메신저 테마] 기호 제외 텍스트 복사 완료 ({detail})"));
                    return Some(stripped);
                }
            }
            return execute_shortcut_action(ed, &self.config, action);
        }

        let can_mutate = !ed.is_read_only() && ed.selections_count() <= 1;
        if can_mutate {
            if !self.config.enabled {
                self.config.enabled = true;
            }
            if !self.manual_force_buffers.contains(&key.buffer_id) {
                self.manual_force_buffers.push(key.buffer_id);
            }
        } else {
            self.last_status.clear();
        }
        let res = execute_shortcut_action(ed, &self.config, action);
        drain_modifications(self);
        if can_mutate {
            self.sync_view(ed, key, lang_type, filename_lower, false);
        }
        res
    }

    pub fn run_shortcut(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
        action: ShortcutAction,
    ) -> Option<Vec<u8>> {
        self.run_shortcut_with_drain(ed, key, lang_type, filename_lower, action, |_| {})
    }

    pub fn toggle_enabled(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
    ) -> bool {
        self.config.enabled = !self.config.enabled;
        if self.config.enabled {
            if !self.manual_force_buffers.contains(&key.buffer_id) {
                self.manual_force_buffers.push(key.buffer_id);
            }
            self.last_status.clear();
            self.sync_view(ed, key, lang_type, filename_lower, true);
            if self.last_status.is_empty() {
                self.set_status_dedup(ed, "[사내메신저 테마: 켜짐] 일반 텍스트(.txt) 탭에서 실시간 강조가 적용됩니다.");
            }
        } else {
            self.invalidate_all();
            if Self::is_target_plain_text_buffer(lang_type, filename_lower) {
                ed.clear_document_style();
            }
            self.set_status_dedup(ed, "[사내메신저 테마: 꺼짐] 실시간 강조 서식이 해제되었습니다.");
        }
        self.config.enabled
    }

    pub fn cycle_reveal_mode(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
    ) -> RevealMode {
        self.config.reveal_mode = self.config.reveal_mode.next_cycle();
        self.last_status.clear();
        self.sync_view(ed, key, lang_type, filename_lower, false);
        if self.last_status.is_empty() {
            let msg = format!(
                "[사내메신저 테마] 기호 표시 모드: {}",
                self.config.reveal_mode.label_ko()
            );
            self.set_status_dedup(ed, &msg);
        }
        self.config.reveal_mode
    }

    pub fn toggle_warn_missing_space(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
    ) -> bool {
        self.config.warn_missing_space = !self.config.warn_missing_space;
        self.last_status.clear();
        self.sync_view(ed, key, lang_type, filename_lower, true);
        let state_ko = if self.config.warn_missing_space { "켜짐" } else { "꺼짐" };
        let msg = format!("[사내메신저 테마] 공백 누락 오타 점선 힌트: {state_ko}");
        self.set_status_dedup(ed, &msg);
        self.config.warn_missing_space
    }

    /// Optional `permanent_delete_markers=1` handler on `NPPN_FILESAVED` with post-replace deferred queue purge
    /// so re-entrant `SCN_MODIFIED` notifications never poison the freshly rebuilt stripped cache!
    pub fn on_file_saved_permanent_strip_with_drain(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
        drain_modifications: impl FnOnce(&mut Self),
    ) -> bool {
        if !self.config.enabled
            || !self.config.permanent_delete_markers
            || ed.is_read_only()
            || !Self::is_target_plain_text_buffer(lang_type, filename_lower)
        {
            return false;
        }
        let doc_len = ed.doc_len();
        if doc_len == 0 {
            return false;
        }
        let eff_cp = resolve_effective_codepage(ed.codepage(), ed.system_acp());
        let raw = ed.get_range_vec(0, doc_len);
        let stripped = strip_plain_bytes_fast(&raw, self.config.allow_multiline, eff_cp);
        if stripped.len() == raw.len() {
            return false;
        }
        let (caret_pos, _, _) = ed.selection_bounds();
        let new_caret = map_offset_after_strip(&raw, caret_pos, self.config.allow_multiline, eff_cp);
        ed.begin_undo_action();
        ed.replace_target(0, doc_len, &stripped);
        ed.set_sel(new_caret, new_caret);
        ed.end_undo_action();
        drain_modifications(self);
        self.invalidate_buffer(key.buffer_id);
        self.sync_view(ed, key, lang_type, filename_lower, true);
        true
    }

    pub fn on_file_saved_permanent_strip(
        &mut self,
        ed: &mut impl EditorOps,
        key: ViewCacheKey,
        lang_type: i32,
        filename_lower: &str,
    ) -> bool {
        self.on_file_saved_permanent_strip_with_drain(ed, key, lang_type, filename_lower, |_| {})
    }
}

impl MessengerController {
    /// Returns `true` when a non-content/non-selection/non-vscroll `SCN_UPDATEUI` tick
    /// (such as `SC_UPDATE_H_SCROLL` or split-bar resize `updated == 0`) can exit in `O(1)`
    /// without redundant Win32/Scintilla queries.
    #[inline]
    pub fn can_skip_non_content_updateui(
        &self,
        key: ViewCacheKey,
        doc_ptr: usize,
        doc_len: usize,
        end_styled: usize,
    ) -> bool {
        if !self.config.enabled {
            return !self.styled_buffers.contains(&(key.buffer_id, key.view_slot));
        }
        if doc_len > self.config.max_auto_style_bytes && !self.manual_force_buffers.contains(&key.buffer_id) {
            return !self.styled_buffers.contains(&(key.buffer_id, key.view_slot));
        }
        if end_styled < doc_len {
            return false;
        }
        for c in &self.caches {
            if c.key == key {
                return !c.dirty_full
                    && c.pending_edit.is_none()
                    && (doc_ptr == 0 || c.doc_ptr == doc_ptr)
                    && c.index.byte_len() == doc_len;
            }
        }
        false
    }

    /// Zero-`SendMessageW` fast-exit check keyed purely by `(view_slot, doc_ptr)` via `SciFnDirect`.
    #[inline]
    pub fn can_skip_non_content_updateui_by_slot(
        &self,
        slot: u8,
        doc_ptr: usize,
        doc_len: usize,
        end_styled: usize,
    ) -> bool {
        if end_styled < doc_len || doc_ptr == 0 || !self.config.enabled {
            return false;
        }
        for c in &self.caches {
            if c.key.view_slot == slot && c.doc_ptr == doc_ptr {
                return !c.dirty_full && c.pending_edit.is_none() && c.index.byte_len() == doc_len;
            }
        }
        false
    }

    pub fn find_key_for_slot_and_doc(&self, slot: u8, doc_ptr: usize) -> Option<(ViewCacheKey, bool)> {
        for c in &self.caches {
            if c.key.view_slot == slot && c.doc_ptr == doc_ptr {
                let is_styled = self.styled_buffers.contains(&(c.key.buffer_id, slot));
                return Some((c.key, is_styled));
            }
        }
        None
    }
}
