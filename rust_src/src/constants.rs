//! Core domain constants, Scintilla 5 / Notepad++ message IDs, and persistent `.ini` configuration.

pub const PLUGIN_VERSION: &str = "4.2.6";

pub const FLAG_NONE: u8 = 0;
pub const FLAG_BLUE: u8 = 1 << 0;
pub const FLAG_RED: u8 = 1 << 1;
pub const FLAG_LARGE_UL: u8 = 1 << 2;
pub const FLAG_BOLD: u8 = 1 << 3;
pub const FLAG_HIDDEN: u8 = 1 << 4;
pub const FLAG_DIM_REVEAL: u8 = 1 << 5;

pub const STYLE_DEFAULT_TEXT: u8 = 0;
pub const STYLE_BLUE: u8 = 61;
pub const STYLE_RED: u8 = 62;
pub const STYLE_BLUE_LARGE_UL: u8 = 63;
pub const STYLE_RED_LARGE_UL: u8 = 64;
pub const STYLE_BOLD: u8 = 65;
pub const STYLE_BLUE_BOLD: u8 = 66;
pub const STYLE_RED_BOLD: u8 = 67;
pub const STYLE_BLUE_LARGE_UL_BOLD: u8 = 68;
pub const STYLE_RED_LARGE_UL_BOLD: u8 = 69;
pub const STYLE_LARGE_UL: u8 = 70;
pub const STYLE_LARGE_UL_BOLD: u8 = 71;
pub const STYLE_HIDDEN: u8 = 72;
pub const STYLE_DIM_MARKER: u8 = 73;

pub const ALL_CUSTOM_STYLES: [u8; 13] = [
    STYLE_BLUE,
    STYLE_RED,
    STYLE_BLUE_LARGE_UL,
    STYLE_RED_LARGE_UL,
    STYLE_BOLD,
    STYLE_BLUE_BOLD,
    STYLE_RED_BOLD,
    STYLE_BLUE_LARGE_UL_BOLD,
    STYLE_RED_LARGE_UL_BOLD,
    STYLE_LARGE_UL,
    STYLE_LARGE_UL_BOLD,
    STYLE_HIDDEN,
    STYLE_DIM_MARKER,
];

#[inline]
pub const fn bitmask_to_style(flag: u8) -> u8 {
    match flag {
        FLAG_NONE => STYLE_DEFAULT_TEXT,
        FLAG_BLUE => STYLE_BLUE,
        FLAG_RED => STYLE_RED,
        x if x == (FLAG_BLUE | FLAG_LARGE_UL) => STYLE_BLUE_LARGE_UL,
        x if x == (FLAG_RED | FLAG_LARGE_UL) => STYLE_RED_LARGE_UL,
        FLAG_BOLD => STYLE_BOLD,
        x if x == (FLAG_BLUE | FLAG_BOLD) => STYLE_BLUE_BOLD,
        x if x == (FLAG_RED | FLAG_BOLD) => STYLE_RED_BOLD,
        x if x == (FLAG_BLUE | FLAG_LARGE_UL | FLAG_BOLD) => STYLE_BLUE_LARGE_UL_BOLD,
        x if x == (FLAG_RED | FLAG_LARGE_UL | FLAG_BOLD) => STYLE_RED_LARGE_UL_BOLD,
        FLAG_LARGE_UL => STYLE_LARGE_UL,
        x if x == (FLAG_LARGE_UL | FLAG_BOLD) => STYLE_LARGE_UL_BOLD,
        FLAG_HIDDEN => STYLE_HIDDEN,
        FLAG_DIM_REVEAL => STYLE_DIM_MARKER,
        _ => STYLE_DEFAULT_TEXT,
    }
}

pub const INDIC_SPACE_WARN_DEFAULT: usize = 21;
pub const INDIC_DOTS: isize = 10;

pub const LEGACY_LIGHT_BLUE_RGB: (u8, u8, u8) = (0, 74, 173);
pub const LEGACY_LIGHT_RED_RGB: (u8, u8, u8) = (212, 42, 32);
pub const LEGACY_DARK_RED_RGB: (u8, u8, u8) = (255, 92, 92);

/// Corporate Messenger Exact Blue (`#0000FF`) & Red (`#FF0000`)
pub const DEFAULT_LIGHT_BLUE_RGB: (u8, u8, u8) = (0, 0, 255);
pub const DEFAULT_LIGHT_RED_RGB: (u8, u8, u8) = (255, 0, 0);
pub const DEFAULT_LIGHT_DIM_RGB: (u8, u8, u8) = (115, 115, 115);

