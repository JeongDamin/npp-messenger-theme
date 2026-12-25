//! Byte-level Corporate Messenger Shortcut State Machine (`Ctrl+Alt+1~6`).
//!
//! Preserves 100% parity with all 22+ shortcut invariants (wrap/unwrap/swap, empty-caret empty-pair
//! toggle including 1-space Auto-Insert `(( |))`, empty-caret enclosing span inner-first toggle/swap,
//! empty-caret word auto-expansion with single-paren `(참고)` triple-fusion guard space, partial/split
//! hidden-delimiter snapping, crossed-span flattening, bold inner flattening, multi-line indent + list
//! bullet preservation, multi-line hidden-delimiter left/right expansion, UTF-8 BOM `[0..3]` protection,
//! mid-codepoint UTF-8/DBCS boundary snapping, single-step Undo transaction, and plain copy `Ctrl+Alt+6`).

use crate::constants::*;
use crate::editor::EditorOps;
use crate::encoding::*;
use crate::parser::*;

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Returns `true` iff `idx` in `line_raw` is the 2nd (trail) byte of a DBCS character (`CP949/932/936/950`).
#[inline]
fn is_dbcs_trail_in_slice(line_raw: &[u8], idx: usize, eff_cp: u32) -> bool {
    if !is_dbcs_codepage(eff_cp) || idx >= line_raw.len() {
        return false;
    }
    let mut mask = Vec::new();
    build_dbcs_trail_mask(line_raw, 0, idx + 1, eff_cp, &mut mask);
    mask.get(idx).copied().unwrap_or(false)
}

/// Returns `true` iff document byte offset `pos` in `ed` is NOT a DBCS trail byte.
#[inline]
fn is_dbcs_char_boundary_in_ed(ed: &mut impl EditorOps, pos: usize, eff_cp: u32) -> bool {
    if !is_dbcs_codepage(eff_cp) {
        return true;
    }
    let ln = ed.line_from_position(pos);
    let l_s = ed.position_from_line(ln);
    if pos <= l_s {
        return true;
    }
    let prefix = ed.get_range_vec(l_s, pos + 1);
    !is_dbcs_trail_in_slice(&prefix, pos - l_s, eff_cp)
}

/// Returns `Some(byte)` at `pos` iff `pos` is an ASCII byte and NOT a DBCS trail byte.
#[inline]
fn unmasked_byte_at_ed(ed: &mut impl EditorOps, pos: usize, eff_cp: u32) -> Option<u8> {
    if !is_dbcs_char_boundary_in_ed(ed, pos, eff_cp) {
        return None;
    }
    ed.get_range_vec(pos, pos + 1).first().copied()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    WrapBlue,      // Ctrl+Alt+1: `(( ` .. ` ))`
    WrapRed,       // Ctrl+Alt+2: `[[ ` .. ` ]]`
    WrapBlueLarge, // Ctrl+Alt+3: `((( ` .. ` )))`
    WrapRedLarge,  // Ctrl+Alt+4: `[[[ ` .. ` ]]]`
    WrapBold,      // Ctrl+Alt+5: `**` .. `**`
    CopyPlain,     // Ctrl+Alt+6: Copy plain text without valid markers
}

impl ShortcutAction {
    pub const fn tokens(self) -> Option<(&'static [u8], &'static [u8], bool)> {
        match self {
            Self::WrapBlue => Some((b"(( ", b" ))", true)),
            Self::WrapRed => Some((b"[[ ", b" ]]", true)),
            Self::WrapBlueLarge => Some((b"((( ", b" )))", true)),
            Self::WrapRedLarge => Some((b"[[[ ", b" ]]]", true)),
            Self::WrapBold => Some((b"**", b"**", false)),
            Self::CopyPlain => None,
        }
    }
}

#[inline]
fn split_indent_bytes(body: &[u8], eff_cp: u32) -> (&[u8], &[u8]) {
    let mut pos = 0usize;
    let n = body.len();
    while pos < n {
        let wl = hspace_len_at(body, pos, n, eff_cp);
        if wl == 0 {
            break;
        }
        pos += wl;
    }
    (&body[..pos], &body[pos..])
}

#[inline]
fn split_trailing_hspace_bytes(core: &[u8], eff_cp: u32) -> (&[u8], &[u8]) {
    let mut end = core.len();
    if is_dbcs_codepage(eff_cp) && end > 0 {
        let mut mask = Vec::new();
        build_dbcs_trail_mask(core, 0, end, eff_cp, &mut mask);
        while end > 0 {
            let wl = hspace_len_ending_at_safe(core, end, 0, eff_cp, Some(&mask));
            if wl == 0 {
                break;
            }
            end -= wl;
        }
    } else {
        while end > 0 {
            let wl = hspace_len_ending_at(core, end, 0, eff_cp);
            if wl == 0 {
                break;
            }
            end -= wl;
        }
    }
    (&core[..end], &core[end..])
}

#[inline]
fn trim_ascii_space_right(mut s: &[u8]) -> &[u8] {
    while s.last() == Some(&b' ') {
        s = &s[..s.len() - 1];
    }
    s
}

#[inline]
fn trim_ascii_space_left(mut s: &[u8]) -> &[u8] {
    while s.first() == Some(&b' ') {
        s = &s[1..];
    }
    s
}

/// Unwraps `raw` iff a SINGLE matched span of `(open_tok, close_tok)` covers `[0..raw.len()]` 100%.
pub fn unwrap_exact_bytes(raw: &[u8], open_tok: &[u8], close_tok: &[u8], eff_cp: u32) -> Option<Vec<u8>> {
    let open_sym = trim_ascii_space_right(open_tok);
    let close_sym = trim_ascii_space_left(close_tok);
    if raw.len() <= open_sym.len() + close_sym.len()
        || !raw.starts_with(open_sym)
        || !raw.ends_with(close_sym)
    {
        return None;
    }
    let has_nl = raw.contains(&b'\n') || raw.contains(&b'\r');
    let spans = if has_nl {
        parse_multiline_paragraphs(raw, eff_cp)
    } else {
        parse_segment(raw, 0, raw.len(), eff_cp)
    };
    let expected_flag = if open_tok == b"**" && close_tok == b"**" {
        Some(FLAG_BOLD)
    } else {
        BRACKET_STYLES
            .iter()
            .find(|&&(o, c, _)| o == open_tok && c == close_tok)
            .map(|&(_, _, fl)| fl)
    };
    for sp in spans {
        if sp.o_start == 0 && sp.c_end == raw.len() {
            if expected_flag.is_none_or(|ef| sp.flag == ef) {
                return Some(raw[sp.o_end..sp.c_start].to_vec());
            }
        }
    }
    None
}

pub fn strip_bold_markers_in_bytes(raw_slice: &[u8], eff_cp: u32) -> Vec<u8> {
    let spans = parse_segment(raw_slice, 0, raw_slice.len(), eff_cp);
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for sp in spans {
        if sp.flag == FLAG_BOLD {
            cuts.push((sp.o_start, sp.o_end));
            cuts.push((sp.c_start, sp.c_end));
        }
    }
    if cuts.is_empty() {
        return raw_slice.to_vec();
    }
    cuts.sort_unstable();
    let mut out = Vec::with_capacity(raw_slice.len());
    let mut cur = 0usize;
    for (sc, ec) in cuts {
        if sc > cur {
            out.extend_from_slice(&raw_slice[cur..sc]);
        }
        cur = cur.max(ec);
    }
    if cur < raw_slice.len() {
        out.extend_from_slice(&raw_slice[cur..]);
    }
    out
}

