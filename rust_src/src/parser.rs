//! Strict $O(N)$ worst-case byte-level corporate messenger parser, missing-space warning detector,
//! interval style-run sweeper, and plain-text marker stripper.

use crate::constants::*;
use crate::encoding::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub o_start: usize,
    pub o_end: usize,
    pub c_start: usize,
    pub c_end: usize,
    pub flag: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleRun {
    pub start: usize,
    pub len: usize,
    pub style: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarningSpan {
    pub start: usize,
    pub len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Paren2,
    Paren3,
    Brack2,
    Brack3,
    Star2,
}

#[derive(Debug, Clone, Copy)]
struct OpenFrame {
    kind: FrameKind,
    o_start: usize,
    o_end: usize,
    /// For `Star2`: `open_run_len`; for brackets: `inner_single_count` (`frame[3]`).
    aux1: usize,
    /// For `Star2`: `1` if `is_midword_open` else `0`; for brackets: `inner_tight_multi_count` (`frame[4]`).
    aux2: usize,
    alive: bool,
}

pub const MARKER_MASK_LP2: u8 = 1 << 0;
pub const MARKER_MASK_LB2: u8 = 1 << 1;
pub const MARKER_MASK_STAR2: u8 = 1 << 2;

/// Single-pass single-branch SWAR (`u64` 8-byte word) scanner returning bitmask of present candidate pairs
/// (`((` = `MARKER_MASK_LP2`, `[[` = `MARKER_MASK_LB2`, `**` = `MARKER_MASK_STAR2`).
/// Skips plain 8-byte chunks with a single combined bitwise check and zero `unsafe`!
#[inline]
pub fn scan_marker_mask_swar(slice: &[u8]) -> u8 {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const LP_MASK: u64 = 0x2828_2828_2828_2828; // b'('
    const LB_MASK: u64 = 0x5B5B_5B5B_5B5B_5B5B; // b'['
    const ST_MASK: u64 = 0x2A2A_2A2A_2A2A_2A2A; // b'*'

    let n = slice.len();
    if n < 2 {
        return 0;
    }
    let mut mask = 0u8;
    let mut prev = 0u8;
    let mut i = 0usize;

    while i + 8 <= n {
        let w = u64::from_le_bytes([
            slice[i],
            slice[i + 1],
            slice[i + 2],
            slice[i + 3],
            slice[i + 4],
            slice[i + 5],
            slice[i + 6],
            slice[i + 7],
        ]);
        let v1 = w ^ LP_MASK;
        let v2 = w ^ LB_MASK;
        let v3 = w ^ ST_MASK;
        let hit = ((v1.wrapping_sub(LO) & !v1)
            | (v2.wrapping_sub(LO) & !v2)
            | (v3.wrapping_sub(LO) & !v3))
            & HI;
        if hit != 0 {
            for k in 0..8 {
                let b = slice[i + k];
                if b == prev {
                    match b {
                        b'(' => mask |= MARKER_MASK_LP2,
                        b'[' => mask |= MARKER_MASK_LB2,
                        b'*' => mask |= MARKER_MASK_STAR2,
                        _ => {}
                    }
                    if mask == (MARKER_MASK_LP2 | MARKER_MASK_LB2 | MARKER_MASK_STAR2) {
                        return mask;
                    }
                }
                prev = b;
            }
        } else {
            // None of the 8 bytes is `(`, `[`, or `*`, so `slice[i + 7]` cannot start a marker pair.
            prev = 0;
        }
        i += 8;
    }

    while i < n {
        let b = slice[i];
        if b == prev {
            match b {
                b'(' => mask |= MARKER_MASK_LP2,
                b'[' => mask |= MARKER_MASK_LB2,
                b'*' => mask |= MARKER_MASK_STAR2,
                _ => {}
            }
        }
        prev = b;
        i += 1;
    }
    mask
}

/// Fast SWAR check whether `slice` contains `((`, `[[`, or `**`.
#[inline]
pub fn has_any_marker_candidate(slice: &[u8]) -> bool {
    const LP_MASK: u64 = 0x2828_2828_2828_2828;
    const LB_MASK: u64 = 0x5B5B_5B5B_5B5B_5B5B;
    const ST_MASK: u64 = 0x2A2A_2A2A_2A2A_2A2A;

    let n = slice.len();
    if n < 2 {
        return false;
    }
    let mut prev = 0u8;
    let mut i = 0usize;
    while i + 8 <= n {
        let w = u64::from_ne_bytes([
            slice[i],
            slice[i + 1],
            slice[i + 2],
            slice[i + 3],
            slice[i + 4],
            slice[i + 5],
            slice[i + 6],
            slice[i + 7],
        ]);
        let v1 = w ^ LP_MASK;
        let v2 = w ^ LB_MASK;
        let v3 = w ^ ST_MASK;
        const LO: u64 = 0x0101_0101_0101_0101;
        const HI: u64 = 0x8080_8080_8080_8080;
        if (((v1.wrapping_sub(LO) & !v1) | (v2.wrapping_sub(LO) & !v2) | (v3.wrapping_sub(LO) & !v3)) & HI) != 0 {
            for k in 0..8 {
                let b = slice[i + k];
                if b == prev && matches!(b, b'(' | b'[' | b'*') {
                    return true;
                }
                prev = b;
            }
        } else {
            prev = 0;
        }
        i += 8;
    }
    while i < n {
        let b = slice[i];
        if b == prev && matches!(b, b'(' | b'[' | b'*') {
            return true;
        }
        prev = b;
        i += 1;
    }
    false
}

/// Precomputed $O(N)$ lookahead tables over `[seg_start..seg_end]` eliminating every $O(N^2)$ scan trap.
/// Reused via `thread_local!` `ParseWorkspace` so 100k-line full scans perform zero `msvcrt` heap churn per line!
struct SegmentLookahead {
    seg_start: usize,
    seg_end: usize,
    fast_direct: bool,
    trail_mask: Vec<bool>,
    ws_step: Vec<u8>,
    math_or_ws: Vec<bool>,
    next_star2: Vec<usize>,
    next_non_ws: Vec<usize>,
    next_ws_or_bound: Vec<usize>,
    next_ws_or_math_op: Vec<usize>,
    next_spaced_rp2: Vec<(usize, usize)>,
    next_spaced_rb2: Vec<(usize, usize)>,
}

impl SegmentLookahead {
    fn new_empty() -> Self {
        Self {
            seg_start: 0,
            seg_end: 0,
            fast_direct: false,
            trail_mask: Vec::new(),
            ws_step: Vec::new(),
            math_or_ws: Vec::new(),
            next_star2: Vec::new(),
            next_non_ws: Vec::new(),
            next_ws_or_bound: Vec::new(),
            next_ws_or_math_op: Vec::new(),
            next_spaced_rp2: Vec::new(),
            next_spaced_rb2: Vec::new(),
        }
    }

    fn populate(&mut self, raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32, mask: u8) {
        self.populate_mode(raw, seg_start, seg_end, eff_cp, mask, true);
    }

    fn populate_mode(&mut self, raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32, mask: u8, allow_fast_direct: bool) {
        let has_stars = (mask & MARKER_MASK_STAR2) != 0;
        let has_lp = (mask & MARKER_MASK_LP2) != 0;
        let has_lb = (mask & MARKER_MASK_LB2) != 0;
        self.seg_start = seg_start;
        self.seg_end = seg_end;
        let len = seg_end - seg_start;
        // Fast direct-scan mode for normal-length UTF-8 / single-byte ANSI lines (`len <= 512`):
        // Eliminates 100% of per-line lookahead table `memset` and ~7 KB/line memory writes while
        // preserving full $O(N)$ precomputed tables on huge lines (`len > 512`) and DBCS codepages!
        if allow_fast_direct && should_use_fast_direct(len, eff_cp) {
            self.fast_direct = true;
            self.trail_mask.clear();
            return;
        }
        self.fast_direct = false;
        build_dbcs_trail_mask(raw, seg_start, seg_end, eff_cp, &mut self.trail_mask);

        self.ws_step.clear();
        self.ws_step.resize(len, 0);
        if has_stars {
            self.math_or_ws.clear();
            self.math_or_ws.resize(len, false);
        }

        let has_trail = !self.trail_mask.is_empty();
        if eff_cp == 65001 && !has_trail {
            let mut p = seg_start;
            while p < seg_end {
                let b = raw[p];
                if b < 0x80 {
                    let rel = p - seg_start;
                    if b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
                        self.ws_step[rel] = 1;
                        if has_stars {
                            self.math_or_ws[rel] = true;
                        }
                    } else if has_stars && matches!(b, b'+' | b'-' | b'/' | b'=') {
                        self.math_or_ws[rel] = true;
                    }
                    p += 1;
                } else if matches!(b, 0xC2 | 0xE1 | 0xE2 | 0xE3) {
                    let hs = hspace_len_at(raw, p, seg_end, 65001);
                    if hs > 0 {
                        let rel = p - seg_start;
                        let lim = hs.min(len - rel);
                        for k in 0..lim {
                            self.ws_step[rel + k] = 1;
                        }
                        if has_stars {
                            for k in 0..lim {
                                self.math_or_ws[rel + k] = true;
                            }
                        }
                        p += hs;
                    } else {
                        p += 1;
                    }
                } else {
                    p += 1;
                }
            }
        } else {
            let mut p = seg_start;
            while p < seg_end {
                let rel = p - seg_start;
                let is_trail = has_trail && self.trail_mask[rel];
                if !is_trail {
                    let hs = hspace_len_at(raw, p, seg_end, eff_cp);
                    if hs > 0 {
                        let lim = hs.min(len - rel);
                        for k in 0..lim {
                            self.ws_step[rel + k] = 1;
                        }
                        if has_stars {
                            for k in 0..lim {
                                self.math_or_ws[rel + k] = true;
                            }
                        }
                        p += hs;
                        continue;
                    }
                    let b = raw[p];
                    if b == b'\r' || b == b'\n' {
                        self.ws_step[rel] = 1;
                        if has_stars {
                            self.math_or_ws[rel] = true;
                        }
                        p += 1;
                        continue;
                    }
                    if has_stars && matches!(b, b'+' | b'-' | b'/' | b'=') {
                        self.math_or_ws[rel] = true;
                    }
                    if b < 0x80 {
                        p += 1;
                        continue;
                    }
                }
                let clen = char_len_at(raw, p, seg_end, eff_cp).max(1);
                p += clen;
            }
        }

        if self.next_non_ws.len() <= len {
            self.next_non_ws.resize(len + 1, seg_end);
        } else {
            self.next_non_ws[len] = seg_end;
        }

        if !has_stars {
            let mut nnw = seg_end;
            for r in (0..len).rev() {
                if self.ws_step[r] == 0 {
                    nnw = seg_start + r;
                }
                self.next_non_ws[r] = nnw;
            }
            return;
        }

        if self.next_ws_or_bound.len() <= len {
            self.next_ws_or_bound.resize(len + 1, seg_end);
        } else {
            self.next_ws_or_bound[len] = seg_end;
        }
        if self.next_ws_or_math_op.len() <= len {
            self.next_ws_or_math_op.resize(len + 1, seg_end);
        } else {
            self.next_ws_or_math_op[len] = seg_end;
        }
        if self.next_star2.len() <= len {
            self.next_star2.resize(len + 1, usize::MAX);
        } else {
            self.next_star2[len] = usize::MAX;
        }
        if has_lp {
            if self.next_spaced_rp2.len() <= len {
                self.next_spaced_rp2.resize(len + 1, (usize::MAX, usize::MAX));
            } else {
                self.next_spaced_rp2[len] = (usize::MAX, usize::MAX);
            }
        }
        if has_lb {
            if self.next_spaced_rb2.len() <= len {
                self.next_spaced_rb2.resize(len + 1, (usize::MAX, usize::MAX));
            } else {
                self.next_spaced_rb2[len] = (usize::MAX, usize::MAX);
            }
        }

        let mut nnw = seg_end;
        let mut nwb = seg_end;
        let mut nwm = seg_end;
        let mut s2 = usize::MAX;
        let mut rp = (usize::MAX, usize::MAX);
        let mut rb = (usize::MAX, usize::MAX);

        for r in (0..len).rev() {
            let abs = seg_start + r;
            let is_ws = self.ws_step[r] != 0;
            if is_ws {
                nwb = abs;
            } else {
                nnw = abs;
            }
            if self.math_or_ws[r] {
                nwm = abs;
            }
            self.next_non_ws[r] = nnw;
            self.next_ws_or_bound[r] = nwb;
            self.next_ws_or_math_op[r] = nwm;

            let is_trail = has_trail && self.trail_mask[r];
            if !is_trail && raw[abs] == b'*' && abs + 2 <= seg_end && raw[abs + 1] == b'*' {
                s2 = abs;
            }
            self.next_star2[r] = s2;

            if has_lp || has_lb {
                if is_ws && !is_trail {
                    let hs = hspace_len_at(raw, abs, seg_end, eff_cp);
                    if hs > 0 {
                        let af = abs + hs;
                        if af + 2 <= seg_end {
                            let c0 = raw[af];
                            if has_lp && c0 == b')' && raw[af + 1] == b')' {
                                let mut end_c = af + 2;
                                while end_c < seg_end && raw[end_c] == b')' {
                                    end_c += 1;
                                }
                                rp = (abs, end_c);
                            } else if has_lb && c0 == b']' && raw[af + 1] == b']' {
                                let mut end_c = af + 2;
                                while end_c < seg_end && raw[end_c] == b']' {
                                    end_c += 1;
                                }
                                rb = (abs, end_c);
                            }
                        }
                    } else if raw[abs] == b'\r' || raw[abs] == b'\n' {
                        let af_nl = abs + 1;
                        if af_nl + 2 <= seg_end {
                            let c0 = raw[af_nl];
                            if has_lp && c0 == b')' && raw[af_nl + 1] == b')' {
                                rp = (af_nl, af_nl + 2);
                            } else if has_lb && c0 == b']' && raw[af_nl + 1] == b']' {
                                rb = (af_nl, af_nl + 2);
                            }
                        }
                    }
                }
                if has_lp {
                    self.next_spaced_rp2[r] = rp;
                }
                if has_lb {
                    self.next_spaced_rb2[r] = rb;
                }
            }
        }
    }

    #[inline]
    fn is_trail(&self, pos: usize) -> bool {
        if pos < self.seg_start || pos >= self.seg_end {
            false
        } else {
            self.trail_mask.get(pos - self.seg_start).copied().unwrap_or(false)
        }
    }

    /// Returns `Some(byte)` iff `pos - 1 >= seg_start` AND `pos - 1` is an ASCII single byte (NOT a DBCS trail byte!).
    #[inline]
    fn prev_ascii(&self, raw: &[u8], pos: usize) -> Option<u8> {
        if pos <= self.seg_start {
            return None;
        }
        let p = pos - 1;
        if self.is_trail(p) {
            None
        } else {
            let b = raw[p];
            if b < 0x80 { Some(b) } else { None }
        }
    }

    #[inline]
    fn is_ws_only(&self, raw: &[u8], start: usize, end: usize, eff_cp: u32) -> bool {
        if start >= end {
            true
        } else if self.fast_direct {
            let mut p = start;
            while p < end {
                let b = raw[p];
                if b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
                    p += 1;
                    continue;
                }
                if b >= 0x80 {
                    let wl = hspace_len_at(raw, p, self.seg_end, eff_cp);
                    if wl > 0 {
                        p += wl;
                        continue;
                    }
                }
                return false;
            }
            true
        } else {
            self.next_non_ws[start - self.seg_start] >= end
        }
    }

    #[inline]
    fn has_star2_in(&self, raw: &[u8], start: usize, end: usize) -> bool {
        if start + 2 > end {
            return false;
        }
        if self.fast_direct {
            let sl = &raw[start..end];
            let n = sl.len();
            let mut p = 0usize;
            const LO: u64 = 0x0101_0101_0101_0101;
            const HI: u64 = 0x8080_8080_8080_8080;
            const ST_MASK: u64 = 0x2A2A_2A2A_2A2A_2A2A;
            let mut prev_star = false;
            while p + 8 <= n {
                let w = u64::from_le_bytes([
                    sl[p], sl[p + 1], sl[p + 2], sl[p + 3],
                    sl[p + 4], sl[p + 5], sl[p + 6], sl[p + 7],
                ]);
                let v = w ^ ST_MASK;
                if ((v.wrapping_sub(LO) & !v) & HI) != 0 {
                    for k in 0..8 {
                        let is_s = sl[p + k] == b'*';
                        if is_s && prev_star {
                            return true;
                        }
                        prev_star = is_s;
                    }
                } else {
                    prev_star = false;
                }
                p += 8;
            }
            while p < n {
                let is_s = sl[p] == b'*';
                if is_s && prev_star {
                    return true;
                }
                prev_star = is_s;
                p += 1;
            }
            false
        } else {
            let ns = self.next_star2[start - self.seg_start];
            ns != usize::MAX && ns + 2 <= end
        }
    }

    #[inline]
    fn has_ws_or_math_op_in(&self, raw: &[u8], start: usize, end: usize, eff_cp: u32) -> bool {
        if start >= end {
            return false;
        }
        if self.fast_direct {
            let mut p = start;
            while p < end {
                let b = raw[p];
                if b < 0x80 {
                    if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'+' | b'-' | b'/' | b'=') {
                        return true;
                    }
                    p += 1;
                } else {
                    if hspace_len_at(raw, p, self.seg_end, eff_cp) > 0 {
                        return true;
                    }
                    p += 1;
                }
            }
            false
        } else {
            self.next_ws_or_math_op[start - self.seg_start] < end
        }
    }

    #[inline]
    fn next_ws_or_bound_at(&self, raw: &[u8], pos: usize, eff_cp: u32) -> usize {
        let clamped = pos.min(self.seg_end);
        if self.fast_direct {
            let mut p = clamped;
            while p < self.seg_end {
                let b = raw[p];
                if b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
                    return p;
                }
                if b >= 0x80 && hspace_len_at(raw, p, self.seg_end, eff_cp) > 0 {
                    return p;
                }
                p += 1;
            }
            self.seg_end
        } else {
            self.next_ws_or_bound[clamped - self.seg_start]
        }
    }

    #[inline]
    fn next_spaced_close_at(&self, raw: &[u8], pos: usize, is_paren: bool, eff_cp: u32) -> (usize, usize) {
        if self.fast_direct {
            let close_ch = if is_paren { b')' } else { b']' };
            let mut abs = pos;
            while abs < self.seg_end {
                let hs = hspace_len_at(raw, abs, self.seg_end, eff_cp);
                if hs > 0 {
                    let af = abs + hs;
                    if af + 2 <= self.seg_end && raw[af] == close_ch && raw[af + 1] == close_ch {
                        let mut end_c = af + 2;
                        while end_c < self.seg_end && raw[end_c] == close_ch {
                            end_c += 1;
                        }
                        return (abs, end_c);
                    }
                    // Advance by 1 byte just like the reverse table loop `r in (0..len).rev()`
                    // in case a multi-byte space overlapped (cannot happen for UTF-8 spaces, +1 is exact)
                    abs += 1;
                } else if raw[abs] == b'\r' || raw[abs] == b'\n' {
                    let af_nl = abs + 1;
                    if af_nl + 2 <= self.seg_end && raw[af_nl] == close_ch && raw[af_nl + 1] == close_ch {
                        return (af_nl, af_nl + 2);
                    }
                    abs += 1;
                } else {
                    abs += 1;
                }
            }
            (usize::MAX, usize::MAX)
        } else if is_paren {
            let rel = pos - self.seg_start;
            if rel < self.next_spaced_rp2.len() {
                self.next_spaced_rp2[rel]
            } else {
                (usize::MAX, usize::MAX)
            }
        } else {
            let rel = pos - self.seg_start;
            if rel < self.next_spaced_rb2.len() {
                self.next_spaced_rb2[rel]
            } else {
                (usize::MAX, usize::MAX)
            }
        }
    }

    #[inline]
    fn is_ws_or_bound_left(&self, raw: &[u8], pos: usize, eff_cp: u32) -> bool {
        if pos <= self.seg_start {
            return true;
        }
        if let Some(pb) = self.prev_ascii(raw, pos) {
            if pb == b'\r' || pb == b'\n' || pb == b' ' || pb == b'\t' {
                return true;
            }
        }
        let mask_opt = if self.trail_mask.is_empty() { None } else { Some(self.trail_mask.as_slice()) };
        hspace_len_ending_at_safe(raw, pos, self.seg_start, eff_cp, mask_opt) > 0
    }

    #[inline]
    fn is_ws_or_bound_right(&self, raw: &[u8], pos: usize, eff_cp: u32) -> bool {
        if pos >= self.seg_end {
            return true;
        }
        let b = raw[pos];
        if b == b'\r' || b == b'\n' {
            return true;
        }
        hspace_len_at(raw, pos, self.seg_end, eff_cp) > 0
    }
}