pub const DEFAULT_DARK_BLUE_RGB: (u8, u8, u8) = (102, 184, 255);
pub const DEFAULT_DARK_RED_RGB: (u8, u8, u8) = (255, 0, 0);
pub const DEFAULT_DARK_DIM_RGB: (u8, u8, u8) = (142, 150, 160);

pub const DEFAULT_WARN_AMBER_RGB: (u8, u8, u8) = (180, 83, 9);
pub const DEFAULT_MAX_AUTO_STYLE_BYTES: usize = 2 * 1024 * 1024; // 2 MiB

pub const BRACKET_STYLES: [(&[u8], &[u8], u8); 4] = [
    (b"((( ", b" )))", FLAG_BLUE | FLAG_LARGE_UL),
    (b"[[[ ", b" ]]]", FLAG_RED | FLAG_LARGE_UL),
    (b"(( ", b" ))", FLAG_BLUE),
    (b"[[ ", b" ]]", FLAG_RED),
];

#[inline]
pub fn flag_to_tokens(flag: u8) -> Option<(&'static [u8], &'static [u8])> {
    if flag == FLAG_BLUE {
        Some((b"(( ", b" ))"))
    } else if flag == FLAG_RED {
        Some((b"[[ ", b" ]]"))
    } else if flag == (FLAG_BLUE | FLAG_LARGE_UL) {
        Some((b"((( ", b" )))"))
    } else if flag == (FLAG_RED | FLAG_LARGE_UL) {
        Some((b"[[[ ", b" ]]]"))
    } else if flag == FLAG_BOLD {
        Some((b"**", b"**"))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealMode {
    Smart,
    Never,
    Line,
    Always,
}

impl RevealMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "never" | "hide" | "always_hide" => Self::Never,
            "line" | "active_line" => Self::Line,
            "always" | "show" | "always_show" => Self::Always,
            _ => Self::Smart,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Never => "never",
            Self::Line => "line",
            Self::Always => "always",
        }
    }

    pub const fn label_ko(self) -> &'static str {
        match self {
            Self::Smart => "스마트 숨김",
            Self::Never => "항상 숨김",
            Self::Line => "현재 줄 표시",
            Self::Always => "항상 표시",
        }
    }

    pub const fn next_cycle(self) -> Self {
        match self {
            Self::Smart => Self::Never,
            Self::Never => Self::Line,
            Self::Line => Self::Smart,
            Self::Always => Self::Smart,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConfig {
    pub enabled: bool,
    pub reveal_mode: RevealMode,
    pub large_font_delta: i32,
    pub warn_missing_space: bool,
    pub allow_multiline: bool,
    pub permanent_delete_markers: bool,
    pub auto_word_expand: bool,
    pub color_bold: bool,
    pub wcag_auto_adjust: bool,
    pub debug_log: bool,
    pub max_auto_style_bytes: usize,
    pub light_blue_rgb: (u8, u8, u8),
    pub light_red_rgb: (u8, u8, u8),
    pub light_dim_rgb: (u8, u8, u8),
    pub dark_blue_rgb: (u8, u8, u8),
    pub dark_red_rgb: (u8, u8, u8),
    pub dark_dim_rgb: (u8, u8, u8),
    pub warn_amber_rgb: (u8, u8, u8),
}

impl Default for PluginConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            reveal_mode: RevealMode::Smart,
            large_font_delta: 3,
            warn_missing_space: true,
            allow_multiline: false,
            permanent_delete_markers: false,
            auto_word_expand: true,
            color_bold: true,
            wcag_auto_adjust: false,
            debug_log: false,
            max_auto_style_bytes: DEFAULT_MAX_AUTO_STYLE_BYTES,
            light_blue_rgb: DEFAULT_LIGHT_BLUE_RGB,
            light_red_rgb: DEFAULT_LIGHT_RED_RGB,
            light_dim_rgb: DEFAULT_LIGHT_DIM_RGB,
            dark_blue_rgb: DEFAULT_DARK_BLUE_RGB,
            dark_red_rgb: DEFAULT_DARK_RED_RGB,
            dark_dim_rgb: DEFAULT_DARK_DIM_RGB,
            warn_amber_rgb: DEFAULT_WARN_AMBER_RGB,
        }
    }
}