pub fn strip_bracket_markers_in_bytes(raw_slice: &[u8], eff_cp: u32) -> Vec<u8> {
    let spans = parse_segment(raw_slice, 0, raw_slice.len(), eff_cp);
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for sp in spans {
        if (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0 {
            cuts.push((sp.o_start, sp.o_end));
            cuts.push((sp.c_start, sp.c_end));
        }
    }
    if cuts.is_empty() {
        return raw_slice.to_vec();
    }
    cuts.sort_unstable();
    let mut out = Vec::with_capacity(raw_slice.len());
    let mut cur = 0usize;
    for (sc, ec) in cuts {
        if sc > cur {
            out.extend_from_slice(&raw_slice[cur..sc]);
        }
        cur = cur.max(ec);
    }
    if cur < raw_slice.len() {
        out.extend_from_slice(&raw_slice[cur..]);
    }
    out
}

pub fn is_stars_or_hspace_only(raw_b: &[u8], eff_cp: u32) -> bool {
    if raw_b.is_empty() {
        return false;
    }
    let mut has_star = false;
    let mut i = 0usize;
    let n = raw_b.len();
    while i < n {
        if raw_b[i] == b'*' {
            has_star = true;
            i += 1;
            continue;
        }
        let ws = hspace_len_at(raw_b, i, n, eff_cp);
        if ws > 0 {
            i += ws;
            continue;
        }
        return false;
    }
    has_star
}

fn concat3(a: &[u8], b: &[u8], c: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(a.len() + b.len() + c.len());
    v.extend_from_slice(a);
    v.extend_from_slice(b);
    v.extend_from_slice(c);
    v
}

fn concat5(a: &[u8], b: &[u8], c: &[u8], d: &[u8], e: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(a.len() + b.len() + c.len() + d.len() + e.len());
    v.extend_from_slice(a);
    v.extend_from_slice(b);
    v.extend_from_slice(c);
    v.extend_from_slice(d);
    v.extend_from_slice(e);
    v
}

fn is_bracket_pair(open_tok: &[u8], close_tok: &[u8]) -> bool {
    BRACKET_STYLES.iter().any(|&(o, c, _)| o == open_tok && c == close_tok)
}

pub fn has_exact_or_bold_wrapped_style(
    raw: &[u8],
    open_tok: &[u8],
    close_tok: &[u8],
    eff_cp: u32,
) -> Option<Vec<u8>> {
    if let Some(u1) = unwrap_exact_bytes(raw, open_tok, close_tok, eff_cp) {
        return Some(u1);
    }
    if is_bracket_pair(open_tok, close_tok) {
        if let Some(ib) = unwrap_exact_bytes(raw, b"**", b"**", eff_cp) {
            if let Some(u2) = unwrap_exact_bytes(&ib, open_tok, close_tok, eff_cp) {
                return Some(concat3(b"**", &u2, b"**"));
            }
        }
    } else if open_tok == b"**" && close_tok == b"**" {
        for &(o_br, c_br, _) in &BRACKET_STYLES {
            if let Some(ibr) = unwrap_exact_bytes(raw, o_br, c_br, eff_cp) {
                if let Some(u2) = unwrap_exact_bytes(&ibr, b"**", b"**", eff_cp) {
                    return Some(concat3(o_br, &u2, c_br));
                }
            }
        }
        let b_sps: Vec<Span> = parse_segment(raw, 0, raw.len(), eff_cp)
            .into_iter()
            .filter(|sp| sp.flag == FLAG_BOLD)
            .collect();
        if b_sps.len() == 1 {
            let sp = b_sps[0];
            if raw[..sp.o_start].iter().all(|&b| b == b'*')
                && raw[sp.c_end..].iter().all(|&b| b == b'*')
            {
                return Some(concat3(&raw[..sp.o_start], &raw[sp.o_end..sp.c_start], &raw[sp.c_end..]));
            }
        }
    }
    None
}

fn replace_competing_bracket(
    core: &[u8],
    open_tok: &[u8],
    close_tok: &[u8],
    eff_cp: u32,
    allow_same_unwrap: bool,
) -> Option<Vec<u8>> {
    for &(o2, c2, _) in &BRACKET_STYLES {
        if (o2, c2) != (open_tok, close_tok) {
            if let Some(u2) = unwrap_exact_bytes(core, o2, c2, eff_cp) {
                return Some(concat3(open_tok, &u2, close_tok));
            }
        }
    }
    if let Some(inner_bold) = unwrap_exact_bytes(core, b"**", b"**", eff_cp) {
        if let Some(u_same) = unwrap_exact_bytes(&inner_bold, open_tok, close_tok, eff_cp) {
            return if allow_same_unwrap {
                Some(concat3(b"**", &u_same, b"**"))
            } else {
                Some(core.to_vec())
            };
        }
        for &(o2, c2, _) in &BRACKET_STYLES {
            if (o2, c2) != (open_tok, close_tok) {
                if let Some(u2) = unwrap_exact_bytes(&inner_bold, o2, c2, eff_cp) {
                    return Some(concat5(b"**", open_tok, &u2, close_tok, b"**"));
                }
            }
        }
    }
    None
}

struct LineWrapParts<'a> {
    ws_only: bool,
    wrap_prefix: Vec<u8>,
    target: &'a [u8],
    wrap_suffix: Vec<u8>,
    eol: &'a [u8],
}

fn extract_line_wrap_parts<'a>(
    line: &'a [u8],
    preserve_indent: bool,
    with_bullet: bool,
    eff_cp: u32,
) -> LineWrapParts<'a> {
    let (body, eol) = split_line_ending_bytes(line);
    if is_whitespace_only(body, 0, body.len(), eff_cp) {
        return LineWrapParts {
            ws_only: true,
            wrap_prefix: Vec::new(),
            target: body,
            wrap_suffix: eol.to_vec(),
            eol,
        };
    }
    let (indent, core0) = if preserve_indent {
        split_indent_bytes(body, eff_cp)
    } else {
        (&[][..], body)
    };
    let (bullet_pre, core) = if with_bullet {
        split_list_bullet_prefix(core0, preserve_indent, eff_cp)
    } else {
        (&[][..], core0)
    };
    let (lead_sp, after_lead) = split_indent_bytes(core, eff_cp);
    let (mid, trail_sp) = split_trailing_hspace_bytes(after_lead, eff_cp);
    let target = if !mid.is_empty() { mid } else { core };
    let mut wrap_prefix = Vec::with_capacity(indent.len() + bullet_pre.len() + lead_sp.len());
    wrap_prefix.extend_from_slice(indent);
    wrap_prefix.extend_from_slice(bullet_pre);
    if !mid.is_empty() {
        wrap_prefix.extend_from_slice(lead_sp);
    }
    let mut wrap_suffix = Vec::with_capacity(trail_sp.len() + eol.len());
    if !mid.is_empty() {
        wrap_suffix.extend_from_slice(trail_sp);
    }
    wrap_suffix.extend_from_slice(eol);

    LineWrapParts {
        ws_only: false,
        wrap_prefix,
        target,
        wrap_suffix,
        eol,
    }
}

fn transform_single_line_wrap(
    sel_bytes: &[u8],
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
    preserve_indent: bool,
    eff_cp: u32,
) -> Vec<u8> {
    let parts = extract_line_wrap_parts(sel_bytes, preserve_indent, false, eff_cp);
    if parts.ws_only {
        return if !parts.eol.is_empty() {
            sel_bytes.to_vec()
        } else {
            // Canonical empty pair without duplicating pure whitespace target bytes
            concat3(open_tok, b"", close_tok)
        };
    }
    if let Some(unw) = has_exact_or_bold_wrapped_style(parts.target, open_tok, close_tok, eff_cp) {
        return concat3(&parts.wrap_prefix, &unw, &parts.wrap_suffix);
    }
    if is_bracket {
        if let Some(rep_core) = replace_competing_bracket(parts.target, open_tok, close_tok, eff_cp, true) {
            return concat3(&parts.wrap_prefix, &rep_core, &parts.wrap_suffix);
        }
    }
    let is_bold_tok = open_tok == b"**" && close_tok == b"**";
    if is_bold_tok && is_stars_or_hspace_only(parts.target, eff_cp) {
        return sel_bytes.to_vec();
    }
    let clean_target = if is_bold_tok {
        strip_bold_markers_in_bytes(parts.target, eff_cp)
    } else {
        parts.target.to_vec()
    };
    concat5(&parts.wrap_prefix, open_tok, &clean_target, close_tok, &parts.wrap_suffix)
}

