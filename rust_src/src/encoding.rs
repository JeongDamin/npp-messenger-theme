//! Byte-level UTF-8 & CJK DBCS (`CP949`, `CP932`, `CP936`, `CP950`) encoding, horizontal whitespace,
//! character-boundary snapping, and strict `\r\n` | `\n` | `\r` line splitting.

#[inline]
pub const fn is_dbcs_codepage(cp: u32) -> bool {
    matches!(cp, 949 | 932 | 936 | 950)
}

#[inline]
pub fn resolve_effective_codepage(cp: u32, system_acp: u32) -> u32 {
    if cp == 0 {
        if system_acp > 0 { system_acp } else { 65001 }
    } else {
        cp
    }
}

#[inline]
pub const fn is_dbcs_pair(b0: u8, b1: u8, cp: u32) -> bool {
    match cp {
        949 => {
            (b0 >= 0x81 && b0 <= 0xFE)
                && ((b1 >= 0x41 && b1 <= 0x5A)
                    || (b1 >= 0x61 && b1 <= 0x7A)
                    || (b1 >= 0x81 && b1 <= 0xFE))
        }
        932 => {
            ((b0 >= 0x81 && b0 <= 0x9F) || (b0 >= 0xE0 && b0 <= 0xFC))
                && ((b1 >= 0x40 && b1 <= 0x7E) || (b1 >= 0x80 && b1 <= 0xFC))
        }
        936 => {
            (b0 >= 0x81 && b0 <= 0xFE)
                && ((b1 >= 0x40 && b1 <= 0x7E) || (b1 >= 0x80 && b1 <= 0xFE))
        }
        950 => {
            (b0 >= 0x81 && b0 <= 0xFE)
                && ((b1 >= 0x40 && b1 <= 0x7E) || (b1 >= 0xA1 && b1 <= 0xFE))
        }
        _ => false,
    }
}

#[inline]
pub fn dbcs_char_len_at(raw: &[u8], pos: usize, seg_end: usize, cp: u32) -> usize {
    if pos >= seg_end {
        return 0;
    }
    if pos + 1 < seg_end && is_dbcs_pair(raw[pos], raw[pos + 1], cp) {
        2
    } else {
        1
    }
}

#[inline]
pub fn char_len_at(raw: &[u8], pos: usize, seg_end: usize, eff_cp: u32) -> usize {
    if pos >= seg_end {
        return 0;
    }
    if is_dbcs_codepage(eff_cp) {
        return dbcs_char_len_at(raw, pos, seg_end, eff_cp);
    }
    let b0 = raw[pos];
    if b0 < 0x80 {
        return 1;
    }
    if eff_cp == 65001 {
        if (0xC2..=0xDF).contains(&b0) && pos + 2 <= seg_end {
            if (0x80..=0xBF).contains(&raw[pos + 1]) {
                return 2;
            }
        } else if (0xE0..=0xEF).contains(&b0) && pos + 3 <= seg_end {
            if (0x80..=0xBF).contains(&raw[pos + 1]) && (0x80..=0xBF).contains(&raw[pos + 2]) {
                return 3;
            }
        } else if (0xF0..=0xF4).contains(&b0) && pos + 4 <= seg_end {
            if (0x80..=0xBF).contains(&raw[pos + 1])
                && (0x80..=0xBF).contains(&raw[pos + 2])
                && (0x80..=0xBF).contains(&raw[pos + 3])
            {
                return 4;
            }
        }
    }
    1
}