fn parse_bool(val: &str, default: bool) -> bool {
    match val.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

pub fn parse_rgb(val: &str, default: (u8, u8, u8)) -> (u8, u8, u8) {
    let t = val.trim();
    let hex_opt = t
        .strip_prefix('#')
        .or_else(|| t.strip_prefix("0x"))
        .or_else(|| t.strip_prefix("0X"));
    if let Some(h) = hex_opt {
        if h.len() == 6 && h.is_ascii() {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&h[0..2], 16),
                u8::from_str_radix(&h[2..4], 16),
                u8::from_str_radix(&h[4..6], 16),
            ) {
                return (r, g, b);
            }
        }
    }
    let mut parts = t.split(',').map(|s| s.trim().parse::<u8>());
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(r)), Some(Ok(g)), Some(Ok(b)), None) => (r, g, b),
        _ => default,
    }
}

impl PluginConfig {
    pub fn from_ini_str(text: &str) -> Self {
        let mut cfg = Self::default();
        let clean = text.strip_prefix('\u{feff}').unwrap_or(text);
        let normalized = clean.replace("\r\n", "\n").replace('\r', "\n");
        let mut in_target_section = true;
        for raw_line in normalized.split('\n') {
            let line = raw_line.trim();
            let sec_head = line.split(';').next().unwrap_or(line).trim();
            if sec_head.eq_ignore_ascii_case("[MessengerTheme]") {
                in_target_section = true;
                continue;
            }
            if sec_head.starts_with('[') && sec_head.ends_with(']') {
                in_target_section = false;
                continue;
            }
            if !in_target_section || line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k_raw, v_raw)) = line.split_once('=') else {
                continue;
            };
            let key = k_raw.trim().to_ascii_lowercase();
            let val = v_raw.split(';').next().unwrap_or(v_raw).trim();
            match key.as_str() {
                "enabled" => cfg.enabled = parse_bool(val, cfg.enabled),
                "reveal_mode" => cfg.reveal_mode = RevealMode::parse(val),
                "large_font_delta" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.large_font_delta = n.clamp(1, 24);
                    }
                }
                "warn_missing_space" => cfg.warn_missing_space = parse_bool(val, cfg.warn_missing_space),
                "allow_multiline" => cfg.allow_multiline = parse_bool(val, cfg.allow_multiline),
                "permanent_delete_markers" => {
                    cfg.permanent_delete_markers = parse_bool(val, cfg.permanent_delete_markers)
                }
                "auto_word_expand" => cfg.auto_word_expand = parse_bool(val, cfg.auto_word_expand),
                "color_bold" => cfg.color_bold = parse_bool(val, cfg.color_bold),
                "wcag_auto_adjust" => cfg.wcag_auto_adjust = parse_bool(val, cfg.wcag_auto_adjust),
                "debug_log" => cfg.debug_log = parse_bool(val, cfg.debug_log),
                "max_auto_style_bytes" => {
                    if let Ok(n) = val.parse::<usize>() {
                        cfg.max_auto_style_bytes = n.max(65_536);
                    }
                }
                "light_blue_rgb" => cfg.light_blue_rgb = parse_rgb(val, cfg.light_blue_rgb),
                "light_red_rgb" => cfg.light_red_rgb = parse_rgb(val, cfg.light_red_rgb),
                "light_dim_rgb" => cfg.light_dim_rgb = parse_rgb(val, cfg.light_dim_rgb),
                "dark_blue_rgb" => cfg.dark_blue_rgb = parse_rgb(val, cfg.dark_blue_rgb),
                "dark_red_rgb" => cfg.dark_red_rgb = parse_rgb(val, cfg.dark_red_rgb),
                "dark_dim_rgb" => cfg.dark_dim_rgb = parse_rgb(val, cfg.dark_dim_rgb),
                "warn_amber_rgb" => cfg.warn_amber_rgb = parse_rgb(val, cfg.warn_amber_rgb),
                _ => {}
            }
        }
        cfg
    }

    /// Seamlessly upgrades pre-v4.2.5 auto-generated INI files that still hold the old built-in defaults
    /// (`0,74,173` / `212,42,32`) to the exact corporate messenger palette (`#0000FF` / `#FF0000`).
    pub fn migrate_pre_v425_defaults(&mut self, raw_ini_text: &str) -> bool {
        if (raw_ini_text.contains("v4.2.5") || raw_ini_text.contains("v4.2.6")) && raw_ini_text.contains("color_bold=") {
            return false;
        }
        let mut changed = !raw_ini_text.contains("color_bold=");
        if self.light_blue_rgb == LEGACY_LIGHT_BLUE_RGB {
            self.light_blue_rgb = DEFAULT_LIGHT_BLUE_RGB;
            changed = true;
        }
        if self.light_red_rgb == LEGACY_LIGHT_RED_RGB {
            self.light_red_rgb = DEFAULT_LIGHT_RED_RGB;
            changed = true;
        }
        if self.dark_red_rgb == LEGACY_DARK_RED_RGB {
            self.dark_red_rgb = DEFAULT_DARK_RED_RGB;
            changed = true;
        }
        changed
    }

    fn format_key_value(&self, key: &str) -> Option<String> {
        match key {
            "enabled" => Some(u8::from(self.enabled).to_string()),
            "reveal_mode" => Some(self.reveal_mode.as_str().to_string()),
            "large_font_delta" => Some(self.large_font_delta.to_string()),
            "warn_missing_space" => Some(u8::from(self.warn_missing_space).to_string()),
            "allow_multiline" => Some(u8::from(self.allow_multiline).to_string()),
            "permanent_delete_markers" => Some(u8::from(self.permanent_delete_markers).to_string()),
            "auto_word_expand" => Some(u8::from(self.auto_word_expand).to_string()),
            "color_bold" => Some(u8::from(self.color_bold).to_string()),
            "wcag_auto_adjust" => Some(u8::from(self.wcag_auto_adjust).to_string()),
            "debug_log" => Some(u8::from(self.debug_log).to_string()),
            "max_auto_style_bytes" => Some(self.max_auto_style_bytes.to_string()),
            "light_blue_rgb" => Some(format!("{},{},{}", self.light_blue_rgb.0, self.light_blue_rgb.1, self.light_blue_rgb.2)),
            "light_red_rgb" => Some(format!("{},{},{}", self.light_red_rgb.0, self.light_red_rgb.1, self.light_red_rgb.2)),
            "light_dim_rgb" => Some(format!("{},{},{}", self.light_dim_rgb.0, self.light_dim_rgb.1, self.light_dim_rgb.2)),
            "dark_blue_rgb" => Some(format!("{},{},{}", self.dark_blue_rgb.0, self.dark_blue_rgb.1, self.dark_blue_rgb.2)),
            "dark_red_rgb" => Some(format!("{},{},{}", self.dark_red_rgb.0, self.dark_red_rgb.1, self.dark_red_rgb.2)),
            "dark_dim_rgb" => Some(format!("{},{},{}", self.dark_dim_rgb.0, self.dark_dim_rgb.1, self.dark_dim_rgb.2)),
            "warn_amber_rgb" => Some(format!("{},{},{}", self.warn_amber_rgb.0, self.warn_amber_rgb.1, self.warn_amber_rgb.2)),
            _ => None,
        }
    }

    /// Updates known `key=value` lines in `existing` while preserving all user comments (`;` / `#`),
    /// inline comments, blank lines, and custom ordering. Appends any missing keys cleanly.
    pub fn update_ini_preserving_comments(&self, existing: &str) -> String {
        let clean = existing.strip_prefix('\u{feff}').unwrap_or(existing);
        if clean.trim().is_empty() {
            return self.to_ini_string();
        }
        let eol = if clean.contains("\r\n") {
            "\r\n"
        } else if clean.contains('\n') {
            "\n"
        } else if clean.contains('\r') {
            "\r"
        } else {
            "\r\n"
        };
        let known_keys: [&str; 18] = [
            "enabled",
            "reveal_mode",
            "large_font_delta",
            "warn_missing_space",
            "allow_multiline",
            "permanent_delete_markers",
            "auto_word_expand",
            "color_bold",
            "wcag_auto_adjust",
            "debug_log",
            "max_auto_style_bytes",
            "light_blue_rgb",
            "light_red_rgb",
            "light_dim_rgb",
            "dark_blue_rgb",
            "dark_red_rgb",
            "dark_dim_rgb",
            "warn_amber_rgb",
        ];
        let mut seen = [false; 18];
        let mut out_lines: Vec<String> = Vec::new();
        let mut has_section = false;
        let mut in_target_section = true;
        let mut target_insert_idx: Option<usize> = None;

        let normalized = clean.replace("\r\n", "\n").replace('\r', "\n");

        for raw_line in normalized.split('\n') {
            let line = raw_line;
            let trimmed = line.trim();
            if trimmed.starts_with("; Notepad++ 사내메신저 테마 (MessengerTheme v") {
                out_lines.push(format!(
                    "; Notepad++ 사내메신저 테마 (MessengerTheme v{PLUGIN_VERSION}) 설정 파일"
                ));
                continue;
            }
            let sec_head = trimmed.split(';').next().unwrap_or(trimmed).trim();
            if sec_head.eq_ignore_ascii_case("[MessengerTheme]") {
                has_section = true;
                in_target_section = true;
                out_lines.push(line.to_string());
                target_insert_idx = Some(out_lines.len());
                continue;
            }
            if sec_head.starts_with('[') && sec_head.ends_with(']') {
                if in_target_section && has_section {
                    target_insert_idx = Some(out_lines.len());
                }
                in_target_section = false;
                out_lines.push(line.to_string());
                continue;
            }
            if !in_target_section || trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                out_lines.push(line.to_string());
                continue;
            }
            if let Some(eq_idx) = line.find('=') {
                let lhs = &line[..eq_idx];
                let rhs = &line[eq_idx + 1..];
                let key_lc = lhs.trim().to_ascii_lowercase();
                if let Some(kidx) = known_keys.iter().position(|&k| k == key_lc) {
                    if let Some(new_val) = self.format_key_value(known_keys[kidx]) {
                        seen[kidx] = true;
                        let inline_comment = rhs.find(';').map(|ci| {
                            let mut ws_start = ci;
                            let rb = rhs.as_bytes();
                            while ws_start > 0 && matches!(rb[ws_start - 1], b' ' | b'\t') {
                                ws_start -= 1;
                            }
                            &rhs[ws_start..]
                        });
                        if let Some(ic) = inline_comment {
                            out_lines.push(format!("{lhs}={new_val}{ic}"));
                        } else {
                            out_lines.push(format!("{lhs}={new_val}"));
                        }
                        if has_section {
                            target_insert_idx = Some(out_lines.len());
                        }
                        continue;
                    }
                }
            }
            out_lines.push(line.to_string());
            if in_target_section && has_section && !trimmed.is_empty() {
                target_insert_idx = Some(out_lines.len());
            }
        }

        if out_lines.last().is_some_and(|s| s.is_empty()) {
            out_lines.pop();
        }
        let mut missing_lines: Vec<String> = Vec::new();
        for (kidx, &k) in known_keys.iter().enumerate() {
            if !seen[kidx] {
                if let Some(v) = self.format_key_value(k) {
                    missing_lines.push(format!("{k}={v}"));
                }
            }
        }
        if !missing_lines.is_empty() {
            if has_section {
                let idx = target_insert_idx.unwrap_or(out_lines.len()).min(out_lines.len());
                out_lines.splice(idx..idx, missing_lines);
            } else {
                out_lines.push("[MessengerTheme]".to_string());
                out_lines.extend(missing_lines);
            }
        }
        let mut res = out_lines.join(eol);
        res.push_str(eol);
        res
    }

    pub fn to_ini_string(&self) -> String {
        format!(
            "; Notepad++ 사내메신저 테마 (MessengerTheme v{ver}) 설정 파일\r\n\
             ; 이 파일을 수정한 뒤 저장(Ctrl+S)하면 Notepad++ 재시작 없이 즉시 반영됩니다.\r\n\
             ; 색상 값은 R,G,B (예: 0,0,255) 또는 #RRGGBB (예: #0000FF, #FF0000) 형식을 모두 지원합니다.\r\n\
             [MessengerTheme]\r\n\
             enabled={enabled}\r\n\
             ; 기호 표시 모드: smart (커서가 내부에 있을 때만 표시) | never (항상 숨김) | line (현재 줄 표시) | always (항상 표시)\r\n\
             reveal_mode={reveal_mode}\r\n\
             ; ((( 내용 ))), [[[ 내용 ]]] 큰 글씨 확대 포인트 (1~24, 기본 3)\r\n\
             large_font_delta={delta}\r\n\
             ; ((공백누락)) 오타에 주황색 점선 밑줄 힌트 표시 (1=켜짐, 0=꺼짐)\r\n\
             warn_missing_space={warn}\r\n\
             ; 여러 줄 걸침 강조 허용 여부 (0=줄 단위 안전 격리, 1=빈 줄 문단 단위 허용)\r\n\
             allow_multiline={ml}\r\n\
             ; 파일 저장(Ctrl+S) 시 문서에서 기호 영구 삭제 여부 (기본 0=원본 유지)\r\n\
             permanent_delete_markers={perm}\r\n\
             ; 드래그 선택 없이 커서가 단어에 닿아 있을 때 자동 단어 감싸기 (1=켜짐, 0=꺼짐)\r\n\
             auto_word_expand={word}\r\n\
             ; 파랑/빨강 강조 텍스트 기본 볼드체 적용 여부 (1=파랑·빨강도 볼드체 적용, 0=**볼드**에만 적용)\r\n\
             color_bold={cbold}\r\n\
             ; WCAG 명도 대비 자동 보정 여부 (0=사내 메신저 순정 #0000FF/#FF0000 색상 그대로 유지, 1=4.5:1 자동 보정)\r\n\
             wcag_auto_adjust={wcag}\r\n\
             ; 실시간 상세 진단 로그 기록 (0=기동/예외만 기록, 1=모든 이벤트 상세 기록)\r\n\
             debug_log={dbg}\r\n\
             ; 대용량 텍스트(.txt) 자동 열기 시 자동 서식 최대 바이트 (기본 2097152 = 2MB)\r\n\
             max_auto_style_bytes={max_b}\r\n\
             light_blue_rgb={lb0},{lb1},{lb2}\r\n\
             light_red_rgb={lr0},{lr1},{lr2}\r\n\
             light_dim_rgb={ld0},{ld1},{ld2}\r\n\
             dark_blue_rgb={db0},{db1},{db2}\r\n\
             dark_red_rgb={dr0},{dr1},{dr2}\r\n\
             dark_dim_rgb={dd0},{dd1},{dd2}\r\n\
             warn_amber_rgb={wa0},{wa1},{wa2}\r\n",
            ver = PLUGIN_VERSION,
            enabled = u8::from(self.enabled),
            reveal_mode = self.reveal_mode.as_str(),
            delta = self.large_font_delta,
            warn = u8::from(self.warn_missing_space),
            ml = u8::from(self.allow_multiline),
            perm = u8::from(self.permanent_delete_markers),
            word = u8::from(self.auto_word_expand),
            cbold = u8::from(self.color_bold),
            wcag = u8::from(self.wcag_auto_adjust),
            dbg = u8::from(self.debug_log),
            max_b = self.max_auto_style_bytes,
            lb0 = self.light_blue_rgb.0, lb1 = self.light_blue_rgb.1, lb2 = self.light_blue_rgb.2,
            lr0 = self.light_red_rgb.0, lr1 = self.light_red_rgb.1, lr2 = self.light_red_rgb.2,
            ld0 = self.light_dim_rgb.0, ld1 = self.light_dim_rgb.1, ld2 = self.light_dim_rgb.2,
            db0 = self.dark_blue_rgb.0, db1 = self.dark_blue_rgb.1, db2 = self.dark_blue_rgb.2,
            dr0 = self.dark_red_rgb.0, dr1 = self.dark_red_rgb.1, dr2 = self.dark_red_rgb.2,
            dd0 = self.dark_dim_rgb.0, dd1 = self.dark_dim_rgb.1, dd2 = self.dark_dim_rgb.2,
            wa0 = self.warn_amber_rgb.0, wa1 = self.warn_amber_rgb.1, wa2 = self.warn_amber_rgb.2,
        )
    }
}