pub fn wrap_multiline_bytes(
    sel_bytes: &[u8],
    open_tok: &[u8],
    close_tok: &[u8],
    preserve_indent: bool,
    eff_cp: u32,
) -> Vec<u8> {
    let lines = split_lines_keep_ends(sel_bytes);
    if lines.is_empty() {
        return concat3(open_tok, b"", close_tok);
    }
    let is_bracket = is_bracket_pair(open_tok, close_tok);
    if lines.len() == 1 {
        return transform_single_line_wrap(lines[0], open_tok, close_tok, is_bracket, preserve_indent, eff_cp);
    }

    let parsed: Vec<LineWrapParts<'_>> = lines
        .iter()
        .map(|ln| extract_line_wrap_parts(ln, preserve_indent, true, eff_cp))
        .collect();
    let has_non_empty = parsed.iter().any(|p| !p.ws_only);
    let all_wrapped = has_non_empty
        && parsed
            .iter()
            .filter(|p| !p.ws_only)
            .all(|p| has_exact_or_bold_wrapped_style(p.target, open_tok, close_tok, eff_cp).is_some());

    let is_bold_tok = open_tok == b"**" && close_tok == b"**";
    let mut out = Vec::with_capacity(sel_bytes.len() + lines.len() * (open_tok.len() + close_tok.len()));

    for (ln, p) in lines.iter().zip(parsed.iter()) {
        if p.ws_only {
            out.extend_from_slice(ln);
            continue;
        }
        let unw_opt = has_exact_or_bold_wrapped_style(p.target, open_tok, close_tok, eff_cp);
        if all_wrapped {
            if let Some(unw) = unw_opt {
                out.extend_from_slice(&p.wrap_prefix);
                out.extend_from_slice(&unw);
                out.extend_from_slice(&p.wrap_suffix);
            } else {
                out.extend_from_slice(ln);
            }
            continue;
        }
        if unw_opt.is_some() {
            out.extend_from_slice(ln);
            continue;
        }
        if is_bracket {
            if let Some(rep_core) = replace_competing_bracket(p.target, open_tok, close_tok, eff_cp, false) {
                out.extend_from_slice(&p.wrap_prefix);
                out.extend_from_slice(&rep_core);
                out.extend_from_slice(&p.wrap_suffix);
                continue;
            }
        }
        if is_bold_tok && is_stars_or_hspace_only(p.target, eff_cp) {
            out.extend_from_slice(ln);
            continue;
        }
        let clean_target = if is_bold_tok {
            strip_bold_markers_in_bytes(p.target, eff_cp)
        } else {
            p.target.to_vec()
        };
        out.extend_from_slice(&p.wrap_prefix);
        out.extend_from_slice(open_tok);
        out.extend_from_slice(&clean_target);
        out.extend_from_slice(close_tok);
        out.extend_from_slice(&p.wrap_suffix);
    }
    out
}

#[inline]
fn is_word_boundary_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'[' | b']' | b'*')
}

fn is_emphasis_delimiter_touch(line_raw: &[u8], pos: usize, spans: &[Span]) -> bool {
    let Some(&ch) = line_raw.get(pos) else {
        return false;
    };
    if ch == b'*' {
        return true;
    }
    if matches!(ch, b'(' | b')' | b'[' | b']') {
        if line_raw.get(pos + 1) == Some(&ch) {
            return true;
        }
        if pos > 0 && line_raw.get(pos - 1) == Some(&ch) {
            return true;
        }
        for sp in spans {
            if (sp.o_start <= pos && pos < sp.o_end) || (sp.c_start <= pos && pos < sp.c_end) {
                return true;
            }
        }
    }
    false
}

pub fn find_word_around_caret(
    line_raw: &[u8],
    rel_caret: usize,
    eff_cp: u32,
    min_offset: usize,
    spans: &[Span],
) -> Option<(usize, usize)> {
    let n = line_raw.len();
    if rel_caret <= min_offset || rel_caret > n || min_offset >= n {
        return None;
    }
    let mut tokens: Vec<(usize, usize, bool)> = Vec::new();
    let mut pos = min_offset;
    let mut caret_tok_idx: Option<usize> = None;

    while pos < n {
        let hs = hspace_len_at(line_raw, pos, n, eff_cp);
        let (clen, is_delim) = if hs > 0 {
            (hs, true)
        } else {
            let cl = char_len_at(line_raw, pos, n, eff_cp).max(1);
            let id = cl == 1 && is_word_boundary_byte(line_raw[pos]);
            (cl, id)
        };
        let t_end = (pos + clen).min(n);
        if pos < rel_caret && rel_caret < t_end {
            caret_tok_idx = Some(tokens.len());
        }
        tokens.push((pos, t_end, is_delim));
        pos = t_end;
    }
    if tokens.is_empty() {
        return None;
    }

    let seed_idx = if let Some(cidx) = caret_tok_idx {
        if tokens[cidx].2 {
            return None;
        }
        cidx
    } else {
        let mut prev_idx = None;
        let mut next_idx = None;
        for (idx, &(ts, te, _)) in tokens.iter().enumerate() {
            if te == rel_caret {
                prev_idx = Some(idx);
            }
            if ts == rel_caret {
                next_idx = Some(idx);
            }
        }
        let pidx = prev_idx?;
        if tokens[pidx].2 {
            return None;
        }
        if let Some(nidx) = next_idx {
            let (ns, ne, _) = tokens[nidx];
            if ne - ns == 1 && is_emphasis_delimiter_touch(line_raw, ns, spans) {
                return None;
            }
        }
        pidx
    };

    let mut left_idx = seed_idx;
    let mut right_idx = seed_idx;
    while left_idx > 0 && !tokens[left_idx - 1].2 {
        left_idx -= 1;
    }
    while right_idx + 1 < tokens.len() && !tokens[right_idx + 1].2 {
        right_idx += 1;
    }
    let (w_start, w_end) = (tokens[left_idx].0, tokens[right_idx].1);
    if w_end > w_start {
        Some((w_start, w_end))
    } else {
        None
    }
}

#[inline]
fn is_triple_inner_ambiguous_pair(open_tok: &[u8], prev_b: Option<u8>, next_b: Option<u8>) -> bool {
    if open_tok == b"(( " {
        prev_b == Some(b'(') && next_b == Some(b')')
    } else if open_tok == b"[[ " {
        prev_b == Some(b'[') && next_b == Some(b']')
    } else {
        false
    }
}