/// Builds a per-byte trail-byte mask for `[seg_start..seg_end]` when `eff_cp` is DBCS.
/// `trail_mask[pos - seg_start] == true` iff `pos` is the second byte of a valid 2-byte DBCS character!
/// Guarantees backward lookups (`pos - 1`, `end_pos - 2`) NEVER misinterpret a DBCS trail byte as ASCII!
pub fn build_dbcs_trail_mask(raw: &[u8], seg_start: usize, seg_end: usize, eff_cp: u32, out: &mut Vec<bool>) {
    out.clear();
    if !is_dbcs_codepage(eff_cp) || seg_end <= seg_start {
        return;
    }
    let len = seg_end - seg_start;
    out.resize(len, false);
    let mut p = seg_start;
    while p < seg_end {
        if p + 1 < seg_end && is_dbcs_pair(raw[p], raw[p + 1], eff_cp) {
            out[p + 1 - seg_start] = true;
            p += 2;
        } else {
            p += 1;
        }
    }
}

#[inline]
fn is_utf8_extra_hspace_3b(b0: u8, b1: u8, b2: u8) -> bool {
    if b0 == 0xE3 && b1 == 0x80 && b2 == 0x80 {
        return true; // U+3000 IDEOGRAPHIC SPACE
    }
    if b0 == 0xE2 {
        if b1 == 0x80 && ((0x80..=0x8A).contains(&b2) || b2 == 0xAF) {
            return true; // U+2000..=U+200A, U+202F
        }
        if b1 == 0x81 && b2 == 0x9F {
            return true; // U+205F
        }
    }
    false
}