#[inline]
fn is_star_left_anchor_punct(b: u8) -> bool {
    matches!(
        b,
        b'(' | b'[' | b'{' | b'"' | b'\'' | b'<' | b':' | b';' | b',' | b'.' | b'=' | b'-'
            | b'+' | b'/' | b'\\' | b'~' | b'|' | b'!' | b'?'
    )
}

#[inline]
fn is_star_right_close_punct(b: u8) -> bool {
    matches!(b, b',' | b'.' | b';' | b':' | b')' | b']' | b'}' | b'/' | b'!' | b'?')
}

struct ParseStacks {
    open: Vec<OpenFrame>,
    paren_idx: Vec<usize>,
    brack_idx: Vec<usize>,
    star_idx: Vec<usize>,
}

impl ParseStacks {
    fn new() -> Self {
        Self {
            open: Vec::new(),
            paren_idx: Vec::new(),
            brack_idx: Vec::new(),
            star_idx: Vec::new(),
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    #[inline]
    fn push(&mut self, frame: OpenFrame) {
        let idx = self.open.len();
        self.open.push(frame);
        match frame.kind {
            FrameKind::Paren2 | FrameKind::Paren3 => self.paren_idx.push(idx),
            FrameKind::Brack2 | FrameKind::Brack3 => self.brack_idx.push(idx),
            FrameKind::Star2 => self.star_idx.push(idx),
        }
    }

    #[inline]
    fn pop_dead_tail(&mut self) {
        while self.open.last().is_some_and(|f| !f.alive) {
            self.open.pop();
        }
    }

    /// Truncates `open` down to `new_len` and trims side stacks in amortized $O(1)$ per pushed element!
    #[inline]
    fn truncate(&mut self, new_len: usize) {
        self.open.truncate(new_len);
        while self.paren_idx.last().is_some_and(|&i| i >= new_len) {
            self.paren_idx.pop();
        }
        while self.brack_idx.last().is_some_and(|&i| i >= new_len) {
            self.brack_idx.pop();
        }
        while self.star_idx.last().is_some_and(|&i| i >= new_len) {
            self.star_idx.pop();
        }
        self.pop_dead_tail();
    }

    /// Marks a specific `Star2` frame at `idx` dead in amortized $O(1)$ time (zero vector shift, zero side-stack scan!).
    /// Invariant preserved: whenever `self.open` is non-empty, `self.open.last()` is alive!
    #[inline]
    fn remove_star_at(&mut self, idx: usize) {
        self.open[idx].alive = false;
        self.star_idx.pop();
        self.pop_dead_tail();
    }

    #[inline]
    fn top_bracket_family(&self, is_paren: bool) -> Option<usize> {
        if is_paren {
            self.paren_idx.last().copied()
        } else {
            self.brack_idx.last().copied()
        }
    }

    #[inline]
    fn top_star(&self) -> Option<usize> {
        self.star_idx.last().copied()
    }
}

#[inline]
fn is_midword_star_position(raw: &[u8], i: usize, eff_cp: u32, la: &SegmentLookahead) -> bool {
    if la.is_ws_or_bound_left(raw, i, eff_cp) {
        return false;
    }
    match la.prev_ascii(raw, i) {
        Some(pb) => !is_star_left_anchor_punct(pb),
        None => true, // CJK / UTF-8 non-ASCII letter immediately precedes `**` (e.g., `홍**`)
    }
}

#[inline]
fn should_skip_star_cluster(raw: &[u8], i: usize, run_end: usize, eff_cp: u32, la: &SegmentLookahead) -> bool {
    let run_len = run_end - i;
    let prev_b = la.prev_ascii(raw, i);
    let next_b = if run_end < la.seg_end && !la.is_trail(run_end) {
        Some(raw[run_end])
    } else {
        None
    };
    if matches!(prev_b, Some(b'/' | b'\\')) || matches!(next_b, Some(b'/' | b'\\')) {
        return true;
    }
    if run_len >= 3 && (prev_b == Some(b'-') || next_b == Some(b'-')) {
        return true;
    }
    if run_len >= 4
        && la.is_ws_or_bound_left(raw, i, eff_cp)
        && la.is_ws_or_bound_right(raw, run_end, eff_cp)
    {
        return true;
    }
    false
}

#[inline]
fn is_protected_inner_star_literal(
    raw: &[u8],
    star_pos: usize,
    run_end: usize,
    eff_cp: u32,
    la: &SegmentLookahead,
    stacks: &ParseStacks,
) -> bool {
    let Some(top) = stacks.open.last() else {
        return false;
    };
    let is_paren = match top.kind {
        FrameKind::Paren2 | FrameKind::Paren3 => true,
        FrameKind::Brack2 | FrameKind::Brack3 => false,
        FrameKind::Star2 => return false,
    };
    let (c_ws_pos, c_end_pos) = la.next_spaced_close_at(raw, run_end, is_paren, eff_cp);
    if c_ws_pos == usize::MAX {
        return false;
    }
    if la.has_star2_in(raw, top.o_end, star_pos) || la.has_star2_in(raw, run_end, c_ws_pos) {
        return false;
    }
    if la.is_ws_only(raw, top.o_end, star_pos, eff_cp) && la.is_ws_only(raw, run_end, c_ws_pos, eff_cp) {
        return true;
    }
    la.has_star2_in(raw, c_end_pos, la.seg_end)
}

#[inline]
fn is_math_or_masked_unpaired_star_open(
    raw: &[u8],
    i: usize,
    run_end: usize,
    eff_cp: u32,
    la: &SegmentLookahead,
) -> bool {
    let is_midword = is_midword_star_position(raw, i, eff_cp, la);
    let right_ws = la.is_ws_or_bound_right(raw, run_end, eff_cp);
    let right_close_punct = run_end < la.seg_end && is_star_right_close_punct(raw[run_end]);
    if is_midword && (right_ws || right_close_punct) {
        return true;
    }
    let run_len = run_end - i;
    if run_len == 2 && i > la.seg_start && run_end < la.seg_end {
        if let Some(pb) = la.prev_ascii(raw, i) {
            let nb = raw[run_end];
            let is_base = pb.is_ascii_alphanumeric() || matches!(pb, b')' | b']' | b'_');
            if is_base && nb.is_ascii_digit() {
                let k = la.next_ws_or_bound_at(raw, run_end + 1, eff_cp);
                if !la.has_star2_in(raw, run_end, k) {
                    return true;
                }
            }
        }
    }
    false
}

#[inline]
fn is_fresh_star_opener(raw: &[u8], i: usize, run_end: usize, eff_cp: u32, la: &SegmentLookahead) -> bool {
    if (run_end - i) != 2 {
        return false;
    }
    let left_ws = la.is_ws_or_bound_left(raw, i, eff_cp);
    let left_open = matches!(la.prev_ascii(raw, i), Some(b'(' | b'[' | b'{' | b'"' | b'\'' | b'<'));
    if !(left_ws || left_open) {
        return false;
    }
    if la.is_ws_or_bound_right(raw, run_end, eff_cp) {
        return false;
    }
    if run_end < la.seg_end && matches!(raw[run_end], b')' | b']' | b'}') {
        return false;
    }
    la.has_star2_in(raw, run_end, la.seg_end)
}

fn consume_star_token(
    raw: &[u8],
    i: usize,
    eff_cp: u32,
    la: &SegmentLookahead,
    stacks: &mut ParseStacks,
    matched_spans: &mut Vec<Span>,
) -> usize {
    let mut run_end = i;
    while run_end < la.seg_end && raw[run_end] == b'*' {
        run_end += 1;
    }
    let run_len = run_end - i;
    if run_len < 2 {
        return run_end;
    }
    if should_skip_star_cluster(raw, i, run_end, eff_cp, la) {
        return run_end;
    }

    let mut found_idx = stacks.top_star();
    if let Some(idx) = found_idx {
        if idx + 1 < stacks.open.len() && is_protected_inner_star_literal(raw, i, run_end, eff_cp, la, stacks) {
            return run_end;
        }
    }

    if let Some(idx) = found_idx {
        let tok = stacks.open[idx];
        let was_midword = tok.aux2 != 0;
        if was_midword && la.has_ws_or_math_op_in(raw, tok.o_end, i, eff_cp) {
            stacks.remove_star_at(idx);
            found_idx = None;
        }
    }

    if let Some(idx) = found_idx {
        if is_fresh_star_opener(raw, i, run_end, eff_cp, la) {
            stacks.open[idx] = OpenFrame {
                kind: FrameKind::Star2,
                o_start: i,
                o_end: run_end,
                aux1: run_len,
                aux2: 0,
                alive: true,
            };
            return run_end;
        }
        let tok = stacks.open[idx];
        let open_run_len = tok.aux1;
        let consume_extra = (run_len - 2).min(open_run_len.saturating_sub(2));
        stacks.remove_star_at(idx);
        if !la.is_ws_only(raw, tok.o_end, i, eff_cp) {
            matched_spans.push(Span {
                o_start: tok.o_start,
                o_end: tok.o_end,
                c_start: i,
                c_end: i + 2,
                flag: FLAG_BOLD,
            });
        }
        return i + 2 + consume_extra;
    }

    if is_math_or_masked_unpaired_star_open(raw, i, run_end, eff_cp, la) {
        return run_end;
    }

    let is_midword_open = is_midword_star_position(raw, i, eff_cp, la);
    stacks.push(OpenFrame {
        kind: FrameKind::Star2,
        o_start: run_end - 2,
        o_end: run_end,
        aux1: run_len,
        aux2: usize::from(is_midword_open),
        alive: true,
    });
    run_end
}

fn push_bracket_open_token(
    raw: &[u8],
    i: usize,
    eff_cp: u32,
    open_byte: u8,
    la: &SegmentLookahead,
    stacks: &mut ParseStacks,
) -> usize {
    let mut run_end = i;
    while run_end < la.seg_end && raw[run_end] == open_byte {
        run_end += 1;
    }
    let run_len = run_end - i;
    let is_paren = open_byte == b'(';
    if run_len == 1 {
        if let Some(fidx) = stacks.top_bracket_family(is_paren) {
            stacks.open[fidx].aux1 += 1;
        }
        return run_end;
    }
    let ws_len = hspace_len_at(raw, run_end, la.seg_end, eff_cp);
    let has_nl_sep = ws_len == 0 && run_end < la.seg_end && matches!(raw[run_end], b'\r' | b'\n');
    if ws_len > 0 || has_nl_sep {
        let o_end = if ws_len > 0 { run_end + ws_len } else { run_end };
        let (kind, o_start) = if run_len >= 3 {
            (
                if is_paren { FrameKind::Paren3 } else { FrameKind::Brack3 },
                run_end - 3,
            )
        } else {
            (
                if is_paren { FrameKind::Paren2 } else { FrameKind::Brack2 },
                run_end - 2,
            )
        };
        stacks.push(OpenFrame {
            kind,
            o_start,
            o_end,
            aux1: 0,
            aux2: 0,
            alive: true,
        });
        return o_end;
    }
    if let Some(fidx) = stacks.top_bracket_family(is_paren) {
        stacks.open[fidx].aux2 += run_len;
    }
    run_end
}

fn consume_tight_bracket_close(
    raw: &[u8],
    i: usize,
    close_byte: u8,
    la: &SegmentLookahead,
    stacks: &mut ParseStacks,
) -> usize {
    let mut run_end = i;
    while run_end < la.seg_end && raw[run_end] == close_byte {
        run_end += 1;
    }
    let close_len = run_end - i;
    let is_paren = close_byte == b')';
    let Some(fidx) = stacks.top_bracket_family(is_paren) else {
        return run_end;
    };
    let frame = &mut stacks.open[fidx];
    if close_len == 1 {
        frame.aux1 = frame.aux1.saturating_sub(1);
        return run_end;
    }
    let total_inner = frame.aux1 + frame.aux2;
    if total_inner >= close_len {
        let use_dbl = frame.aux2.min(close_len);
        frame.aux2 -= use_dbl;
        frame.aux1 = frame.aux1.saturating_sub(close_len - use_dbl);
        return run_end;
    }
    let is_smiley = is_paren && matches!(la.prev_ascii(raw, i), Some(b':' | b';' | b'='));
    if !is_smiley {
        stacks.truncate(fidx);
    }
    run_end
}

fn try_close_bracket_after_sep(
    raw: &[u8],
    pos: usize,
    eff_cp: u32,
    la: &SegmentLookahead,
    stacks: &mut ParseStacks,
    matched_spans: &mut Vec<Span>,
) -> Option<usize> {
    let ws_len = hspace_len_at(raw, pos, la.seg_end, eff_cp);
    let b0 = raw[pos];
    let is_nl_sep = ws_len == 0 && (b0 == b'\r' || b0 == b'\n');
    if ws_len == 0 && !is_nl_sep {
        return None;
    }
    let nl_step = if b0 == b'\r' && pos + 1 < la.seg_end && raw[pos + 1] == b'\n' {
        2
    } else {
        1
    };
    let (ws_start, after_ws) = if ws_len > 0 {
        (pos, pos + ws_len)
    } else {
        (pos + nl_step, pos + nl_step)
    };

    if after_ws + 2 <= la.seg_end {
        let c0 = raw[after_ws];
        let c1 = raw[after_ws + 1];
        if (c0 == b')' && c1 == b')') || (c0 == b']' && c1 == b']') {
            let is_paren = c0 == b')';
            let color_flag = if is_paren { FLAG_BLUE } else { FLAG_RED };
            let has_close3 = after_ws + 3 <= la.seg_end && raw[after_ws + 2] == c0;
            if let Some(found_idx) = stacks.top_bracket_family(is_paren) {
                let frame = stacks.open[found_idx];
                if frame.aux2 >= 2 {
                    let absorb = if has_close3 && frame.aux2 >= 3 { 3 } else { 2 };
                    stacks.open[found_idx].aux2 = frame.aux2.saturating_sub(absorb);
                    return Some(after_ws + absorb);
                }
                let is_open3 = matches!(frame.kind, FrameKind::Paren3 | FrameKind::Brack3);
                let (close_cnt, downgrade_open) = if has_close3 {
                    (if is_open3 { 3 } else { 2 }, false)
                } else {
                    (2, is_open3)
                };
                let o_start = if downgrade_open { frame.o_start + 1 } else { frame.o_start };
                let flag = if !downgrade_open && is_open3 && close_cnt == 3 {
                    color_flag | FLAG_LARGE_UL
                } else {
                    color_flag
                };
                let c_end = after_ws + close_cnt;
                stacks.truncate(found_idx);
                if !la.is_ws_only(raw, frame.o_end, ws_start, eff_cp) {
                    matched_spans.push(Span {
                        o_start,
                        o_end: frame.o_end,
                        c_start: ws_start,
                        c_end,
                        flag,
                    });
                }
                return Some(c_end);
            }
        }
    }

    if is_nl_sep {
        Some(pos + nl_step)
    } else {
        None
    }
}

pub struct ParseWorkspace {
    la: SegmentLookahead,
    stacks: ParseStacks,
    warn_trail_mask: Vec<bool>,
}

impl ParseWorkspace {
    fn new() -> Self {
        Self {
            la: SegmentLookahead::new_empty(),
            stacks: ParseStacks::new(),
            warn_trail_mask: Vec::new(),
        }
    }
}

thread_local! {
    static PARSE_WS: std::cell::RefCell<ParseWorkspace> = std::cell::RefCell::new(ParseWorkspace::new());
}

fn parse_segment_with_ws_into(
    ws: &mut ParseWorkspace,
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    eff_cp: u32,
    mask: u8,
    matched_spans: &mut Vec<Span>,
) {
    matched_spans.clear();
    ws.la.populate(raw, seg_start, seg_end, eff_cp, mask);
    ws.stacks.truncate(0);
    let la = &ws.la;
    let stacks = &mut ws.stacks;
    let is_dbcs = is_dbcs_codepage(eff_cp);

    let mut i = seg_start;
    while i < seg_end {
        if is_dbcs {
            if i + 1 < seg_end && is_dbcs_pair(raw[i], raw[i + 1], eff_cp) {
                if !stacks.is_empty() && hspace_len_at(raw, i, seg_end, eff_cp) == 2 {
                    if let Some(next_i) = try_close_bracket_after_sep(raw, i, eff_cp, la, stacks, matched_spans) {
                        i = next_i;
                        continue;
                    }
                }
                i += 2;
                continue;
            }
        } else if stacks.is_empty() {
            // Fast-skip: in UTF-8 / single-byte ANSI with empty stacks, ONLY `(`, `[`, `*` can open a span!
            while i < seg_end {
                let nb = raw[i];
                if nb == b'(' || nb == b'[' || nb == b'*' {
                    break;
                }
                i += 1;
            }
            if i >= seg_end {
                break;
            }
        }

        let b = raw[i];
        if b == b'*' {
            if i + 1 < seg_end && raw[i + 1] == b'*' {
                i = consume_star_token(raw, i, eff_cp, la, stacks, matched_spans);
            } else {
                i += 1;
            }
            continue;
        }
        if b == b'(' || b == b'[' {
            i = push_bracket_open_token(raw, i, eff_cp, b, la, stacks);
            continue;
        }
        if !stacks.is_empty() {
            if b == b' '
                || b == b'\t'
                || b == b'\r'
                || b == b'\n'
                || (eff_cp == 65001 && (matches!(b, 0xC2 | 0xE1 | 0xE2 | 0xE3)))
            {
                if let Some(next_i) = try_close_bracket_after_sep(raw, i, eff_cp, la, stacks, matched_spans) {
                    i = next_i;
                    continue;
                }
            }
            if b == b')' || b == b']' {
                i = consume_tight_bracket_close(raw, i, b, la, stacks);
                continue;
            }
        }
        if eff_cp == 65001 && b >= 0x80 {
            if matches!(b, 0xC2 | 0xE1 | 0xE2 | 0xE3) {
                let hs = hspace_len_at(raw, i, seg_end, 65001);
                i += if hs > 0 { hs } else { 1 };
            } else {
                i += 1;
                while i < seg_end {
                    let nb = raw[i];
                    if nb < 0x80 || matches!(nb, 0xC2 | 0xE1 | 0xE2 | 0xE3) {
                        break;
                    }
                    i += 1;
                }
            }
        } else {
            i += 1;
        }
    }
}

/// Borrows the thread-local `ParseWorkspace` once across a batch of lines (eliminating per-line TLS overhead).
#[inline]
pub fn with_parse_workspace<R>(f: impl FnOnce(&mut ParseWorkspace) -> R) -> R {
    PARSE_WS.with(|cell| {
        if let Ok(mut ws) = cell.try_borrow_mut() {
            f(&mut ws)
        } else {
            let mut fallback = ParseWorkspace::new();
            f(&mut fallback)
        }
    })
}

/// Parses `[seg_start..seg_end]` into `out` using an already-borrowed `ParseWorkspace` and precomputed SWAR `mask`.
#[inline]
pub fn parse_segment_ws_into(
    ws: &mut ParseWorkspace,
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    eff_cp: u32,
    mask: u8,
    out: &mut Vec<Span>,
) {
    out.clear();
    if mask == 0 || seg_end <= seg_start + 1 {
        return;
    }
    parse_segment_with_ws_into(ws, raw, seg_start, seg_end, eff_cp, mask, out);
}

/// Zero-allocation variant writing matched spans into caller-provided `out` using a precomputed SWAR `mask`.
#[inline]
pub fn parse_segment_into_with_mask(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    eff_cp: u32,
    mask: u8,
    out: &mut Vec<Span>,
) {
    out.clear();
    if mask == 0 || seg_end <= seg_start + 1 {
        return;
    }
    PARSE_WS.with(|cell| {
        if let Ok(mut ws) = cell.try_borrow_mut() {
            parse_segment_with_ws_into(&mut ws, raw, seg_start, seg_end, eff_cp, mask, out);
        } else {
            let mut fallback = ParseWorkspace::new();
            parse_segment_with_ws_into(&mut fallback, raw, seg_start, seg_end, eff_cp, mask, out);
        }
    });
}

/// Parses `[seg_start..seg_end]` using a precomputed `scan_marker_mask_swar` mask.
#[inline]
pub fn parse_segment_with_mask(raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32, mask: u8) -> Vec<Span> {
    if mask == 0 || seg_end <= seg_start + 1 {
        return Vec::new();
    }
    let mut out = Vec::new();
    parse_segment_into_with_mask(raw, seg_start, seg_end, eff_cp, mask, &mut out);
    out
}


/// Audit helper: forces the full $O(N)$ precomputed table path even on short (`<= 512B`) UTF-8 lines
/// so `diff_oracle` can prove 100% bit-exact equivalence between `fast_direct` and `table` engines!
pub fn parse_segment_forced_table(raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32) -> Vec<Span> {
    if seg_end <= seg_start + 1 {
        return Vec::new();
    }
    let mask = scan_marker_mask_swar(&raw[seg_start..seg_end]);
    if mask == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    with_parse_workspace(|ws| {
        ws.la.populate_mode(raw, seg_start, seg_end, eff_cp, mask, false);
        ws.stacks.truncate(0);
        let la = &ws.la;
        let stacks = &mut ws.stacks;
        let is_dbcs = is_dbcs_codepage(eff_cp);
        let mut i = seg_start;
        while i < seg_end {
            if is_dbcs && i + 1 < seg_end && is_dbcs_pair(raw[i], raw[i + 1], eff_cp) {
                if !stacks.is_empty() && hspace_len_at(raw, i, seg_end, eff_cp) == 2 {
                    if let Some(next_i) = try_close_bracket_after_sep(raw, i, eff_cp, la, stacks, &mut out) {
                        i = next_i;
                        continue;
                    }
                }
                i += 2;
                continue;
            }
            let b = raw[i];
            if b == b'*' {
                if i + 1 < seg_end && raw[i + 1] == b'*' {
                    i = consume_star_token(raw, i, eff_cp, la, stacks, &mut out);
                } else {
                    i += 1;
                }
                continue;
            }
            if b == b'(' || b == b'[' {
                i = push_bracket_open_token(raw, i, eff_cp, b, la, stacks);
                continue;
            }
            if !stacks.is_empty() {
                if b == b' '
                    || b == b'\t'
                    || b == b'\r'
                    || b == b'\n'
                    || (eff_cp == 65001 && matches!(b, 0xC2 | 0xE1 | 0xE2 | 0xE3))
                {
                    if let Some(next_i) = try_close_bracket_after_sep(raw, i, eff_cp, la, stacks, &mut out) {
                        i = next_i;
                        continue;
                    }
                }
                if b == b')' || b == b']' {
                    i = consume_tight_bracket_close(raw, i, b, la, stacks);
                    continue;
                }
            }
            i += 1;
        }
    });
    out
}

/// Parses a single line or paragraph `[seg_start..seg_end]` in guaranteed $O(N)$ worst-case time!
pub fn parse_segment(raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32) -> Vec<Span> {
    if seg_end <= seg_start + 1 {
        return Vec::new();
    }
    let mask = scan_marker_mask_swar(&raw[seg_start..seg_end]);
    parse_segment_with_mask(raw, seg_start, seg_end, eff_cp, mask)
}

// ===========================================================================
// Strict $O(N)$ Zero-Alloc Missing-Space Warning Detector
// ===========================================================================

#[inline]
fn trim_ascii_ws(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if b.is_ascii_whitespace() {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&b) = s.last() {
        if b.is_ascii_whitespace() {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn is_code_literal_array(inner_trim: &[u8]) -> bool {
    if inner_trim.is_empty() {
        return false;
    }
    let mut p = 0usize;
    let n = inner_trim.len();
    loop {
        while p < n && inner_trim[p].is_ascii_whitespace() {
            p += 1;
        }
        if p >= n {
            return false;
        }
        let b = inner_trim[p];
        if b == b'"' || b == b'\'' {
            let q = b;
            p += 1;
            while p < n && inner_trim[p] != q {
                p += 1;
            }
            if p >= n {
                return false;
            }
            p += 1;
        } else if inner_trim[p..].starts_with(b"true") {
            p += 4;
        } else if inner_trim[p..].starts_with(b"false") {
            p += 5;
        } else if inner_trim[p..].starts_with(b"null") {
            p += 4;
        } else {
            if b == b'+' || b == b'-' {
                p += 1;
            }
            let d_start = p;
            while p < n && inner_trim[p].is_ascii_digit() {
                p += 1;
            }
            if p == d_start {
                return false;
            }
            if p < n && inner_trim[p] == b'.' {
                p += 1;
                let f_start = p;
                while p < n && inner_trim[p].is_ascii_digit() {
                    p += 1;
                }
                if p == f_start {
                    return false;
                }
            }
        }
        while p < n && inner_trim[p].is_ascii_whitespace() {
            p += 1;
        }
        if p == n {
            return true;
        }
        if inner_trim[p] != b',' {
            return false;
        }
        p += 1;
    }
}

fn has_sql_bool_expr(inner: &[u8]) -> bool {
    let n = inner.len();
    let mut i = 0usize;
    while i < n {
        if inner[i] == b')' {
            let mut p = i + 1;
            let ws1 = p;
            while p < n && inner[p].is_ascii_whitespace() {
                p += 1;
            }
            if p > ws1 {
                let kw_len = if p + 3 <= n && inner[p..p + 3].eq_ignore_ascii_case(b"AND") {
                    3
                } else if p + 2 <= n && inner[p..p + 2].eq_ignore_ascii_case(b"OR") {
                    2
                } else {
                    0
                };
                if kw_len > 0 {
                    let mut q = p + kw_len;
                    let ws2 = q;
                    while q < n && inner[q].is_ascii_whitespace() {
                        q += 1;
                    }
                    if q > ws2 && q < n && inner[q] == b'(' {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

#[inline]
fn is_sql_keyword(word: &[u8]) -> bool {
    word.eq_ignore_ascii_case(b"AND")
        || word.eq_ignore_ascii_case(b"OR")
        || word.eq_ignore_ascii_case(b"NOT")
        || word.eq_ignore_ascii_case(b"IN")
        || word.eq_ignore_ascii_case(b"IS")
        || word.eq_ignore_ascii_case(b"NULL")
        || word.eq_ignore_ascii_case(b"LIKE")
        || word.eq_ignore_ascii_case(b"AS")
}

fn has_natural_prose_word_gap(s: &[u8]) -> bool {
    let n = s.len();
    let mut i = 0usize;
    while i < n {
        if s[i].is_ascii_alphanumeric() || s[i] == b'_' {
            let w1_s = i;
            while i < n && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
                i += 1;
            }
            let w1 = &s[w1_s..i];
            let ws_s = i;
            while i < n && s[i].is_ascii_whitespace() {
                i += 1;
            }
            if i > ws_s && i < n && s[i].is_ascii_alphanumeric() {
                let w2_s = i;
                while i < n && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
                    i += 1;
                }
                let w2 = &s[w2_s..w2_s + (i - w2_s)];
                // Rule 1: [A-Za-z]{2,} (not SQL kw) + ws + [A-Za-z0-9] (not SQL kw)
                if w1.len() >= 2 && w1.iter().all(|b| b.is_ascii_alphabetic()) && !is_sql_keyword(w1) {
                    if !is_sql_keyword(w2) {
                        return true;
                    }
                }
                // Rule 2: ends with [0-9] + ws + starts with [A-Za-z]{2,} (not SQL kw)
                if w1.last().is_some_and(|b| b.is_ascii_digit()) {
                    let mut alpha_prefix = 0usize;
                    while alpha_prefix < w2.len() && w2[alpha_prefix].is_ascii_alphabetic() {
                        alpha_prefix += 1;
                    }
                    if alpha_prefix >= 2 && !is_sql_keyword(w2) {
                        return true;
                    }
                }
                i = w2_s; // re-evaluate w2 as potential w1 for next gap!
                continue;
            }
        } else {
            i += 1;
        }
    }
    false
}

fn is_pure_ascii_math_expr(inner_trim: &[u8]) -> bool {
    if inner_trim.is_empty() {
        return false;
    }
    let all_allowed = inner_trim.iter().all(|&b| {
        b.is_ascii_alphanumeric()
            || b.is_ascii_whitespace()
            || matches!(
                b,
                b'_' | b'(' | b')' | b'[' | b']' | b'.' | b'+' | b'-' | b'*' | b'/' | b'%' | b'<'
                    | b'>' | b'=' | b'!' | b'&' | b'|' | b'^' | b'~' | b',' | b'\'' | b'"'
            )
    });
    if !all_allowed || has_natural_prose_word_gap(inner_trim) {
        return false;
    }

    // Check _CODE_EXPR_OP_RE equivalents:
    let n = inner_trim.len();
    // Alt 3: ^[A-Za-z_][A-Za-z0-9_]*\s*[\-/]\s*[A-Za-z_][A-Za-z0-9_]*$
    {
        let mut p = 0usize;
        if inner_trim[0].is_ascii_alphabetic() || inner_trim[0] == b'_' {
            p += 1;
            while p < n && (inner_trim[p].is_ascii_alphanumeric() || inner_trim[p] == b'_') {
                p += 1;
            }
            while p < n && inner_trim[p].is_ascii_whitespace() {
                p += 1;
            }
            if p < n && (inner_trim[p] == b'-' || inner_trim[p] == b'/') {
                p += 1;
                while p < n && inner_trim[p].is_ascii_whitespace() {
                    p += 1;
                }
                if p < n && (inner_trim[p].is_ascii_alphabetic() || inner_trim[p] == b'_') {
                    p += 1;
                    while p < n && (inner_trim[p].is_ascii_alphanumeric() || inner_trim[p] == b'_') {
                        p += 1;
                    }
                    if p == n {
                        return true;
                    }
                }
            }
        }
    }

    let is_lhs = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b')' | b']' | b'\'' | b'"');
    let is_rhs = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'(' | b'[' | b'\'' | b'"');

    let mut i = 0usize;
    while i < n {
        if is_lhs(inner_trim[i]) {
            let lhs_pos = i;
            let mut p = i + 1;
            while p < n && inner_trim[p].is_ascii_whitespace() {
                p += 1;
            }
            if p < n {
                let op = inner_trim[p];
                // Alt 1a: [+=<>]+
                if matches!(op, b'+' | b'=' | b'<' | b'>') {
                    while p < n && matches!(inner_trim[p], b'+' | b'=' | b'<' | b'>') {
                        p += 1;
                    }
                    while p < n && inner_trim[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < n && is_rhs(inner_trim[p]) {
                        return true;
                    }
                } else if op == b'*' {
                    // Alt 1b: single * (not **)
                    let prev_star = p > 0 && inner_trim[p - 1] == b'*';
                    let next_star = p + 1 < n && inner_trim[p + 1] == b'*';
                    if !prev_star && !next_star {
                        let mut q = p + 1;
                        while q < n && inner_trim[q].is_ascii_whitespace() {
                            q += 1;
                        }
                        if q < n && is_rhs(inner_trim[q]) {
                            return true;
                        }
                    }
                } else if (op == b'-' || op == b'/')
                    && (inner_trim[lhs_pos].is_ascii_digit() || matches!(inner_trim[lhs_pos], b')' | b']'))
                {
                    // Alt 2: (?<![A-Za-z])[0-9)\]]\s*[\-/]\s*[0-9(\[](?![A-Za-z])
                    let prev_alpha = lhs_pos > 0 && inner_trim[lhs_pos - 1].is_ascii_alphabetic();
                    if !prev_alpha {
                        let mut q = p + 1;
                        while q < n && inner_trim[q].is_ascii_whitespace() {
                            q += 1;
                        }
                        if q < n && (inner_trim[q].is_ascii_digit() || matches!(inner_trim[q], b'(' | b'[')) {
                            let next_alpha = q + 1 < n && inner_trim[q + 1].is_ascii_alphabetic();
                            if !next_alpha {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn has_json_key_prefix(prefix: &[u8]) -> bool {
    let mut end = prefix.len();
    while end > 0 && prefix[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    if end == 0 || prefix[end - 1] != b':' {
        return false;
    }
    end -= 1;
    while end > 0 && prefix[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    if end < 2 || prefix[end - 1] != b'"' {
        return false;
    }
    end -= 1;
    while end > 0 {
        let b = prefix[end - 1];
        if b == b'"' {
            return true;
        }
        if b == b'\r' || b == b'\n' {
            return false;
        }
        end -= 1;
    }
    false
}

fn is_cpp_attr_decl(inner_trim: &[u8], suffix: &[u8]) -> bool {
    if inner_trim.is_empty() || !(inner_trim[0].is_ascii_alphabetic() || inner_trim[0] == b'_') {
        return false;
    }
    if !inner_trim
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-'))
    {
        return false;
    }
    let mut p = 0usize;
    while p < suffix.len() && suffix[p].is_ascii_whitespace() {
        p += 1;
    }
    if p == 0 || p >= suffix.len() {
        return false;
    }
    let w_s = p;
    while p < suffix.len() && (suffix[p].is_ascii_alphanumeric() || suffix[p] == b'_') {
        p += 1;
    }
    matches!(
        &suffix[w_s..p],
        b"void" | b"int" | b"auto" | b"bool" | b"char" | b"long" | b"short" | b"float"
            | b"double" | b"unsigned" | b"signed" | b"struct" | b"class" | b"enum"
            | b"static" | b"inline" | b"constexpr" | b"const" | b"virtual"
    )
}

fn is_exempt_party_token(inner_trim: &[u8]) -> bool {
    matches!(
        inner_trim,
        b"\xea\xb0\x91" | b"\xec\x9d\x84" | b"\xeb\xb3\x91" | b"\xec\xa0\x95"
            | b"\xb0\xa9" | b"\xc0\xbb" | b"\xba\xb4" | b"\xc1\xa4"
    )
}

fn has_legal_article_prefix(prefix: &[u8]) -> bool {
    // Matches `(?:\xec\xa0\x9c|\xc1\xa6)\d+(?:\xec\xa1\xb0|\xed\x95\xad|\xed\x98\xb8|\xc1\xb6|\xc7\xd7|\xc8\xa3)$`
    let suffix_len = if prefix.ends_with(b"\xec\xa1\xb0")
        || prefix.ends_with(b"\xed\x95\xad")
        || prefix.ends_with(b"\xed\x98\xb8")
    {
        3
    } else if prefix.ends_with(b"\xc1\xb6") || prefix.ends_with(b"\xc7\xd7") || prefix.ends_with(b"\xc8\xa3") {
        2
    } else {
        return false;
    };
    let mut end = prefix.len() - suffix_len;
    let d_end = end;
    while end > 0 && prefix[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if end == d_end {
        return false;
    }
    prefix[..end].ends_with(b"\xec\xa0\x9c") || prefix[..end].ends_with(b"\xc1\xa6")
}

fn is_exempt_code_or_legal_warning(real_inner: &[u8], prefix: &[u8], suffix: &[u8], is_brack: bool) -> bool {
    let inner_trim = trim_ascii_ws(real_inner);
    if is_code_literal_array(inner_trim) || has_sql_bool_expr(real_inner) {
        return true;
    }
    if is_pure_ascii_math_expr(inner_trim) {
        return true;
    }
    if is_brack {
        if has_json_key_prefix(prefix) {
            return true;
        }
        if is_cpp_attr_decl(inner_trim, suffix) {
            return true;
        }
        return is_exempt_party_token(inner_trim);
    }
    has_legal_article_prefix(prefix)
}

#[inline]
fn is_warning_disallowed_prev(b: u8, o_ch: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == o_ch
        || matches!(b, b'_' | b'=' | b'"' | b'\'' | b'`' | b'.' | b',' | b'{')
}

#[inline]
fn is_warning_disallowed_next(b: u8, c_ch: u8) -> bool {
    b == c_ch || matches!(b, b'=' | b'.' | b'"' | b'\'')
}

/// Linear-time $O(N)$ scanner for `((...))` / `[[...]]` missing-space typos on `[seg_start..seg_end]`.
/// Zero slice allocations (`0` copies of `seg_slice[:m_s]`!) and zero regex backtracking!
fn collect_bracket_kind_warnings(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    eff_cp: u32,
    trail_mask: &[bool],
    matched_spans: &[Span],
    is_brack: bool,
    out: &mut Vec<WarningSpan>,
) {
    let (o_ch, c_ch, flag_mask) = if is_brack {
        (b'[', b']', FLAG_RED)
    } else {
        (b'(', b')', FLAG_BLUE)
    };

    // Lazy-initialized ONLY if an actual missing-space typo candidate survives all cheap filters!
    // Eliminates 4 heap allocations per valid `(( ... ))` / `[[ ... ]]` line (~120,000 allocs on 100k lines).
    let mut index_ready = false;
    let mut same_starts: Vec<usize> = Vec::new();
    let mut same_ends: Vec<usize> = Vec::new();
    let mut pareto_ranges: Vec<(usize, usize)> = Vec::new();
    let mut pareto_cursor = 0usize;

    let is_trail = |pos: usize| -> bool {
        if pos < seg_start || pos >= seg_end {
            false
        } else {
            trail_mask.get(pos - seg_start).copied().unwrap_or(false)
        }
    };

    let mask_opt = if trail_mask.is_empty() { None } else { Some(trail_mask) };
    let o_mask_u64 = u64::from_ne_bytes([o_ch; 8]);
    const SWAR_LO: u64 = 0x0101_0101_0101_0101;
    const SWAR_HI: u64 = 0x8080_8080_8080_8080;
    let mut i = seg_start;
    while i + 4 <= seg_end {
        if mask_opt.is_none() {
            while i + 8 <= seg_end {
                let w = u64::from_le_bytes([
                    raw[i], raw[i + 1], raw[i + 2], raw[i + 3],
                    raw[i + 4], raw[i + 5], raw[i + 6], raw[i + 7],
                ]);
                let v = w ^ o_mask_u64;
                let hit = v.wrapping_sub(SWAR_LO) & !v & SWAR_HI;
                if hit != 0 {
                    i += (hit.trailing_zeros() >> 3) as usize;
                    break;
                }
                i += 8;
            }
            if i + 4 > seg_end {
                break;
            }
            if raw[i] != o_ch {
                i += 1;
                continue;
            }
        } else if is_trail(i) || raw[i] != o_ch {
            i += 1;
            continue;
        }
        // Count contiguous open brackets (DBCS-safe because `o_ch` at `i` is not a trail byte and < 0x80)
        let mut o_end = i;
        while o_end < seg_end && raw[o_end] == o_ch {
            o_end += 1;
        }
        if o_end - i < 2 {
            i = o_end;
            continue;
        }
        // Negative lookbehind check at `i - 1`
        if i > seg_start && !is_trail(i - 1) && is_warning_disallowed_prev(raw[i - 1], o_ch) {
            i = o_end;
            continue;
        }

        // Scan inner group `((?:\([^()\r\n]*\)|[^\r\n()])+?)` lazily until `\){2,}` not followed by disallowed next.
        // If opener cluster has >= 3 brackets (e.g. `(((참고):))`), try `inner_s = o_end` first, and if that fails
        // on a single `)`, step back 1 bracket (`inner_s = o_end - 1`) so the last `(` can match `\([^()\r\n]*\)`!
        let is_dbcs = is_dbcs_codepage(eff_cp);
        let try_scan_from = |inner_s: usize| -> Option<(usize, usize, usize)> {
            let mut p = inner_s;
            while p < seg_end {
                if is_dbcs && p + 1 < seg_end && is_dbcs_pair(raw[p], raw[p + 1], eff_cp) {
                    p += 2;
                    continue;
                }
                let b = raw[p];
                if b == b'\r' || b == b'\n' {
                    return None;
                }
                if b == o_ch {
                    let mut q = p + 1;
                    let mut single_close_at = None;
                    while q < seg_end {
                        if is_dbcs && q + 1 < seg_end && is_dbcs_pair(raw[q], raw[q + 1], eff_cp) {
                            q += 2;
                            continue;
                        }
                        let qb = raw[q];
                        if qb == b'\r' || qb == b'\n' || qb == o_ch {
                            break;
                        }
                        if qb == c_ch {
                            // Note: in `\([^()\r\n]*\)`, `\)` matches a single `)` even if followed by `))`!
                            single_close_at = Some(q);
                            break;
                        }
                        q += 1;
                    }
                    let Some(qc) = single_close_at else {
                        return None;
                    };
                    p = qc + 1;
                    continue;
                }
                if b == c_ch {
                    if p == inner_s {
                        return None;
                    }
                    let mut c_end = p;
                    while c_end < seg_end && raw[c_end] == c_ch {
                        c_end += 1;
                    }
                    if c_end - p < 2 {
                        return None;
                    }
                    let bad_next = c_end < seg_end && !is_trail(c_end) && is_warning_disallowed_next(raw[c_end], c_ch);
                    if bad_next {
                        return None;
                    }
                    return Some((inner_s, p, c_end));
                }
                p += 1;
            }
            None
        };

        let mut matched_cand = try_scan_from(o_end);
        if matched_cand.is_none() && (o_end - i) >= 3 {
            matched_cand = try_scan_from(o_end - 1);
        }

        let Some((m_s2, m_e2, m_e)) = matched_cand else {
            i = o_end;
            continue;
        };

        let m_s = i;
        i = m_e; // non-overlapping regex `finditer` semantics!

        let inner_mask_opt = mask_opt.map(|m| &m[(m_s2 - seg_start)..(m_e2 - seg_start)]);
        let has_lead = hspace_len_at(raw, m_s2, m_e2, eff_cp) > 0;
        let has_trail = hspace_len_ending_at_safe(raw, m_e2, m_s2, eff_cp, inner_mask_opt) > 0;
        if has_lead && has_trail {
            continue;
        }
        if is_whitespace_only(raw, m_s2, m_e2, eff_cp) {
            continue;
        }
        let real_inner = &raw[m_s2..m_e2];
        // Bounded 96-byte prefix/suffix window is 100% sufficient for `"key": ` / `제123조` / ` void`!
        // Note: JSON key `"..." : ` could have a slightly longer key name, so pass `&raw[seg_start..m_s]` directly as a ZERO-COPY `&[u8]` slice!
        // In Rust, `&raw[seg_start..m_s]` is an O(1) 16-byte fat pointer (zero heap copy!), AND `has_json_key_prefix` / `has_legal_article_prefix` / `is_cpp_attr_decl` only scan from the boundary until mismatch!
        if is_exempt_code_or_legal_warning(real_inner, &raw[seg_start..m_s], &raw[m_e..seg_end], is_brack) {
            continue;
        }

        if !index_ready {
            index_ready = true;
            if !matched_spans.is_empty() {
                let mut same_ranges: Vec<(usize, usize)> = matched_spans
                    .iter()
                    .filter(|s| (s.flag & flag_mask) != 0)
                    .map(|s| (s.o_start, s.c_end))
                    .collect();
                same_ranges.sort_unstable_by_key(|r| (r.0, r.1));
                same_starts.reserve(same_ranges.len());
                same_ends.reserve(same_ranges.len());
                for &(s, e) in &same_ranges {
                    same_starts.push(s);
                    same_ends.push(e);
                }
                same_starts.dedup();
                same_ends.sort_unstable();
                same_ends.dedup();
                pareto_ranges.reserve(same_ranges.len());
                let mut min_end_seen = usize::MAX;
                for &(s, e) in same_ranges.iter().rev() {
                    if e < min_end_seen {
                        pareto_ranges.push((s, e));
                        min_end_seen = e;
                    }
                }
                pareto_ranges.reverse();
            }
        }
        while pareto_cursor < pareto_ranges.len() && pareto_ranges[pareto_cursor].0 < m_s {
            pareto_cursor += 1;
        }
        let contains_valid = pareto_cursor < pareto_ranges.len() && pareto_ranges[pareto_cursor].1 <= m_e;
        let hits_valid = contains_valid
            || same_starts.binary_search(&m_s).is_ok()
            || same_ends.binary_search(&m_e).is_ok();
        if !hits_valid && m_e > m_s {
            out.push(WarningSpan {
                start: m_s,
                len: m_e - m_s,
            });
        }
    }
}

/// Zero-allocation workspace variant reusing `ws.warn_trail_mask` even on DBCS codepages.
#[inline]
pub fn find_missing_space_warnings_ws_into(
    ws: &mut ParseWorkspace,
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    matched_spans: &[Span],
    eff_cp: u32,
    mask: u8,
    out: &mut Vec<WarningSpan>,
) {
    out.clear();
    let has_lp2 = (mask & MARKER_MASK_LP2) != 0;
    let has_lb2 = (mask & MARKER_MASK_LB2) != 0;
    if (!has_lp2 && !has_lb2) || seg_end <= seg_start + 3 {
        return;
    }
    build_dbcs_trail_mask(raw, seg_start, seg_end, eff_cp, &mut ws.warn_trail_mask);
    if has_lp2 {
        collect_bracket_kind_warnings(raw, seg_start, seg_end, eff_cp, &ws.warn_trail_mask, matched_spans, false, out);
    }
    if has_lb2 {
        collect_bracket_kind_warnings(raw, seg_start, seg_end, eff_cp, &ws.warn_trail_mask, matched_spans, true, out);
    }
}

/// Reusable-buffer pre-masked warning collector (zero per-line `Vec` heap allocation).
#[inline]
pub fn find_missing_space_warnings_into_with_mask(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    matched_spans: &[Span],
    eff_cp: u32,
    mask: u8,
    out: &mut Vec<WarningSpan>,
) {
    out.clear();
    let has_lp2 = (mask & MARKER_MASK_LP2) != 0;
    let has_lb2 = (mask & MARKER_MASK_LB2) != 0;
    if (!has_lp2 && !has_lb2) || seg_end <= seg_start + 3 {
        return;
    }
    let mut trail_mask = Vec::new();
    build_dbcs_trail_mask(raw, seg_start, seg_end, eff_cp, &mut trail_mask);

    if has_lp2 {
        collect_bracket_kind_warnings(raw, seg_start, seg_end, eff_cp, &trail_mask, matched_spans, false, out);
    }
    if has_lb2 {
        collect_bracket_kind_warnings(raw, seg_start, seg_end, eff_cp, &trail_mask, matched_spans, true, out);
    }
}

/// Pre-masked variant avoiding redundant `((` / `[[` scans on lines already classified by `scan_marker_mask_swar`.
#[inline]
pub fn find_missing_space_warnings_with_mask(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    matched_spans: &[Span],
    eff_cp: u32,
    mask: u8,
) -> Vec<WarningSpan> {
    let mut out = Vec::new();
    find_missing_space_warnings_into_with_mask(raw, seg_start, seg_end, matched_spans, eff_cp, mask, &mut out);
    out
}

pub fn find_missing_space_warnings(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    matched_spans: &[Span],
    eff_cp: u32,
) -> Vec<WarningSpan> {
    if seg_end <= seg_start + 3 {
        return Vec::new();
    }
    let mask = scan_marker_mask_swar(&raw[seg_start..seg_end]);
    find_missing_space_warnings_with_mask(raw, seg_start, seg_end, matched_spans, eff_cp, mask)
}

// ===========================================================================
// Interval Sweeper (`spans_to_runs`), `parse_runs`, and Plain Marker Stripper
// ===========================================================================

#[derive(Debug, Clone, Copy)]
pub struct RevealContext {
    pub span_line: isize,
    pub active_line: isize,
    pub caret_pos: isize,
    pub sel_start: isize,
    pub sel_end: isize,
    pub reveal_mode: RevealMode,
}

#[inline]
pub fn should_reveal_span(o_start: usize, c_end: usize, ctx: RevealContext) -> bool {
    match ctx.reveal_mode {
        RevealMode::Never => false,
        RevealMode::Always => true,
        RevealMode::Line => ctx.active_line >= 0 && ctx.span_line == ctx.active_line,
        RevealMode::Smart => {
            if ctx.caret_pos >= 0 {
                let cp = ctx.caret_pos as usize;
                if o_start < cp && cp < c_end {
                    return true;
                }
            }
            if ctx.sel_start != ctx.sel_end && ctx.sel_start >= 0 && ctx.sel_end >= 0 {
                let (s_lo, s_hi) = if ctx.sel_start < ctx.sel_end {
                    (ctx.sel_start as usize, ctx.sel_end as usize)
                } else {
                    (ctx.sel_end as usize, ctx.sel_start as usize)
                };
                if s_lo < c_end && s_hi > o_start {
                    return true;
                }
            }
            false
        }
    }
}

#[inline]
pub fn append_coalesced_run(runs: &mut Vec<StyleRun>, start: usize, len: usize, style: u8) {
    if len == 0 {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.style == style && last.start + last.len == start {
            last.len += len;
            return;
        }
    }
    runs.push(StyleRun { start, len, style });
}

pub fn spans_to_runs(
    seg_start: usize,
    seg_end: usize,
    spans: &[Span],
    ctx: RevealContext,
    out: &mut Vec<StyleRun>,
) {
    if seg_end <= seg_start {
        return;
    }
    if spans.is_empty() {
        append_coalesced_run(out, seg_start, seg_end - seg_start, STYLE_DEFAULT_TEXT);
        return;
    }
    if spans.len() == 1 {
        let sp = spans[0];
        let m_st = if should_reveal_span(sp.o_start, sp.c_end, ctx) {
            STYLE_DIM_MARKER
        } else {
            STYLE_HIDDEN
        };
        let b_st = bitmask_to_style(sp.flag);
        append_coalesced_run(out, seg_start, sp.o_start.saturating_sub(seg_start), STYLE_DEFAULT_TEXT);
        append_coalesced_run(out, sp.o_start, sp.o_end.saturating_sub(sp.o_start), m_st);
        append_coalesced_run(out, sp.o_end, sp.c_start.saturating_sub(sp.o_end), b_st);
        append_coalesced_run(out, sp.c_start, sp.c_end.saturating_sub(sp.c_start), m_st);
        append_coalesced_run(out, sp.c_end, seg_end.saturating_sub(sp.c_end), STYLE_DEFAULT_TEXT);
        return;
    }

    let mut sorted_spans = spans.to_vec();
    sorted_spans.sort_by(|a, b| a.o_start.cmp(&b.o_start).then_with(|| b.c_end.cmp(&a.c_end)));

    let mut pts = Vec::with_capacity(sorted_spans.len() * 4 + 2);
    pts.push(seg_start);
    pts.push(seg_end);
    for sp in &sorted_spans {
        pts.push(sp.o_start);
        pts.push(sp.o_end);
        pts.push(sp.c_start);
        pts.push(sp.c_end);
    }
    pts.sort_unstable();
    pts.dedup();
    if pts.len() < 2 {
        return;
    }

    let num_intervals = pts.len() - 1;
    let mut interval_flags = vec![FLAG_NONE; num_intervals];

    if sorted_spans.len() <= 32 {
        for sp in &sorted_spans {
            let i_os = pts.partition_point(|&p| p < sp.o_start);
            let i_oe = pts.partition_point(|&p| p < sp.o_end);
            let i_cs = pts.partition_point(|&p| p < sp.c_start);
            let i_ce = pts.partition_point(|&p| p < sp.c_end);
            let m_fl = if should_reveal_span(sp.o_start, sp.c_end, ctx) {
                FLAG_DIM_REVEAL
            } else {
                FLAG_HIDDEN
            };
            for f in &mut interval_flags[i_os..i_oe] {
                *f = m_fl;
            }
            for f in &mut interval_flags[i_cs..i_ce] {
                *f = m_fl;
            }
            let color_bits = sp.flag & (FLAG_BLUE | FLAG_RED);
            let addon_bits = sp.flag & (FLAG_LARGE_UL | FLAG_BOLD);
            for cur in &mut interval_flags[i_oe..i_cs] {
                if *cur == FLAG_HIDDEN || *cur == FLAG_DIM_REVEAL {
                    continue;
                }
                if color_bits != 0 {
                    *cur = (*cur & !(FLAG_BLUE | FLAG_RED)) | color_bits;
                }
                *cur |= addon_bits;
            }
        }
    } else {
        // O(S log S + M) sweep for deep/dense spans (eliminates O(S^2) interval loop)
        let mut marker_at = vec![0u8; num_intervals];
        let mut large_diff = vec![0i32; num_intervals + 1];
        let mut bold_diff = vec![0i32; num_intervals + 1];
        let mut color_push: Vec<Vec<(usize, u8)>> = vec![Vec::new(); num_intervals + 1];
        let mut color_pop: Vec<Vec<usize>> = vec![Vec::new(); num_intervals + 1];

        for (sp_id, sp) in sorted_spans.iter().enumerate() {
            let i_os = pts.partition_point(|&p| p < sp.o_start);
            let i_oe = pts.partition_point(|&p| p < sp.o_end);
            let i_cs = pts.partition_point(|&p| p < sp.c_start);
            let i_ce = pts.partition_point(|&p| p < sp.c_end);
            let m_fl = if should_reveal_span(sp.o_start, sp.c_end, ctx) {
                FLAG_DIM_REVEAL
            } else {
                FLAG_HIDDEN
            };
            for m in &mut marker_at[i_os..i_oe] {
                *m = m_fl;
            }
            for m in &mut marker_at[i_cs..i_ce] {
                *m = m_fl;
            }
            if i_oe < i_cs {
                if (sp.flag & FLAG_LARGE_UL) != 0 {
                    large_diff[i_oe] += 1;
                    large_diff[i_cs] -= 1;
                }
                if (sp.flag & FLAG_BOLD) != 0 {
                    bold_diff[i_oe] += 1;
                    bold_diff[i_cs] -= 1;
                }
                let cb = sp.flag & (FLAG_BLUE | FLAG_RED);
                if cb != 0 {
                    color_push[i_oe].push((sp_id, cb));
                    color_pop[i_cs].push(sp_id);
                }
            }
        }

        let mut cur_large = 0i32;
        let mut cur_bold = 0i32;
        let mut active_color = vec![0u8; sorted_spans.len()];
        let mut color_alive = vec![false; sorted_spans.len()];
        let mut color_stack: Vec<usize> = Vec::new();

        for k in 0..num_intervals {
            cur_large += large_diff[k];
            cur_bold += bold_diff[k];
            for &dead in &color_pop[k] {
                color_alive[dead] = false;
            }
            for &(nid, cb) in &color_push[k] {
                color_alive[nid] = true;
                active_color[nid] = cb;
                color_stack.push(nid);
            }
            if marker_at[k] != 0 {
                interval_flags[k] = marker_at[k];
                continue;
            }
            while color_stack.last().is_some_and(|&id| !color_alive[id]) {
                color_stack.pop();
            }
            let mut fl = color_stack.last().map_or(FLAG_NONE, |&id| active_color[id]);
            if cur_large > 0 {
                fl |= FLAG_LARGE_UL;
            }
            if cur_bold > 0 {
                fl |= FLAG_BOLD;
            }
            interval_flags[k] = fl;
        }
    }

    for k in 0..num_intervals {
        let s = pts[k];
        let e = pts[k + 1];
        if e > s {
            append_coalesced_run(out, s, e - s, bitmask_to_style(interval_flags[k]));
        }
    }
}

/// Directly fills a contiguous byte buffer `style_buf` of length `seg_end - seg_start` for single-call `SCI_SETSTYLINGEX`!
pub fn write_runs_to_style_buffer(seg_start: usize, seg_end: usize, runs: &[StyleRun], style_buf: &mut Vec<u8>) {
    let total = seg_end.saturating_sub(seg_start);
    style_buf.clear();
    style_buf.resize(total, STYLE_DEFAULT_TEXT);
    for r in runs {
        let rs = r.start.max(seg_start);
        let re = (r.start + r.len).min(seg_end);
        if re > rs {
            style_buf[rs - seg_start..re - seg_start].fill(r.style);
        }
    }
}

pub fn parse_multiline_paragraphs(raw: &[u8], eff_cp: u32) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut para_start: Option<usize> = None;
    let mut para_end = 0usize;

    for (_, l_s, l_ce, _) in LineIter::new(raw) {
        if is_whitespace_only(raw, l_s, l_ce, eff_cp) {
            if let Some(ps) = para_start {
                if para_end > ps {
                    spans.extend(parse_segment(raw, ps, para_end, eff_cp));
                }
                para_start = None;
            }
        } else {
            if para_start.is_none() {
                para_start = Some(l_s);
            }
            para_end = l_ce;
        }
    }
    if let Some(ps) = para_start {
        if para_end > ps {
            spans.extend(parse_segment(raw, ps, para_end, eff_cp));
        }
    }
    spans
}

pub fn parse_runs(
    raw: &[u8],
    multiline: bool,
    active_line: isize,
    reveal_mode: RevealMode,
    caret_pos: isize,
    sel_start: isize,
    sel_end: isize,
    eff_cp: u32,
) -> Vec<StyleRun> {
    if raw.is_empty() {
        return Vec::new();
    }
    if !has_any_marker_candidate(raw) {
        return vec![StyleRun {
            start: 0,
            len: raw.len(),
            style: STYLE_DEFAULT_TEXT,
        }];
    }
    let mut out = Vec::new();
    if multiline {
        let spans = parse_multiline_paragraphs(raw, eff_cp);
        let eff_mode = if reveal_mode == RevealMode::Line {
            RevealMode::Smart
        } else {
            reveal_mode
        };
        let ctx = RevealContext {
            span_line: 0,
            active_line,
            caret_pos,
            sel_start,
            sel_end,
            reveal_mode: eff_mode,
        };
        spans_to_runs(0, raw.len(), &spans, ctx, &mut out);
        return out;
    }

    for (line_no, l_start, l_ce, l_next) in LineIter::new(raw) {
        let spans = if l_ce > l_start {
            parse_segment(raw, l_start, l_ce, eff_cp)
        } else {
            Vec::new()
        };
        let ctx = RevealContext {
            span_line: line_no as isize,
            active_line,
            caret_pos,
            sel_start,
            sel_end,
            reveal_mode,
        };
        spans_to_runs(l_start, l_next, &spans, ctx, &mut out);
    }
    out
}

/// Appends `line_bytes` (`raw[l_start..l_next)`) with all `rel_spans` delimiter intervals stripped,
/// without allocating intermediate `StyleRun` vectors!
#[inline]
pub fn append_line_stripped_from_rel_spans(
    line_bytes: &[u8],
    rel_spans: &[Span],
    out_bytes: &mut Vec<u8>,
    cuts_scratch: &mut Vec<(usize, usize)>,
) {
    if rel_spans.is_empty() {
        out_bytes.extend_from_slice(line_bytes);
        return;
    }
    if rel_spans.len() == 1 {
        let sp = rel_spans[0];
        let n = line_bytes.len();
        let os = sp.o_start.min(n);
        let oe = sp.o_end.clamp(os, n);
        let cs = sp.c_start.clamp(oe, n);
        let ce = sp.c_end.clamp(cs, n);
        out_bytes.extend_from_slice(&line_bytes[..os]);
        out_bytes.extend_from_slice(&line_bytes[oe..cs]);
        out_bytes.extend_from_slice(&line_bytes[ce..]);
        return;
    }
    cuts_scratch.clear();
    for sp in rel_spans {
        if sp.o_end > sp.o_start {
            cuts_scratch.push((sp.o_start, sp.o_end));
        }
        if sp.c_end > sp.c_start {
            cuts_scratch.push((sp.c_start, sp.c_end));
        }
    }
    cuts_scratch.sort_unstable_by_key(|c| c.0);
    let n = line_bytes.len();
    let mut cur = 0usize;
    for &(sc, ec) in cuts_scratch.iter() {
        let s = sc.min(n);
        if s > cur {
            out_bytes.extend_from_slice(&line_bytes[cur..s]);
        }
        cur = cur.max(ec.min(n));
    }
    if cur < n {
        out_bytes.extend_from_slice(&line_bytes[cur..]);
    }
}

/// Fast streaming plain-text marker stripper (`Ctrl+Alt+6`) that avoids building intermediate `Vec<StyleRun>`.
pub fn strip_plain_bytes_fast(raw: &[u8], multiline: bool, eff_cp: u32) -> Vec<u8> {
    if raw.is_empty() {
        return Vec::new();
    }
    if !has_any_marker_candidate(raw) {
        return raw.to_vec();
    }
    if multiline {
        let mut spans = parse_multiline_paragraphs(raw, eff_cp);
        if spans.is_empty() {
            return raw.to_vec();
        }
        let mut cuts = Vec::with_capacity(spans.len() * 2);
        for sp in spans.drain(..) {
            if sp.o_end > sp.o_start {
                cuts.push((sp.o_start, sp.o_end));
            }
            if sp.c_end > sp.c_start {
                cuts.push((sp.c_start, sp.c_end));
            }
        }
        cuts.sort_unstable_by_key(|c| c.0);
        let mut out = Vec::with_capacity(raw.len());
        let mut cur = 0usize;
        for (sc, ec) in cuts {
            if sc > cur {
                out.extend_from_slice(&raw[cur..sc]);
            }
            cur = cur.max(ec);
        }
        if cur < raw.len() {
            out.extend_from_slice(&raw[cur..]);
        }
        return out;
    }

    let mut out = Vec::with_capacity(raw.len());
    let mut spans_scratch: Vec<Span> = Vec::with_capacity(8);
    let mut cuts_scratch: Vec<(usize, usize)> = Vec::with_capacity(16);
    let mut copy_cursor = 0usize;

    for (_, l_start, l_ce, _) in LineIter::new(raw) {
        if l_ce <= l_start + 1 {
            continue;
        }
        let mask = scan_marker_mask_swar(&raw[l_start..l_ce]);
        if mask == 0 {
            continue;
        }
        parse_segment_into_with_mask(raw, l_start, l_ce, eff_cp, mask, &mut spans_scratch);
        if spans_scratch.is_empty() {
            continue;
        }
        if spans_scratch.len() == 1 {
            let sp = spans_scratch[0];
            if sp.o_start > copy_cursor {
                out.extend_from_slice(&raw[copy_cursor..sp.o_start]);
            }
            if sp.c_start > sp.o_end {
                out.extend_from_slice(&raw[sp.o_end..sp.c_start]);
            }
            copy_cursor = sp.c_end;
        } else {
            cuts_scratch.clear();
            for sp in &spans_scratch {
                if sp.o_end > sp.o_start {
                    cuts_scratch.push((sp.o_start, sp.o_end));
                }
                if sp.c_end > sp.c_start {
                    cuts_scratch.push((sp.c_start, sp.c_end));
                }
            }
            cuts_scratch.sort_unstable_by_key(|c| c.0);
            for &(sc, ec) in &cuts_scratch {
                if sc > copy_cursor {
                    out.extend_from_slice(&raw[copy_cursor..sc]);
                }
                copy_cursor = copy_cursor.max(ec);
            }
        }
    }
    if copy_cursor < raw.len() {
        out.extend_from_slice(&raw[copy_cursor..]);
    }
    out
}

pub fn build_stripped_bytes_and_runs(raw: &[u8], multiline: bool, eff_cp: u32) -> (Vec<u8>, Vec<StyleRun>) {
    let runs = parse_runs(raw, multiline, -1, RevealMode::Never, -1, -1, -1, eff_cp);
    let mut out_bytes = Vec::with_capacity(raw.len());
    let mut new_runs = Vec::new();
    let mut out_pos = 0usize;

    for r in runs {
        if r.style == STYLE_HIDDEN {
            continue;
        }
        out_bytes.extend_from_slice(&raw[r.start..r.start + r.len]);
        append_coalesced_run(&mut new_runs, out_pos, r.len, r.style);
        out_pos += r.len;
    }
    (out_bytes, new_runs)
}

pub fn map_offset_after_strip(raw: &[u8], pos: usize, multiline: bool, eff_cp: u32) -> usize {
    if pos == 0 || raw.is_empty() {
        return 0;
    }
    let runs = parse_runs(raw, multiline, -1, RevealMode::Never, -1, -1, -1, eff_cp);
    let mut removed_before = 0usize;
    for r in runs {
        if r.start >= pos {
            break;
        }
        if r.style == STYLE_HIDDEN {
            let end = (r.start + r.len).min(pos);
            removed_before += end.saturating_sub(r.start);
        }
    }
    pos.saturating_sub(removed_before)
}

#[inline]
pub(crate) fn should_use_fast_direct(len: usize, eff_cp: u32) -> bool {
    len <= 512 && !is_dbcs_codepage(eff_cp)
}