// ===========================================================================
// Verified Scintilla 5 & Notepad++ Numeric Message Constants
// ===========================================================================
pub const SCI_INSERTTEXT: u32 = 2003;
pub const SCI_CLEARALL: u32 = 2004;
pub const SCI_CLEARDOCUMENTSTYLE: u32 = 2005;
pub const SCI_GETLENGTH: u32 = 2006;
pub const SCI_GETCHARAT: u32 = 2007;
pub const SCI_GETCURRENTPOS: u32 = 2008;
pub const SCI_GETANCHOR: u32 = 2009;
pub const SCI_GETSTYLEAT: u32 = 2010;
pub const SCI_REDO: u32 = 2011;
pub const SCI_SETSAVEPOINT: u32 = 2014;
pub const SCI_GOTOPOS: u32 = 2025;
pub const SCI_GETENDSTYLED: u32 = 2028;
pub const SCI_GETEOLMODE: u32 = 2030;
pub const SCI_STARTSTYLING: u32 = 2032;
pub const SCI_SETSTYLING: u32 = 2033;
pub const SCI_SETCODEPAGE: u32 = 2037;
pub const SCI_GETTEXTRANGEFULL: u32 = 2039;

pub const SCI_STYLESETFORE: u32 = 2051;
pub const SCI_STYLESETBACK: u32 = 2052;
pub const SCI_STYLESETBOLD: u32 = 2053;
pub const SCI_STYLESETSIZE: u32 = 2055;
pub const SCI_STYLESETFONT: u32 = 2056;
pub const SCI_STYLESETUNDERLINE: u32 = 2059;
pub const SCI_STYLESETSIZEFRACTIONAL: u32 = 2061;
pub const SCI_STYLEGETSIZEFRACTIONAL: u32 = 2062;
pub const SCI_SETSTYLINGEX: u32 = 2073;
pub const SCI_STYLESETVISIBLE: u32 = 2074;
pub const SCI_BEGINUNDOACTION: u32 = 2078;
pub const SCI_ENDUNDOACTION: u32 = 2079;