fn try_swap_outer_bracket_around_empty_bold(
    ed: &mut impl EditorOps,
    line_raw: &[u8],
    l_start: usize,
    b_start: usize,
    b_end: usize,
    open_tok: &[u8],
    close_tok: &[u8],
) -> bool {
    for &(bo, bc, _) in &BRACKET_STYLES {
        let (bol, bcl) = (bo.len(), bc.len());
        if b_start < bol || b_end + bcl > line_raw.len() {
            continue;
        }
        if &line_raw[b_start - bol..b_start] != bo || &line_raw[b_end..b_end + bcl] != bc {
            continue;
        }
        let out_s = l_start + b_start - bol;
        let out_e = l_start + b_end + bcl;
        if bo == open_tok && bc == close_tok {
            ed.replace_target(out_s, out_e, b"****");
            ed.set_sel(out_s + 2, out_s + 2);
        } else {
            let rep = concat3(open_tok, b"****", close_tok);
            ed.replace_target(out_s, out_e, &rep);
            let caret = out_s + open_tok.len() + 2;
            ed.set_sel(caret, caret);
        }
        return true;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn try_toggle_empty_delimiter_pair(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    line_raw: &[u8],
    l_start: usize,
    rel_caret: usize,
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
) -> bool {
    const EMPTY_SPECS: [(&[u8], &[u8], &[u8], &[u8]); 13] = [
        (b"((( ", b" )))", b"((( ", b" )))"),
        (b"[[[ ", b" ]]]", b"[[[ ", b" ]]]"),
        (b"((( ", b")))", b"((( ", b" )))"),
        (b"(((", b" )))", b"((( ", b" )))"),
        (b"[[[ ", b"]]]", b"[[[ ", b" ]]]"),
        (b"[[[", b" ]]]", b"[[[ ", b" ]]]"),
        (b"(( ", b" ))", b"(( ", b" ))"),
        (b"[[ ", b" ]]", b"[[ ", b" ]]"),
        (b"(( ", b"))", b"(( ", b" ))"),
        (b"((", b" ))", b"(( ", b" ))"),
        (b"[[ ", b"]]", b"[[ ", b" ]]"),
        (b"[[", b" ]]", b"[[ ", b" ]]"),
        (b"**", b"**", b"**", b"**"),
    ];

    for (eo, ec, canon_o, canon_c) in EMPTY_SPECS {
        let (eol_b, ecl_b) = (eo.len(), ec.len());
        if rel_caret < eol_b || rel_caret + ecl_b > line_raw.len() {
            continue;
        }
        if is_dbcs_trail_in_slice(line_raw, rel_caret - eol_b, eff_cp)
            || &line_raw[rel_caret - eol_b..rel_caret] != eo
            || &line_raw[rel_caret..rel_caret + ecl_b] != ec
        {
            continue;
        }
        let pair_start = l_start + rel_caret - eol_b;
        let pair_end = l_start + rel_caret + ecl_b;
        if canon_o == open_tok && canon_c == close_tok {
            ed.replace_target(pair_start, pair_end, b"");
            ed.set_sel(pair_start, pair_start);
        } else if is_bracket && canon_o != b"**" {
            let rep = concat3(open_tok, b"", close_tok);
            ed.replace_target(pair_start, pair_end, &rep);
            let c = pair_start + open_tok.len();
            ed.set_sel(c, c);
        } else if !is_bracket && canon_o != b"**" {
            let rep = concat5(canon_o, open_tok, b"", close_tok, canon_c);
            ed.replace_target(pair_start, pair_end, &rep);
            let c = pair_start + canon_o.len() + open_tok.len();
            ed.set_sel(c, c);
        } else {
            if try_swap_outer_bracket_around_empty_bold(
                ed,
                line_raw,
                l_start,
                rel_caret - eol_b,
                rel_caret + ecl_b,
                open_tok,
                close_tok,
            ) {
                return true;
            }
            let rep = concat5(open_tok, canon_o, b"", canon_c, close_tok);
            ed.replace_target(pair_start, pair_end, &rep);
            let c = pair_start + open_tok.len() + eol_b;
            ed.set_sel(c, c);
        }
        return true;
    }
    false
}

fn collect_enclosing_spans_at_caret(line_raw: &[u8], spans: &[Span], rel_caret: usize) -> Vec<Span> {
    let mut enclosing = Vec::new();
    let n = line_raw.len();
    for &sp in spans {
        let mut e_ce = sp.c_end;
        if sp.flag == FLAG_BOLD {
            while e_ce < n && line_raw[e_ce] == b'*' {
                e_ce += 1;
            }
        }
        if sp.o_start < rel_caret && rel_caret <= e_ce {
            enclosing.push(sp);
        }
    }
    enclosing.sort_by_key(|sp| sp.c_end - sp.o_start);
    enclosing
}

fn try_toggle_enclosing_bold_at_caret(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    line_raw: &[u8],
    l_start: usize,
    rel_caret: usize,
    enclosing: &[Span],
) -> bool {
    let bold_sp = enclosing.iter().find(|sp| sp.flag == FLAG_BOLD).copied();
    let outer_br_sp = enclosing
        .iter()
        .find(|sp| (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0)
        .copied();

    if let Some(sp) = bold_sp {
        let inner_b = &line_raw[sp.o_end..sp.c_start];
        let delta_b = (inner_b.len() as isize) - ((sp.c_end - sp.o_start) as isize);
        ed.replace_target(l_start + sp.o_start, l_start + sp.c_end, inner_b);
        let new_pos = if let Some(obr) = outer_br_sp {
            if rel_caret >= obr.c_start {
                ((l_start + obr.c_end) as isize + delta_b).max(0) as usize
            } else {
                l_start + sp.o_start + inner_b.len() + rel_caret.saturating_sub(sp.c_end)
            }
        } else {
            l_start + sp.o_start + inner_b.len() + rel_caret.saturating_sub(sp.c_end)
        };
        ed.set_sel(new_pos, new_pos);
        return true;
    }

    let sp = enclosing[0];
    let raw_inner = &line_raw[sp.o_end..sp.c_start];
    if is_stars_or_hspace_only(raw_inner, eff_cp) {
        let outer_wrapped = concat3(b"**", &line_raw[sp.o_start..sp.c_end], b"**");
        ed.replace_target(l_start + sp.o_start, l_start + sp.c_end, &outer_wrapped);
        let new_end = l_start + sp.o_start + outer_wrapped.len();
        ed.set_sel(new_end, new_end);
        return true;
    }

    let inner_sps = parse_segment(raw_inner, 0, raw_inner.len(), eff_cp);
    let full_bold = inner_sps
        .iter()
        .find(|isp| isp.flag == FLAG_BOLD && isp.o_start == 0 && isp.c_end == raw_inner.len());
    let target_b = if let Some(fb) = full_bold {
        raw_inner[fb.o_end..fb.c_start].to_vec()
    } else {
        let stripped = strip_bold_markers_in_bytes(raw_inner, eff_cp);
        concat3(b"**", &stripped, b"**")
    };
    let delta_b = (target_b.len() as isize) - ((sp.c_start - sp.o_end) as isize);
    ed.replace_target(l_start + sp.o_end, l_start + sp.c_start, &target_b);
    let new_outer_end = ((l_start + sp.c_end) as isize + delta_b).max(0) as usize;
    ed.set_sel(new_outer_end, new_outer_end);
    true
}

fn try_toggle_enclosing_bracket_at_caret(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    line_raw: &[u8],
    l_start: usize,
    enclosing: &[Span],
    open_tok: &[u8],
    close_tok: &[u8],
) -> bool {
    if let Some(&sp) = enclosing.iter().find(|sp| (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0) {
        let inner_b = &line_raw[sp.o_end..sp.c_start];
        let cur_pair = flag_to_tokens(sp.flag);
        if cur_pair == Some((open_tok, close_tok)) {
            ed.replace_target(l_start + sp.o_start, l_start + sp.c_end, inner_b);
            let new_end = l_start + sp.o_start + inner_b.len();
            ed.set_sel(new_end, new_end);
        } else {
            let rep = concat3(open_tok, inner_b, close_tok);
            ed.replace_target(l_start + sp.o_start, l_start + sp.c_end, &rep);
            let new_end = l_start + sp.o_start + rep.len();
            ed.set_sel(new_end, new_end);
        }
        return true;
    }

    let Some(&sp) = enclosing.iter().find(|sp| sp.flag == FLAG_BOLD) else {
        return false;
    };
    let raw_inner = &line_raw[sp.o_end..sp.c_start];
    let inner_sps = parse_segment(raw_inner, 0, raw_inner.len(), eff_cp);
    if let Some(fb) = inner_sps
        .iter()
        .find(|isp| (isp.flag & (FLAG_BLUE | FLAG_RED)) != 0 && isp.o_start == 0 && isp.c_end == raw_inner.len())
    {
        let br_inner = &raw_inner[fb.o_end..fb.c_start];
        let target_b = if flag_to_tokens(fb.flag) == Some((open_tok, close_tok)) {
            br_inner.to_vec()
        } else {
            concat3(open_tok, br_inner, close_tok)
        };
        let delta_b = (target_b.len() as isize) - ((sp.c_start - sp.o_end) as isize);
        ed.replace_target(l_start + sp.o_end, l_start + sp.c_start, &target_b);
        let new_outer_end = ((l_start + sp.c_end) as isize + delta_b).max(0) as usize;
        ed.set_sel(new_outer_end, new_outer_end);
        return true;
    }

    let rep = concat3(open_tok, &line_raw[sp.o_start..sp.c_end], close_tok);
    ed.replace_target(l_start + sp.o_start, l_start + sp.c_end, &rep);
    let new_end = l_start + sp.o_start + rep.len();
    ed.set_sel(new_end, new_end);
    true
}

fn handle_empty_caret_action(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    caret_pos: usize,
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
    auto_word_expand: bool,
) {
    let line_no = ed.line_from_position(caret_pos);
    let l_start = ed.position_from_line(line_no);
    let l_end = ed.line_end_position(line_no);
    let mut adj_caret = caret_pos;

    if l_end > l_start {
        let line_raw = ed.get_range_vec(l_start, l_end);
        let bom_len = if l_start == 0 && line_raw.starts_with(&UTF8_BOM) { 3 } else { 0 };
        if l_start == 0 && adj_caret < bom_len {
            adj_caret = bom_len;
        }
        let rel_caret = snap_offset_to_char_boundary(&line_raw, bom_len, line_raw.len(), adj_caret - l_start, eff_cp, true);
        adj_caret = l_start + rel_caret;

        if try_toggle_empty_delimiter_pair(ed, eff_cp, &line_raw, l_start, rel_caret, open_tok, close_tok, is_bracket) {
            return;
        }
        let spans = parse_segment(&line_raw, bom_len, line_raw.len(), eff_cp);
        let enclosing = collect_enclosing_spans_at_caret(&line_raw, &spans, rel_caret);
        if !enclosing.is_empty() {
            let toggled = if is_bracket {
                try_toggle_enclosing_bracket_at_caret(ed, eff_cp, &line_raw, l_start, &enclosing, open_tok, close_tok)
            } else {
                try_toggle_enclosing_bold_at_caret(ed, eff_cp, &line_raw, l_start, rel_caret, &enclosing)
            };
            if toggled {
                return;
            }
        }
        if auto_word_expand {
            if let Some((ws_rel, we_rel)) = find_word_around_caret(&line_raw, rel_caret, eff_cp, bom_len, &spans) {
                let need_pad_l = ws_rel > 0
                    && matches!(open_tok.first(), Some(b'(' | b'['))
                    && !is_dbcs_trail_in_slice(&line_raw, ws_rel - 1, eff_cp)
                    && Some(&line_raw[ws_rel - 1]) == open_tok.first();
                let need_pad_r = we_rel < line_raw.len()
                    && matches!(close_tok.last(), Some(b')' | b']'))
                    && Some(&line_raw[we_rel]) == close_tok.last();
                let pad_l: &[u8] = if need_pad_l { b" " } else { b"" };
                let pad_r: &[u8] = if need_pad_r { b" " } else { b"" };
                let core_b = concat5(pad_l, open_tok, &line_raw[ws_rel..we_rel], close_tok, b"");
                let rep_b = concat3(&core_b, pad_r, b"");
                ed.replace_target(l_start + ws_rel, l_start + we_rel, &rep_b);
                let new_end = l_start + ws_rel + core_b.len();
                ed.set_sel(new_end, new_end);
                return;
            }
        }
    }

    if !is_bracket {
        let doc_l = ed.doc_len();
        let left_star = adj_caret > 0 && ed.get_range_vec(adj_caret - 1, adj_caret) == b"*";
        let right_star = adj_caret < doc_l && ed.get_range_vec(adj_caret, adj_caret + 1) == b"*";
        if left_star || right_star {
            return;
        }
    }

    let pair = concat3(open_tok, b"", close_tok);
    ed.insert_text(adj_caret, &pair);
    let c = adj_caret + open_tok.len();
    ed.set_sel(c, c);
}

fn snap_split_delimiter_bounds(l_spans: &[Span], mut rel_s: usize, mut rel_e: usize) -> (usize, usize) {
    let mut changed = true;
    while changed {
        changed = false;
        for &sp in l_spans {
            let cuts_open = sp.o_start <= rel_s && rel_s < sp.o_end;
            let cuts_close = sp.c_start < rel_e && rel_e <= sp.c_end;
            let within_span = sp.o_start <= rel_s && rel_e <= sp.c_end;
            if within_span && (cuts_open || cuts_close) {
                if (rel_s, rel_e) != (sp.o_start, sp.c_end) {
                    rel_s = sp.o_start;
                    rel_e = sp.c_end;
                    changed = true;
                }
            } else if sp.o_start < rel_s && rel_s < sp.o_end {
                rel_s = sp.o_start;
                changed = true;
            } else if sp.c_start < rel_e && rel_e < sp.c_end {
                rel_e = sp.c_end;
                changed = true;
            }
        }
    }
    (rel_s, rel_e)
}

fn find_single_line_target_spans(
    line_raw: &[u8],
    l_spans: &[Span],
    bold_spans: &[Span],
    rel_s: usize,
    rel_e: usize,
    is_bracket: bool,
    eff_cp: u32,
) -> Vec<Span> {
    let mut hits = Vec::new();
    for &sp in l_spans {
        let is_rel_cat = if is_bracket {
            (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0
        } else {
            sp.flag == FLAG_BOLD
        };
        if !is_rel_cat {
            continue;
        }
        let mut ext_os = sp.o_start;
        let mut ext_ce = sp.c_end;
        let (pad_o, pad_c) = if (sp.flag & FLAG_BLUE) != 0 {
            (b'(', b')')
        } else if (sp.flag & FLAG_RED) != 0 {
            (b'[', b']')
        } else {
            (b'*', b'*')
        };
        while ext_os > 0 && !is_dbcs_trail_in_slice(line_raw, ext_os - 1, eff_cp) && line_raw[ext_os - 1] == pad_o {
            ext_os -= 1;
        }
        while ext_ce < line_raw.len() && line_raw[ext_ce] == pad_c {
            ext_ce += 1;
        }

        let (core_s, core_e) = trim_hspace_bounds(line_raw, sp.o_end, sp.c_start, eff_cp);
        let (mut inner_core_s, mut inner_core_e) = (core_s, core_e);
        if is_bracket {
            for bsp in bold_spans {
                if bsp.o_start == core_s && bsp.c_end == core_e {
                    (inner_core_s, inner_core_e) = trim_hspace_bounds(line_raw, bsp.o_end, bsp.c_start, eff_cp);
                    break;
                }
            }
        }
        if ext_os <= rel_s && rel_e <= ext_ce && rel_s <= inner_core_s && rel_e >= inner_core_e {
            hits.push(sp);
        }
    }
    hits
}

fn expand_crossed_single_line_bounds(
    line_raw: &[u8],
    l_spans: &[Span],
    mut rel_s: usize,
    mut rel_e: usize,
    eff_cp: u32,
) -> (usize, usize, Vec<Span>) {
    let mut crossed = Vec::new();
    let mut changed = true;
    while changed {
        changed = false;
        for &sp in l_spans {
            let (sp_core_s, sp_core_e) = trim_hspace_bounds(line_raw, sp.o_end, sp.c_start, eff_cp);
            let cuts_from_right = rel_e > sp.c_end && sp.o_start < rel_s && rel_s < sp.c_end;
            let hits_left = (sp.o_start < rel_s && rel_s <= sp_core_s) || sp.o_end == rel_s || cuts_from_right;
            if hits_left && sp.c_end <= rel_e && sp.o_start < rel_s {
                rel_s = sp.o_start;
                changed = true;
                if (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0 && !crossed.contains(&sp) {
                    crossed.push(sp);
                }
            }
            let cuts_from_left = rel_s < sp.o_start && sp.o_start < rel_e && rel_e < sp.c_end;
            let hits_right = (sp_core_e <= rel_e && rel_e < sp.c_end) || sp.c_start == rel_e || cuts_from_left;
            if hits_right && sp.o_start >= rel_s && sp.c_end > rel_e {
                rel_e = sp.c_end;
                changed = true;
                if (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0 && !crossed.contains(&sp) {
                    crossed.push(sp);
                }
            }
        }
    }
    (rel_s, rel_e, crossed)
}

fn match_outer_delimiter_around(
    ed: &mut impl EditorOps,
    doc_len: usize,
    s_pos: usize,
    e_pos: usize,
    eff_cp: u32,
) -> Option<(&'static [u8], &'static [u8])> {
    for &(o_tok, c_tok, _) in &BRACKET_STYLES {
        let (ol, cl) = (o_tok.len(), c_tok.len());
        if s_pos >= ol && e_pos + cl <= doc_len {
            if ed.get_range_vec(s_pos - ol, s_pos) == o_tok && ed.get_range_vec(e_pos, e_pos + cl) == c_tok {
                let prev_b = if s_pos > ol {
                    ed.get_range_vec(s_pos - ol - 1, s_pos - ol).first().copied()
                } else {
                    None
                };
                let next_b = if e_pos + cl < doc_len {
                    ed.get_range_vec(e_pos + cl, e_pos + cl + 1).first().copied()
                } else {
                    None
                };
                if is_triple_inner_ambiguous_pair(o_tok, prev_b, next_b) {
                    continue;
                }
                let full_slice = ed.get_range_vec(s_pos - ol, e_pos + cl);
                if unwrap_exact_bytes(&full_slice, o_tok, c_tok, eff_cp).is_some() {
                    return Some((o_tok, c_tok));
                }
            }
        }
    }
    None
}

fn try_unwrap_adjacent_bold(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    doc_len: usize,
    sel_s: usize,
    sel_e: usize,
    body: &[u8],
    eol: &[u8],
) -> bool {
    let body_end_pos = sel_s + body.len();
    if eol.is_empty() && sel_s >= 2 && body_end_pos + 2 <= doc_len {
        if ed.get_range_vec(sel_s - 2, sel_s) == b"**" && ed.get_range_vec(body_end_pos, body_end_pos + 2) == b"**" {
            let cand = ed.get_range_vec(sel_s - 2, body_end_pos + 2);
            if unwrap_exact_bytes(&cand, b"**", b"**", eff_cp).is_some() {
                ed.replace_target(sel_s - 2, body_end_pos + 2, body);
                let np = sel_s - 2 + body.len();
                ed.set_sel(np, np);
                return true;
            }
        }
    }
    if body.ends_with(b"**") && body.len() > 2 && sel_s >= 2 && ed.get_range_vec(sel_s - 2, sel_s) == b"**" {
        let pure_inner = &body[..body.len() - 2];
        if !is_whitespace_only(pure_inner, 0, pure_inner.len(), eff_cp) {
            let cand = ed.get_range_vec(sel_s - 2, body_end_pos);
            if unwrap_exact_bytes(&cand, b"**", b"**", eff_cp).is_some() {
                let rep = concat3(pure_inner, eol, b"");
                ed.replace_target(sel_s - 2, sel_e, &rep);
                let np = sel_s - 2 + pure_inner.len();
                ed.set_sel(np, np);
                return true;
            }
        }
    }
    if eol.is_empty()
        && body.starts_with(b"**")
        && body.len() > 2
        && body_end_pos + 2 <= doc_len
        && ed.get_range_vec(body_end_pos, body_end_pos + 2) == b"**"
    {
        let pure_inner = &body[2..];
        if !is_whitespace_only(pure_inner, 0, pure_inner.len(), eff_cp) {
            let cand = ed.get_range_vec(sel_s, body_end_pos + 2);
            if unwrap_exact_bytes(&cand, b"**", b"**", eff_cp).is_some() {
                ed.replace_target(sel_s, body_end_pos + 2, pure_inner);
                let np = sel_s + pure_inner.len();
                ed.set_sel(np, np);
                return true;
            }
        }
    }
    false
}

fn try_unwrap_adjacent_bracket(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    doc_len: usize,
    sel_s: usize,
    sel_e: usize,
    body: &[u8],
    eol: &[u8],
    open_tok: &[u8],
    close_tok: &[u8],
) -> bool {
    let body_end_pos = sel_s + body.len();
    if eol.is_empty() {
        if let Some((old_o, old_c)) = match_outer_delimiter_around(ed, doc_len, sel_s, body_end_pos, eff_cp) {
            if (old_o, old_c) == (open_tok, close_tok) {
                ed.replace_target(sel_s - old_o.len(), body_end_pos + old_c.len(), body);
                let np = sel_s - old_o.len() + body.len();
                ed.set_sel(np, np);
            } else {
                let rep = concat3(open_tok, body, close_tok);
                ed.replace_target(sel_s - old_o.len(), body_end_pos + old_c.len(), &rep);
                let np = sel_s - old_o.len() + rep.len();
                ed.set_sel(np, np);
            }
            return true;
        }
    }

    for &(o2, c2, _) in &BRACKET_STYLES {
        if body.ends_with(c2)
            && body.len() > c2.len()
            && sel_s >= o2.len()
            && is_dbcs_char_boundary_in_ed(ed, sel_s - o2.len(), eff_cp)
        {
            let prev_b = if sel_s > o2.len() {
                unmasked_byte_at_ed(ed, sel_s - o2.len() - 1, eff_cp)
            } else {
                None
            };
            let next_b = if body_end_pos < doc_len {
                ed.get_range_vec(body_end_pos, body_end_pos + 1).first().copied()
            } else {
                None
            };
            if ed.get_range_vec(sel_s - o2.len(), sel_s) == o2
                && !is_triple_inner_ambiguous_pair(o2, prev_b, next_b)
            {
                let pure_inner = &body[..body.len() - c2.len()];
                let cand = ed.get_range_vec(sel_s - o2.len(), body_end_pos);
                if !is_whitespace_only(pure_inner, 0, pure_inner.len(), eff_cp)
                    && unwrap_exact_bytes(&cand, o2, c2, eff_cp).is_some()
                {
                    let rep_core = if (o2, c2) == (open_tok, close_tok) {
                        pure_inner.to_vec()
                    } else {
                        concat3(open_tok, pure_inner, close_tok)
                    };
                    let rep_full = concat3(&rep_core, eol, b"");
                    ed.replace_target(sel_s - o2.len(), sel_e, &rep_full);
                    let np = sel_s - o2.len() + rep_core.len();
                    ed.set_sel(np, np);
                    return true;
                }
            }
        }
        if eol.is_empty() && body.starts_with(o2) && body.len() > o2.len() && body_end_pos + c2.len() <= doc_len {
            let prev_b = if sel_s > 0 {
                unmasked_byte_at_ed(ed, sel_s - 1, eff_cp)
            } else {
                None
            };
            let next_b = if body_end_pos + c2.len() < doc_len {
                ed.get_range_vec(body_end_pos + c2.len(), body_end_pos + c2.len() + 1)
                    .first()
                    .copied()
            } else {
                None
            };
            if ed.get_range_vec(body_end_pos, body_end_pos + c2.len()) == c2
                && !is_triple_inner_ambiguous_pair(o2, prev_b, next_b)
            {
                let pure_inner = &body[o2.len()..];
                let cand = ed.get_range_vec(sel_s, body_end_pos + c2.len());
                if !is_whitespace_only(pure_inner, 0, pure_inner.len(), eff_cp)
                    && unwrap_exact_bytes(&cand, o2, c2, eff_cp).is_some()
                {
                    let rep_core = if (o2, c2) == (open_tok, close_tok) {
                        pure_inner.to_vec()
                    } else {
                        concat3(open_tok, pure_inner, close_tok)
                    };
                    ed.replace_target(sel_s, body_end_pos + c2.len(), &rep_core);
                    let np = sel_s + rep_core.len();
                    ed.set_sel(np, np);
                    return true;
                }
            }
        }
    }
    false
}

fn execute_single_line_selection_wrap(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    doc_len: usize,
    mut sel_bytes: Vec<u8>,
    mut sel_s: usize,
    mut sel_e: usize,
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
) {
    let (body0, eol0) = split_line_ending_bytes(&sel_bytes);
    if is_whitespace_only(body0, 0, body0.len(), eff_cp) {
        return;
    }
    let mut body_end_pos = sel_s + body0.len();

    let line_no = ed.line_from_position(sel_s);
    let l_start = ed.position_from_line(line_no);
    let l_end = ed.line_end_position(line_no);

    if l_start <= sel_s && body_end_pos <= l_end && l_end > l_start {
        let line_raw = ed.get_range_vec(l_start, l_end);
        let orig_rel_s = snap_offset_to_char_boundary(&line_raw, 0, line_raw.len(), sel_s - l_start, eff_cp, true);
        let orig_rel_e = snap_offset_to_char_boundary(&line_raw, orig_rel_s, line_raw.len(), body_end_pos - l_start, eff_cp, false);
        let l_spans = parse_segment(&line_raw, 0, line_raw.len(), eff_cp);
        let (rel_s, rel_e) = snap_split_delimiter_bounds(&l_spans, orig_rel_s, orig_rel_e);
        let bold_spans: Vec<Span> = l_spans.iter().copied().filter(|sp| sp.flag == FLAG_BOLD).collect();
        let mut hit_spans = find_single_line_target_spans(&line_raw, &l_spans, &bold_spans, rel_s, rel_e, is_bracket, eff_cp);

        if !hit_spans.is_empty() {
            hit_spans.sort_by_key(|sp| sp.c_end - sp.o_start);
            let hit = hit_spans[0];
            let inner = &line_raw[hit.o_end..hit.c_start];
            let cur_pair = flag_to_tokens(hit.flag);
            let (mut rep_os, mut rep_ce) = (hit.o_start, hit.c_end);
            if is_bracket && cur_pair != Some((open_tok, close_tok)) {
                let absorb = if open_tok == b"((( " && hit.flag == FLAG_BLUE {
                    Some((b'(', b')'))
                } else if open_tok == b"[[[ " && hit.flag == FLAG_RED {
                    Some((b'[', b']'))
                } else {
                    None
                };
                if let Some((ao, ac)) = absorb {
                    if rep_os > 0 && !is_dbcs_trail_in_slice(&line_raw, rep_os - 1, eff_cp) && line_raw[rep_os - 1] == ao {
                        rep_os -= 1;
                    }
                    if rep_ce < line_raw.len() && line_raw[rep_ce] == ac {
                        rep_ce += 1;
                    }
                }
            }
            let suffix_after_ce = if orig_rel_e > rep_ce {
                &line_raw[rep_ce..orig_rel_e]
            } else {
                &[][..]
            };
            let rep_end = if !eol0.is_empty() {
                sel_e
            } else {
                l_start + rep_ce.max(orig_rel_e)
            };
            let rep_core = if cur_pair == Some((open_tok, close_tok)) {
                inner.to_vec()
            } else {
                concat3(open_tok, inner, close_tok)
            };
            let full_rep = concat3(&rep_core, suffix_after_ce, eol0);
            ed.replace_target(l_start + rep_os, rep_end, &full_rep);
            let np = l_start + rep_os + rep_core.len();
            ed.set_sel(np, np);
            return;
        }

        let (exp_s, exp_e, crossed_brackets) =
            expand_crossed_single_line_bounds(&line_raw, &l_spans, rel_s, rel_e, eff_cp);
        if is_bracket && crossed_brackets.len() == 1 {
            let br_in_range: Vec<Span> = l_spans
                .iter()
                .copied()
                .filter(|sp| (sp.flag & (FLAG_BLUE | FLAG_RED)) != 0 && sp.o_start >= exp_s && sp.c_end <= exp_e)
                .collect();
            if br_in_range.len() == 1 && (exp_s < br_in_range[0].o_start || exp_e > br_in_range[0].c_end) {
                let flat_raw = strip_bracket_markers_in_bytes(&line_raw[exp_s..exp_e], eff_cp);
                let flat_with_eol = concat3(&flat_raw, eol0, b"");
                let rep_bytes = wrap_multiline_bytes(&flat_with_eol, open_tok, close_tok, true, eff_cp);
                let new_sel_e = if !eol0.is_empty() { sel_e } else { l_start + exp_e };
                ed.replace_target(l_start + exp_s, new_sel_e, &rep_bytes);
                let (rep_body, _) = split_line_ending_bytes(&rep_bytes);
                let (mut rep_caret_part, _) = split_trailing_hspace_bytes(rep_body, eff_cp);
                if !rep_caret_part.ends_with(close_tok) {
                    rep_caret_part = rep_body;
                }
                let np = l_start + exp_s + rep_caret_part.len();
                ed.set_sel(np, np);
                return;
            }
        }

        if l_start + exp_s != sel_s || l_start + exp_e != body_end_pos {
            let new_sel_e = if !eol0.is_empty() { sel_e } else { l_start + exp_e };
            sel_s = l_start + exp_s;
            sel_e = new_sel_e;
            ed.set_sel(sel_s, sel_e);
            sel_bytes = ed.get_range_vec(sel_s, sel_e);
            let (b_new, _) = split_line_ending_bytes(&sel_bytes);
            body_end_pos = sel_s + b_new.len();
        }
    }

    let (cur_body, cur_eol) = split_line_ending_bytes(&sel_bytes);
    let handled_adj = if is_bracket {
        try_unwrap_adjacent_bracket(ed, eff_cp, doc_len, sel_s, sel_e, cur_body, cur_eol, open_tok, close_tok)
    } else {
        try_unwrap_adjacent_bold(ed, eff_cp, doc_len, sel_s, sel_e, cur_body, cur_eol)
    };
    if handled_adj {
        return;
    }

    let replaced = wrap_multiline_bytes(&sel_bytes, open_tok, close_tok, true, eff_cp);
    let (rep_body, rep_eol) = split_line_ending_bytes(&replaced);
    let (trimmed_body, trail_ws) = split_trailing_hspace_bytes(rep_body, eff_cp);

    let (final_rep, caret_len) = if !is_bracket {
        let cp_len = if trimmed_body.ends_with(close_tok) {
            trimmed_body.len()
        } else {
            rep_body.len()
        };
        (replaced, cp_len)
    } else {
        let o_ch = open_tok[0];
        let c_ch = close_tok[close_tok.len() - 1];
        let pad_l: &[u8] = if sel_s > 0
            && rep_body.first() == Some(&o_ch)
            && unmasked_byte_at_ed(ed, sel_s - 1, eff_cp) == Some(o_ch)
        {
            b" "
        } else {
            b""
        };
        let pad_r: &[u8] = if trail_ws.is_empty()
            && body_end_pos < doc_len
            && trimmed_body.last() == Some(&c_ch)
            && ed.get_range_vec(body_end_pos, body_end_pos + 1).first() == Some(&c_ch)
        {
            b" "
        } else {
            b""
        };
        let core_with_l = concat3(pad_l, trimmed_body, b"");
        let full = concat5(&core_with_l, trail_ws, pad_r, rep_eol, b"");
        let cp_len = if trimmed_body.ends_with(close_tok) {
            core_with_l.len()
        } else {
            pad_l.len() + rep_body.len()
        };
        (full, cp_len)
    };

    ed.replace_target(sel_s, sel_e, &final_rep);
    let np = sel_s + caret_len;
    ed.set_sel(np, np);
}

fn try_multiline_allow_span_action(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    doc_len: usize,
    sel: &[u8],
    sel_s: usize,
    sel_e: usize,
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
) -> bool {
    let mut cand_pairs: Vec<(&[u8], &[u8])> = vec![(open_tok, close_tok)];
    if is_bracket {
        for &(o2, c2, _) in &BRACKET_STYLES {
            if (o2, c2) != (open_tok, close_tok) {
                cand_pairs.push((o2, c2));
            }
        }
    }

    for (co, cc) in cand_pairs {
        if let Some(unw) = unwrap_exact_bytes(sel, co, cc, eff_cp) {
            let rep = if (co, cc) == (open_tok, close_tok) {
                unw
            } else {
                concat3(open_tok, &unw, close_tok)
            };
            ed.replace_target(sel_s, sel_e, &rep);
            let np = sel_s + rep.len();
            ed.set_sel(np, np);
            return true;
        }
        let (col, ccl) = (co.len(), cc.len());
        if sel_s >= col
            && sel_e + ccl <= doc_len
            && is_dbcs_char_boundary_in_ed(ed, sel_s - col, eff_cp)
            && ed.get_range_vec(sel_s - col, sel_s) == co
            && ed.get_range_vec(sel_e, sel_e + ccl) == cc
        {
            let full_cand = concat3(co, sel, cc);
            if unwrap_exact_bytes(&full_cand, co, cc, eff_cp).is_some() {
                let rep = if (co, cc) == (open_tok, close_tok) {
                    sel.to_vec()
                } else {
                    concat3(open_tok, sel, close_tok)
                };
                ed.replace_target(sel_s - col, sel_e + ccl, &rep);
                let np = sel_s - col + rep.len();
                ed.set_sel(np, np);
                return true;
            }
        }
    }
    false
}

fn expand_multiline_hidden_delimiters(
    ed: &mut impl EditorOps,
    eff_cp: u32,
    doc_len: usize,
    sel: Vec<u8>,
    sel_s: usize,
    sel_e: usize,
    open_tok: &[u8],
    close_tok: &[u8],
    is_bracket: bool,
) -> (Vec<u8>, usize, usize) {
    let lines = split_lines_keep_ends(&sel);
    if lines.is_empty() {
        return (sel, sel_s, sel_e);
    }
    let (first_body, _) = split_line_ending_bytes(lines[0]);
    let (last_body, last_eol) = split_line_ending_bytes(lines[lines.len() - 1]);
    let last_body_end = sel_e - last_eol.len();
    let (_, last_core) = split_indent_bytes(last_body, eff_cp);

    let mut cand_pairs: Vec<(&[u8], &[u8])> = vec![(open_tok, close_tok)];
    if is_bracket {
        for &(o2, c2, _) in &BRACKET_STYLES {
            if (o2, c2) != (open_tok, close_tok) {
                cand_pairs.push((o2, c2));
            }
        }
    }

    let matches_style = |slice: &[u8], co: &[u8], cc: &[u8]| -> bool {
        if is_bracket {
            has_exact_or_bold_wrapped_style(slice, co, cc, eff_cp).is_some()
        } else {
            unwrap_exact_bytes(slice, co, cc, eff_cp).is_some()
        }
    };

    let mut expand_left = 0usize;
    'left: for &(co, cc) in &cand_pairs {
        let prefixes: Vec<Vec<u8>> = if is_bracket {
            vec![co.to_vec(), concat3(b"**", co, b"")]
        } else {
            vec![co.to_vec()]
        };
        for pre_o in prefixes {
            for po_len in (1..=pre_o.len()).rev() {
                let rem_o = &pre_o[..po_len];
                if sel_s >= po_len
                    && is_dbcs_char_boundary_in_ed(ed, sel_s - po_len, eff_cp)
                    && ed.get_range_vec(sel_s - po_len, sel_s) == rem_o
                {
                    let probe = concat3(rem_o, first_body, b"");
                    if matches_style(&probe, co, cc) {
                        expand_left = po_len;
                        break 'left;
                    }
                }
            }
        }
    }

    let last_complete = cand_pairs.iter().any(|&(co, cc)| matches_style(last_core, co, cc));
    let mut expand_right = 0usize;
    if !last_complete && last_eol.is_empty() {
        'right: for &(co, cc) in &cand_pairs {
            let suffixes: Vec<Vec<u8>> = if is_bracket {
                vec![cc.to_vec(), concat3(cc, b"**", b"")]
            } else {
                vec![cc.to_vec()]
            };
            for suf_c in suffixes {
                for cut_idx in 0..suf_c.len() {
                    let rem_c = &suf_c[cut_idx..];
                    let sc_len = rem_c.len();
                    if last_body_end + sc_len <= doc_len
                        && ed.get_range_vec(last_body_end, last_body_end + sc_len) == rem_c
                    {
                        let probe = concat3(last_core, rem_c, b"");
                        if matches_style(&probe, co, cc) {
                            expand_right = sc_len;
                            break 'right;
                        }
                    }
                }
            }
        }
    }

    if expand_left > 0 || expand_right > 0 {
        let new_s = sel_s - expand_left;
        let new_e = if expand_right > 0 {
            last_body_end + expand_right
        } else {
            sel_e
        };
        ed.set_sel(new_s, new_e);
        return (ed.get_range_vec(new_s, new_e), new_s, new_e);
    }
    (sel, sel_s, sel_e)
}

/// Executes any of `Ctrl+Alt+1..6` atomically on `ed`.
pub fn execute_shortcut_action(ed: &mut impl EditorOps, cfg: &PluginConfig, action: ShortcutAction) -> Option<Vec<u8>> {
    let eff_cp = resolve_effective_codepage(ed.codepage(), ed.system_acp());

    if action == ShortcutAction::CopyPlain {
        let doc_len = ed.doc_len();
        let allow_ml = cfg.allow_multiline;

        // Multi-selection / rectangular column selection support: strip markers from every non-empty
        // selection in document order and join with document EOL (matching Scintilla native Ctrl+C).
        if ed.selections_count() > 1 {
            let mut ranges: Vec<(usize, usize)> = ed
                .selection_ranges()
                .into_iter()
                .filter(|&(s, e)| e > s && e <= doc_len)
                .collect();
            if !ranges.is_empty() {
                ranges.sort_unstable_by_key(|&(s, e)| (s, e));
                ranges.dedup();
                let eol = ed.eol_bytes();
                let mut raw_total = 0usize;
                let mut stripped = Vec::new();
                for (idx, (rs, re)) in ranges.into_iter().enumerate() {
                    if idx > 0 {
                        stripped.extend_from_slice(eol);
                        raw_total += eol.len();
                    }
                    raw_total += re - rs;
                    let part = ed.with_range(rs, re, |raw_slice| strip_plain_bytes_fast(raw_slice, allow_ml, eff_cp));
                    stripped.extend_from_slice(&part);
                }
                ed.copy_text(&stripped);
                let detail = if raw_total > stripped.len() {
                    "다중 선택 강조 기호 자동 제거됨"
                } else {
                    "다중 선택 제거할 강조 기호 없음"
                };
                ed.set_status_bar(&format!("[사내메신저 테마] 기호 제외 텍스트 복사 완료 ({detail})"));
                return Some(stripped);
            }
        }

        let (_, sel_s, sel_e) = ed.selection_bounds();
        let (r_start, r_end) = if sel_e > sel_s { (sel_s, sel_e) } else { (0, doc_len) };
        if r_end <= r_start {
            ed.set_status_bar(
                "[사내메신저 테마] 복사할 텍스트가 없습니다. 텍스트를 입력하거나 영역을 선택한 뒤 다시 실행하세요.",
            );
            return Some(Vec::new());
        }
        let raw_len = r_end - r_start;
        let stripped = ed.with_range(r_start, r_end, |raw_slice| strip_plain_bytes_fast(raw_slice, allow_ml, eff_cp));
        ed.copy_text(&stripped);
        let detail = if raw_len > stripped.len() {
            "강조 기호 자동 제거됨"
        } else {
            "제거할 강조 기호 없음"
        };
        ed.set_status_bar(&format!("[사내메신저 테마] 기호 제외 텍스트 복사 완료 ({detail})"));
        return Some(stripped);
    }

    let Some((open_tok, close_tok, is_bracket)) = action.tokens() else {
        return None;
    };

    if ed.is_read_only() {
        ed.set_status_bar(
            "[사내메신저 테마] 읽기 전용 문서입니다. 편집(Edit) → 읽기 전용 해제(Clear Read-Only Flag) 후 단축키를 사용하세요.",
        );
        return None;
    }
    if ed.selections_count() > 1 {
        ed.set_status_bar(
            "[사내메신저 테마] 다중·열(직사각형) 선택에서는 감싸기가 제한됩니다. 단일 영역만 선택한 뒤 실행하세요.",
        );
        return None;
    }

    let doc_len = ed.doc_len();
    let (mut caret_pos, mut sel_s, mut sel_e) = ed.selection_bounds();
    // Guard against programmatic mid-CRLF (`\r|\n`) offsets so `\r\n` is never torn apart!
    if caret_pos > 0 && caret_pos < doc_len && ed.get_range_vec(caret_pos - 1, caret_pos + 1) == b"\r\n" {
        caret_pos -= 1;
    }
    if sel_s > 0 && sel_s < doc_len && ed.get_range_vec(sel_s - 1, sel_s + 1) == b"\r\n" {
        sel_s -= 1;
    }
    if sel_e > 0 && sel_e < doc_len && ed.get_range_vec(sel_e - 1, sel_e + 1) == b"\r\n" {
        if sel_s == sel_e - 1 {
            sel_e -= 1;
        } else {
            sel_e += 1;
        }
    }

    ed.begin_undo_action();
    let has_bom = doc_len >= 3 && sel_s < 3 && ed.get_range_vec(0, 3) == UTF8_BOM;
    if has_bom {
        if sel_s == sel_e || sel_e <= 3 {
            handle_empty_caret_action(ed, eff_cp, 3, open_tok, close_tok, is_bracket, cfg.auto_word_expand);
            ed.end_undo_action();
            return None;
        }
        sel_s = 3;
        caret_pos = caret_pos.max(3);
        ed.set_sel(sel_s, sel_e);
    }

    if sel_s == sel_e {
        handle_empty_caret_action(
            ed,
            eff_cp,
            caret_pos,
            open_tok,
            close_tok,
            is_bracket,
            cfg.auto_word_expand,
        );
        ed.end_undo_action();
        return None;
    }

    let (sel_s, sel_e) = {
        let s_line = ed.line_from_position(sel_s);
        let s_ls = ed.position_from_line(s_line);
        let s_le = ed.line_end_position(s_line);
        let snapped_s = if s_ls <= sel_s && sel_s <= s_le && s_le > s_ls {
            let s_raw = ed.get_range_vec(s_ls, s_le);
            s_ls + snap_offset_to_char_boundary(&s_raw, 0, s_raw.len(), sel_s - s_ls, eff_cp, true)
        } else {
            sel_s
        };
        let e_line = ed.line_from_position(sel_e);
        let e_ls = ed.position_from_line(e_line);
        let e_le = ed.line_end_position(e_line);
        let snapped_e = if e_ls <= sel_e && sel_e <= e_le && e_le > e_ls {
            let e_raw = ed.get_range_vec(e_ls, e_le);
            e_ls + snap_offset_to_char_boundary(&e_raw, 0, e_raw.len(), sel_e - e_ls, eff_cp, false)
        } else {
            sel_e
        };
        (snapped_s, snapped_e.max(snapped_s))
    };
    let sel_bytes = ed.get_range_vec(sel_s, sel_e);
    let line_slices = split_lines_keep_ends(&sel_bytes);
    if line_slices.len() <= 1 {
        execute_single_line_selection_wrap(
            ed, eff_cp, doc_len, sel_bytes, sel_s, sel_e, open_tok, close_tok, is_bracket,
        );
        ed.end_undo_action();
        return None;
    }

    if cfg.allow_multiline
        && try_multiline_allow_span_action(
            ed, eff_cp, doc_len, &sel_bytes, sel_s, sel_e, open_tok, close_tok, is_bracket,
        )
    {
        ed.end_undo_action();
        return None;
    }

    let (exp_sel, exp_s, exp_e) = expand_multiline_hidden_delimiters(
        ed, eff_cp, doc_len, sel_bytes, sel_s, sel_e, open_tok, close_tok, is_bracket,
    );
    let replaced = wrap_multiline_bytes(&exp_sel, open_tok, close_tok, true, eff_cp);
    ed.replace_target(exp_s, exp_e, &replaced);
    let np = exp_s + replaced.len();
    ed.set_sel(np, np);
    ed.end_undo_action();
    None
}