/// Forward horizontal whitespace byte length at `pos` (`0` if not horizontal whitespace).
/// Supports UTF-8 (`65001`), CP949 (`0xA1A1`), CP936 (`0xA1A1`), CP932 (`0x8140`), CP950 (`0xA140`), and SBCS.
#[inline]
pub fn hspace_len_at(raw: &[u8], pos: usize, seg_end: usize, eff_cp: u32) -> usize {
    if pos >= seg_end {
        return 0;
    }
    let b0 = raw[pos];
    if b0 == b' ' || b0 == b'\t' {
        return 1;
    }
    match eff_cp {
        65001 => {
            if b0 == 0xC2 && pos + 2 <= seg_end && raw[pos + 1] == 0xA0 {
                return 2;
            }
            if (b0 == 0xE2 || b0 == 0xE3)
                && pos + 3 <= seg_end
                && is_utf8_extra_hspace_3b(b0, raw[pos + 1], raw[pos + 2])
            {
                return 3;
            }
            0
        }
        949 | 936 => {
            if b0 == 0xA1 && pos + 2 <= seg_end && raw[pos + 1] == 0xA1 {
                2
            } else {
                0
            }
        }
        932 => {
            if b0 == 0x81 && pos + 2 <= seg_end && raw[pos + 1] == 0x40 {
                2
            } else {
                0
            }
        }
        950 => {
            if b0 == 0xA1 && pos + 2 <= seg_end && raw[pos + 1] == 0x40 {
                2
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// Backward horizontal whitespace byte length ending at `end_pos`, DBCS trail-byte safe when `dbcs_trail` is provided.
#[inline]
pub fn hspace_len_ending_at_safe(
    raw: &[u8],
    end_pos: usize,
    seg_start: usize,
    eff_cp: u32,
    dbcs_trail: Option<&[bool]>,
) -> usize {
    if end_pos <= seg_start {
        return 0;
    }
    let prev_idx = end_pos - 1;
    let prev_is_trail = dbcs_trail
        .and_then(|m| m.get(prev_idx - seg_start).copied())
        .unwrap_or(false);

    let prev1 = raw[prev_idx];
    if !prev_is_trail && (prev1 == b' ' || prev1 == b'\t') {
        return 1;
    }
    match eff_cp {
        65001 => {
            if end_pos >= seg_start + 2 && raw[end_pos - 2] == 0xC2 && raw[end_pos - 1] == 0xA0 {
                return 2;
            }
            if end_pos >= seg_start + 3
                && is_utf8_extra_hspace_3b(raw[end_pos - 3], raw[end_pos - 2], raw[end_pos - 1])
            {
                return 3;
            }
            0
        }
        949 | 936 => {
            if end_pos >= seg_start + 2 && raw[end_pos - 2] == 0xA1 && raw[end_pos - 1] == 0xA1 {
                let lead_is_trail = dbcs_trail
                    .and_then(|m| m.get(end_pos - 2 - seg_start).copied())
                    .unwrap_or(false);
                if !lead_is_trail { 2 } else { 0 }
            } else {
                0
            }
        }
        932 => {
            if end_pos >= seg_start + 2 && raw[end_pos - 2] == 0x81 && raw[end_pos - 1] == 0x40 {
                let lead_is_trail = dbcs_trail
                    .and_then(|m| m.get(end_pos - 2 - seg_start).copied())
                    .unwrap_or(false);
                if !lead_is_trail { 2 } else { 0 }
            } else {
                0
            }
        }
        950 => {
            if end_pos >= seg_start + 2 && raw[end_pos - 2] == 0xA1 && raw[end_pos - 1] == 0x40 {
                let lead_is_trail = dbcs_trail
                    .and_then(|m| m.get(end_pos - 2 - seg_start).copied())
                    .unwrap_or(false);
                if !lead_is_trail { 2 } else { 0 }
            } else {
                0
            }
        }
        _ => 0,
    }
}

#[inline]
pub fn hspace_len_ending_at(raw: &[u8], end_pos: usize, seg_start: usize, eff_cp: u32) -> usize {
    hspace_len_ending_at_safe(raw, end_pos, seg_start, eff_cp, None)
}

#[inline]
pub fn trim_hspace_bounds(raw: &[u8], start: usize, end: usize, eff_cp: u32) -> (usize, usize) {
    let mut s = start;
    while s < end {
        let wl = hspace_len_at(raw, s, end, eff_cp);
        if wl == 0 {
            break;
        }
        s += wl;
    }
    let mut e = end;
    if is_dbcs_codepage(eff_cp) && e > s {
        let mut mask = Vec::new();
        build_dbcs_trail_mask(raw, s, e, eff_cp, &mut mask);
        while e > s {
            let wl = hspace_len_ending_at_safe(raw, e, s, eff_cp, Some(&mask));
            if wl == 0 {
                break;
            }
            e -= wl;
        }
    } else {
        while e > s {
            let wl = hspace_len_ending_at(raw, e, s, eff_cp);
            if wl == 0 {
                break;
            }
            e -= wl;
        }
    }
    (s, e)
}

#[inline]
pub fn is_whitespace_only(raw: &[u8], start: usize, end: usize, eff_cp: u32) -> bool {
    if start >= end {
        return true;
    }
    let mut i = start;
    while i < end {
        let wl = hspace_len_at(raw, i, end, eff_cp);
        if wl > 0 {
            i += wl;
            continue;
        }
        let b = raw[i];
        if b == b'\r' || b == b'\n' {
            i += 1;
            continue;
        }
        return false;
    }
    true
}

#[inline]
pub fn split_line_ending_bytes(line: &[u8]) -> (&[u8], &[u8]) {
    let n = line.len();
    if n >= 2 && line[n - 2] == b'\r' && line[n - 1] == b'\n' {
        (&line[..n - 2], &line[n - 2..])
    } else if n >= 1 && (line[n - 1] == b'\n' || line[n - 1] == b'\r') {
        (&line[..n - 1], &line[n - 1..])
    } else {
        (line, &[])
    }
}

/// Splits raw bytes strictly on `\r\n`, `\n`, or standalone `\r` (100% matching Scintilla 5's line model).
/// Yields `(line_no, line_start, content_end, next_line_start)` including each line's EOL in `[content_end..next_line_start]`.
pub struct LineIter<'a> {
    raw: &'a [u8],
    pos: usize,
    line_no: usize,
    done: bool,
}

impl<'a> LineIter<'a> {
    #[inline]
    pub fn new(raw: &'a [u8]) -> Self {
        Self {
            raw,
            pos: 0,
            line_no: 0,
            done: raw.is_empty(),
        }
    }
}

impl<'a> Iterator for LineIter<'a> {
    type Item = (usize, usize, usize, usize);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let n = self.raw.len();
        let start = self.pos;
        let ln = self.line_no;
        let mut p = start;
        // Single-branch SWAR 8-byte word fast-skip for `\r` (0x0D) and `\n` (0x0A) with tzcnt direct jump
        const LO: u64 = 0x0101_0101_0101_0101;
        const HI: u64 = 0x8080_8080_8080_8080;
        const CR_MASK: u64 = 0x0D0D_0D0D_0D0D_0D0D;
        const LF_MASK: u64 = 0x0A0A_0A0A_0A0A_0A0A;
        while p + 8 <= n {
            let chunk = u64::from_le_bytes([
                self.raw[p],
                self.raw[p + 1],
                self.raw[p + 2],
                self.raw[p + 3],
                self.raw[p + 4],
                self.raw[p + 5],
                self.raw[p + 6],
                self.raw[p + 7],
            ]);
            let v1 = chunk ^ CR_MASK;
            let v2 = chunk ^ LF_MASK;
            let hit = ((v1.wrapping_sub(LO) & !v1) | (v2.wrapping_sub(LO) & !v2)) & HI;
            if hit != 0 {
                p += (hit.trailing_zeros() >> 3) as usize;
                break;
            }
            p += 8;
        }
        while p < n {
            let b = self.raw[p];
            if b == b'\r' {
                let next_p = if p + 1 < n && self.raw[p + 1] == b'\n' { p + 2 } else { p + 1 };
                self.pos = next_p;
                self.line_no += 1;
                if next_p >= n {
                    self.done = true;
                }
                return Some((ln, start, p, next_p));
            }
            if b == b'\n' {
                let next_p = p + 1;
                self.pos = next_p;
                self.line_no += 1;
                if next_p >= n {
                    self.done = true;
                }
                return Some((ln, start, p, next_p));
            }
            p += 1;
        }
        self.pos = n;
        self.done = true;
        Some((ln, start, n, n))
    }
}

/// Splits a selection slice into line slices preserving trailing EOLs (`\r\n`, `\n`, `\r`), like `splitlines(True)`
/// WITHOUT splitting on `\x0b`, `\x0c`, `\x85`, `U+2028`, or `U+2029`!
pub fn split_lines_keep_ends(raw: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    for (_, s, _, next) in LineIter::new(raw) {
        out.push(&raw[s..next]);
    }
    out
}

/// Snaps an arbitrary byte offset inside `[seg_start..=seg_end]` to a valid UTF-8 or DBCS character boundary
/// (`prefer_left = true` snaps left for `sel_start` / caret; `prefer_left = false` snaps right for `sel_end`).
pub fn snap_offset_to_char_boundary(
    raw: &[u8],
    seg_start: usize,
    seg_end: usize,
    pos: usize,
    eff_cp: u32,
    prefer_left: bool,
) -> usize {
    let clamped = pos.clamp(seg_start, seg_end);
    if clamped == seg_start || clamped == seg_end {
        return clamped;
    }
    if eff_cp == 65001 {
        let mut back = 0usize;
        while back < 3 && clamped > seg_start + back && (raw[clamped - back] & 0xC0) == 0x80 {
            back += 1;
        }
        if (raw[clamped - back] & 0xC0) == 0x80 {
            return clamped; // malformed continuation bytes; leave untouched
        }
        let lead_pos = clamped - back;
        let clen = char_len_at(raw, lead_pos, seg_end, 65001);
        if clamped > lead_pos && clamped < lead_pos + clen {
            return if prefer_left { lead_pos } else { (lead_pos + clen).min(seg_end) };
        }
        return clamped;
    }
    if is_dbcs_codepage(eff_cp) {
        let mut p = seg_start;
        while p < clamped {
            let clen = dbcs_char_len_at(raw, p, seg_end, eff_cp);
            if p + clen > clamped {
                return if prefer_left { p } else { (p + clen).min(seg_end) };
            }
            p += clen;
        }
    }
    clamped
}

/// Recognizes list bullet / numbered prefixes at the start of `core_raw` across UTF-8 and DBCS (`CP949/936/932/950`):
/// `- `, `+ `, `* ` (not `**`), `• `, `· `, `※ `, and `1. ` / `12) ` followed by `>=1` ASCII space or tab.
pub fn split_list_bullet_prefix<'a>(core_raw: &'a [u8], preserve_indent: bool, eff_cp: u32) -> (&'a [u8], &'a [u8]) {
    if !preserve_indent || core_raw.is_empty() {
        return (&[], core_raw);
    }
    let mut marker_len = 0usize;
    let b0 = core_raw[0];
    if b0 == b'-' || b0 == b'+' {
        marker_len = 1;
    } else if b0 == b'*' && (core_raw.len() < 2 || core_raw[1] != b'*') {
        marker_len = 1;
    } else if b0.is_ascii_digit() {
        let mut d = 1usize;
        while d < 3 && d < core_raw.len() && core_raw[d].is_ascii_digit() {
            d += 1;
        }
        if d < core_raw.len() && (core_raw[d] == b'.' || core_raw[d] == b')') {
            marker_len = d + 1;
        }
    } else if eff_cp == 65001 {
        // UTF-8: '·' = C2 B7 (2B), '•' = E2 80 A2 (3B), '※' = E2 80 BB (3B)
        if core_raw.starts_with(&[0xC2, 0xB7]) {
            marker_len = 2;
        } else if core_raw.starts_with(&[0xE2, 0x80, 0xA2]) || core_raw.starts_with(&[0xE2, 0x80, 0xBB]) {
            marker_len = 3;
        }
    } else if matches!(eff_cp, 949 | 936) && core_raw.len() >= 2 {
        // CP949 & GBK/CP936: '·' = A1 A4, '※' = A1 D8 (CP949) / A1 F9 (CP936); check exact encoding mappings:
        // CP949: '·' (U+00B7) = A1 A4, '※' (U+203B) = A1 D8
        // CP936: '·' (U+00B7) = A1 A4, '•' (U+2022) = A1 A4, '※' (U+203B) = A1 F9
        let pair = (core_raw[0], core_raw[1]);
        if (eff_cp == 949 && matches!(pair, (0xA1, 0xA4) | (0xA1, 0xD8)))
            || (eff_cp == 936 && matches!(pair, (0xA1, 0xA4) | (0xA1, 0xF9)))
        {
            marker_len = 2;
        }
    } else if eff_cp == 932 && core_raw.len() >= 2 {
        // Shift-JIS: '・'/middle dot = 81 45, '※' = 81 A6
        if matches!((core_raw[0], core_raw[1]), (0x81, 0x45) | (0x81, 0xA6)) {
            marker_len = 2;
        }
    } else if eff_cp == 950 && core_raw.len() >= 2 {
        // Big5: '·' = A1 50, '•'/'‧' = A1 45, '※' = A1 B0
        if matches!((core_raw[0], core_raw[1]), (0xA1, 0x45) | (0xA1, 0x50) | (0xA1, 0xB0)) {
            marker_len = 2;
        }
    }

    if marker_len == 0 || marker_len >= core_raw.len() {
        return (&[], core_raw);
    }
    let mut ws_end = marker_len;
    while ws_end < core_raw.len() && (core_raw[ws_end] == b' ' || core_raw[ws_end] == b'\t') {
        ws_end += 1;
    }
    if ws_end == marker_len {
        return (&[], core_raw);
    }
    let rem = &core_raw[ws_end..];
    if is_whitespace_only(rem, 0, rem.len(), eff_cp) {
        return (&[], core_raw);
    }
    (&core_raw[..ws_end], rem)
}