pub const SCI_INDICSETSTYLE: u32 = 2080;
pub const SCI_INDICSETFORE: u32 = 2082;
pub const SCI_GETLINEENDPOSITION: u32 = 2136;
pub const SCI_GETCODEPAGE: u32 = 2137;
pub const SCI_GETREADONLY: u32 = 2140;
pub const SCI_GETSELECTIONSTART: u32 = 2143;
pub const SCI_GETSELECTIONEND: u32 = 2145;
pub const SCI_GETFIRSTVISIBLELINE: u32 = 2152;
pub const SCI_GETLINECOUNT: u32 = 2154;
pub const SCI_SETSEL: u32 = 2160;
pub const SCI_LINEFROMPOSITION: u32 = 2166;
pub const SCI_POSITIONFROMLINE: u32 = 2167;
pub const SCI_EMPTYUNDOBUFFER: u32 = 2175;
pub const SCI_UNDO: u32 = 2176;
pub const SCI_SETTEXT: u32 = 2181;
pub const SCI_GETDIRECTFUNCTION: u32 = 2184;
pub const SCI_GETDIRECTPOINTER: u32 = 2185;
pub const SCI_SETTARGETSTART: u32 = 2190;
pub const SCI_SETTARGETEND: u32 = 2192;
pub const SCI_REPLACETARGET: u32 = 2194;
pub const SCI_DOCLINEFROMVISIBLE: u32 = 2221;
pub const SCI_SETWRAPMODE: u32 = 2268;
pub const SCI_GETWRAPMODE: u32 = 2269;
pub const SCI_BRACEHIGHLIGHT: u32 = 2351;
pub const SCI_BRACEBADLIGHT: u32 = 2352;
pub const SCI_BRACEMATCH: u32 = 2353;
pub const SCI_GETDOCPOINTER: u32 = 2357;
pub const SCI_LINESONSCREEN: u32 = 2370;
pub const SCI_POSITIONBEFORE: u32 = 2417;
pub const SCI_POSITIONAFTER: u32 = 2418;
pub const SCI_COPYTEXT: u32 = 2420;
pub const SCI_STYLEGETFORE: u32 = 2481;
pub const SCI_STYLEGETBACK: u32 = 2482;
pub const SCI_STYLEGETBOLD: u32 = 2483;
pub const SCI_STYLEGETSIZE: u32 = 2485;
pub const SCI_STYLEGETFONT: u32 = 2486;
pub const SCI_STYLEGETUNDERLINE: u32 = 2488;
pub const SCI_STYLEGETVISIBLE: u32 = 2491;
pub const SCI_SETINDICATORCURRENT: u32 = 2500;
pub const SCI_SETINDICATORVALUE: u32 = 2502;
pub const SCI_INDICATORFILLRANGE: u32 = 2504;
pub const SCI_INDICATORCLEARRANGE: u32 = 2505;
pub const SCI_INDICATORVALUEAT: u32 = 2507;
pub const SCI_GETCHARACTERPOINTER: u32 = 2520;
pub const SCI_INDICSETALPHA: u32 = 2523;
pub const SCI_SETEXTRAASCENT: u32 = 2525;
pub const SCI_GETEXTRAASCENT: u32 = 2526;
pub const SCI_SETEXTRADESCENT: u32 = 2527;
pub const SCI_GETEXTRADESCENT: u32 = 2528;
pub const SCI_SETEMPTYSELECTION: u32 = 2556;
pub const SCI_GETSELECTIONS: u32 = 2570;
pub const SCI_ADDSELECTION: u32 = 2573;
pub const SCI_GETSELECTIONNSTART: u32 = 2585;
pub const SCI_GETSELECTIONNEND: u32 = 2587;
pub const SCI_SETSELECTIONMODE: u32 = 2422;
pub const SCI_GETSELECTIONMODE: u32 = 2423;
pub const SCI_SETRECTANGULARSELECTIONCARET: u32 = 2590;
pub const SCI_SETRECTANGULARSELECTIONANCHOR: u32 = 2592;
pub const SCI_SETEOLMODE: u32 = 2031;
pub const SCI_PASTE: u32 = 2179;
pub const SC_SEL_STREAM: usize = 0;
pub const SC_SEL_RECTANGLE: usize = 1;
pub const SCI_GETRANGEPOINTER: u32 = 2643;
pub const SCI_DELETERANGE: u32 = 2645;
pub const SCI_SETTARGETRANGE: u32 = 2686;

pub const SCN_STYLENEEDED: u32 = 2000;
pub const SCN_UPDATEUI: u32 = 2007;
pub const SCN_MODIFIED: u32 = 2008;
pub const SCN_FOCUSIN: u32 = 2028;

pub const SC_MOD_INSERTTEXT: i32 = 0x1;
pub const SC_MOD_DELETETEXT: i32 = 0x2;

pub const SC_UPDATE_CONTENT: i32 = 0x1;
pub const SC_UPDATE_SELECTION: i32 = 0x2;
pub const SC_UPDATE_V_SCROLL: i32 = 0x4;
pub const SC_UPDATE_H_SCROLL: i32 = 0x8;

pub const WM_USER: u32 = 0x0400;
pub const NPPMSG: u32 = WM_USER + 1000; // 2024
pub const NPPM_GETCURRENTSCINTILLA: u32 = NPPMSG + 4;
pub const NPPM_GETCURRENTLANGTYPE: u32 = NPPMSG + 5;
pub const NPPM_GETCURRENTDOCINDEX: u32 = NPPMSG + 23;
pub const NPPM_SETSTATUSBAR: u32 = NPPMSG + 24;
pub const NPPM_RELOADFILE: u32 = NPPMSG + 36;
pub const NPPM_SETMENUITEMCHECK: u32 = NPPMSG + 40;
pub const NPPM_GETPLUGINSCONFIGDIR: u32 = NPPMSG + 46;
pub const NPPM_MSGTOPLUGIN: u32 = NPPMSG + 47;
pub const NPPM_MENUCOMMAND: u32 = NPPMSG + 48;
pub const NPPM_GETFULLPATHFROMBUFFERID: u32 = NPPMSG + 58;
pub const NPPM_GETBUFFERIDFROMPOS: u32 = NPPMSG + 59;
pub const NPPM_GETCURRENTBUFFERID: u32 = NPPMSG + 60;
pub const NPPM_RELOADBUFFERID: u32 = NPPMSG + 74;
pub const NPPM_DOOPEN: u32 = NPPMSG + 77;
pub const NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR: u32 = NPPMSG + 90;
pub const NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR: u32 = NPPMSG + 91;
pub const NPPM_ISDARKMODEENABLED: u32 = NPPMSG + 107;
pub const NPPM_GETNPPVERSION: u32 = NPPMSG + 50;
pub const NPPM_ALLOCATEINDICATOR: u32 = NPPMSG + 113;

// Inter-plugin `NPPM_MSGTOPLUGIN` (`CommunicationInfo.internal_msg`) automation command IDs
pub const MT_IPC_GET_VERSION: i32 = 1;
pub const MT_IPC_RELOAD_CONFIG: i32 = 2;
pub const MT_IPC_SET_ENABLED: i32 = 3;
pub const MT_IPC_RUN_SHORTCUT: i32 = 4;
pub const MT_IPC_GET_WARN_INDICATOR_ID: i32 = 5;
pub const MT_PLUGIN_VERSION_HEX: u32 = 0x0004_0206;

pub const STATUSBAR_DOC_TYPE: usize = 0;

pub const L_TEXT: i32 = 0;
pub const L_ASCII: i32 = 14;
pub const L_PYTHON: i32 = 22;

pub const NPPN_READY: u32 = 1001;
pub const NPPN_TBMODIFICATION: u32 = 1002;
pub const NPPN_FILEOPENED: u32 = 1004;
pub const NPPN_FILECLOSED: u32 = 1005;
pub const NPPN_FILESAVED: u32 = 1008;
pub const NPPN_SHUTDOWN: u32 = 1009;
pub const NPPN_BUFFERACTIVATED: u32 = 1010;
pub const NPPN_LANGCHANGED: u32 = 1011;
pub const NPPN_WORDSTYLESUPDATED: u32 = 1012;
pub const NPPN_SNAPSHOTDIRTYFILELOADED: u32 = 1026;
pub const NPPN_DARKMODECHANGED: u32 = 1027;
pub const NPPN_CMDLINEPLUGINMSG: u32 = 1028;
pub const NPPN_GLOBALMODIFIED: u32 = 1030;

pub const IDM_FILE_NEW: i32 = 41001;
pub const IDM_FILE_CLOSE: i32 = 41003;
pub const IDM_FILE_EXIT: i32 = 41011;
