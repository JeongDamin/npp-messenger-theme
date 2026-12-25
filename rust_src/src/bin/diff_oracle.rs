//! High-speed Differential & Complexity Verification Binary (`diff_oracle`).
//!
//! Modes:
//! 1. `--self-stress`: Runs 100,000+ native Rust combinatorial property, incremental-vs-full-scan
//!    equivalence, Undo/Redo round-trip, and $O(N)$ linear scaling proofs!
//! 2. `--pipe`: Line-oriented hex-protocol server reading commands from stdin (`PARSE`, `WARN`,
//!    `RUNS`, `STRIP`, `WCAG`, `SHORTCUT`) and writing deterministic responses to stdout so Python
//!    can verify 100% bit-for-bit parity against `messenger_theme.py` across tens of thousands of cases!

#![allow(dead_code)]
#![deny(unsafe_op_in_unsafe_fn)]

#[path = "../constants.rs"]
pub mod constants;
#[path = "../controller.rs"]
pub mod controller;
#[path = "../editor.rs"]
pub mod editor;
#[path = "../encoding.rs"]
pub mod encoding;
#[path = "../index.rs"]
pub mod index;
#[path = "../parser.rs"]
pub mod parser;
#[path = "../shortcuts.rs"]
pub mod shortcuts;
#[path = "../wcag.rs"]
pub mod wcag;
#[path = "../win32_plugin.rs"]
pub mod win32_plugin;

use crate::constants::*;
use crate::controller::{MessengerController, ModEditEvent, ViewCacheKey};
use crate::editor::{EditorOps, MockEditor};
use crate::encoding::LineIter;
use crate::parser::*;
use crate::shortcuts::{execute_shortcut_action, ShortcutAction};
use crate::wcag::ensure_wcag_contrast;
use std::io::{self, BufRead, Write};
use std::time::Instant;

fn hex_decode(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

fn hex_encode(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = Vec::with_capacity(data.len() * 2);
    for &b in data {
        out.push(HEX[(b >> 4) as usize]);
        out.push(HEX[(b & 0x0F) as usize]);
    }
    String::from_utf8(out).unwrap()
}

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, upper: usize) -> usize {
        if upper == 0 { 0 } else { (self.next() as usize) % upper }
    }
}

fn run_self_stress() {
    let t_start = Instant::now();
    let mut total_checks = 0usize;

    // 1. Prove strict O(N) linear scaling on all 3 previously O(N^2) adversarial patterns!
    for (label, gen) in [
        ("trap1_warnings_tight_paren", (|n: usize| "((가)) ".repeat(n).into_bytes()) as fn(usize) -> Vec<u8>),
        ("trap2_deep_mixed_brackets", |n: usize| {
            let mut v = "[[ ".repeat(n).into_bytes();
            v.extend_from_slice(&"( ".repeat(n).into_bytes());
            v
        }),
        ("trap3_unclosed_paren_fresh_stars", |n: usize| {
            let mut v = b"(( ".to_vec();
            v.extend_from_slice(&" **a ".repeat(n).into_bytes());
            v
        }),
    ] {
        let raw_20k = gen(20_000);
        let t0 = Instant::now();
        let spans = parse_segment(&raw_20k, 0, raw_20k.len(), 65001);
        let warns = find_missing_space_warnings(&raw_20k, 0, raw_20k.len(), &spans, 65001);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "[COMPLEXITY_PROOF] {label} (N=20,000, bytes={}): {:.3} ms (spans={}, warns={})",
            raw_20k.len(),
            elapsed_ms,
            spans.len(),
            warns.len()
        );
        assert!(
            elapsed_ms < 150.0,
            "O(N) regression on {label}: took {elapsed_ms:.2} ms (expected < 150 ms)!"
        );
        total_checks += 1;
    }

    // 2. 60,000 Combinatorial & Random Byte-Fuzz Cases across UTF-8, CP949, CP932, CP936, CP950!
    let atoms: [&[u8]; 34] = [
        b"(( ", b" ))", b"[[ ", b" ]]", b"((( ", b" )))", b"[[[ ", b" ]]]",
        b"**", b"***", b"****", b"(", b")", b"[", b"]", b"((", b"))", b"[[", b"]]",
        b" ", b"\t", b"\r\n", b"\n", b"\r",
        "한글".as_bytes(), "공지".as_bytes(), b"010-****-1234", b"a**2+b**2",
        b":))", b"\"key\": [[1, 2]]", "\u{3000}".as_bytes(), "\u{00A0}".as_bytes(),
        b"\xa1\xa1", b"\x81\x40",
    ];
    let mut rng = XorShift64(0x2026_1225_CAFE_BEEF);
    let cps = [65001u32, 949, 932, 936, 950];

    for case_idx in 0..60_000usize {
        let cp = cps[case_idx % cps.len()];
        let tok_cnt = 1 + rng.range(18);
        let mut buf = Vec::with_capacity(tok_cnt * 8);
        if case_idx % 40 == 0 {
            buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]); // UTF-8 BOM
        }
        for _ in 0..tok_cnt {
            if rng.range(10) == 0 {
                // Inject arbitrary raw high byte (`0x00..=0xFF`) to stress malformed UTF-8 / orphan DBCS lead bytes!
                buf.push((rng.next() & 0xFF) as u8);
            } else {
                buf.extend_from_slice(atoms[rng.range(atoms.len())]);
            }
        }

        for mode in [RevealMode::Smart, RevealMode::Never, RevealMode::Line] {
            let caret = if buf.is_empty() { 0 } else { rng.range(buf.len() + 1) as isize };
            let runs = parse_runs(&buf, case_idx % 7 == 0, 0, mode, caret, caret, caret, cp);
            // Invariant A: runs partition `[0..buf.len()]` contiguously with zero overlap, zero gap, valid style IDs!
            let mut cur = 0usize;
            for r in &runs {
                assert_eq!(r.start, cur, "Gap/overlap in runs at case {case_idx}");
                assert!(r.len > 0, "Zero-length run at case {case_idx}");
                assert!(
                    r.style == STYLE_DEFAULT_TEXT || ALL_CUSTOM_STYLES.contains(&r.style),
                    "Invalid style {} at case {case_idx}",
                    r.style
                );
                cur += r.len;
            }
            assert_eq!(cur, buf.len(), "Runs total length != buf.len() at case {case_idx}");
            total_checks += 1;
        }

        // Invariant B: `build_stripped_bytes_and_runs` output is <= input length and idempotent or strictly smaller
        let (stripped, s_runs) = build_stripped_bytes_and_runs(&buf, false, cp);
        assert!(stripped.len() <= buf.len());
        let s_total: usize = s_runs.iter().map(|r| r.len).sum();
        assert_eq!(s_total, stripped.len());
        total_checks += 1;

        // Invariant C: All 6 shortcut actions never panic, corrupt bounds, or break single-step Undo/Redo!
        if case_idx < 15_000 {
            let mut ed = MockEditor::new(&buf, cp);
            let n = buf.len();
            let a = rng.range(n + 1);
            let b = rng.range(n + 1);
            ed.set_sel(a, b);
            let orig_buf = ed.buf.clone();
            let actions = [
                ShortcutAction::WrapBlue,
                ShortcutAction::WrapRed,
                ShortcutAction::WrapBlueLarge,
                ShortcutAction::WrapRedLarge,
                ShortcutAction::WrapBold,
                ShortcutAction::CopyPlain,
            ];
            let act = actions[case_idx % actions.len()];
            let cfg = PluginConfig::default();
            execute_shortcut_action(&mut ed, &cfg, act);
            assert!(ed.anchor <= ed.buf.len() && ed.caret <= ed.buf.len());
            if act != ShortcutAction::CopyPlain && ed.buf != orig_buf {
                let mutated = ed.buf.clone();
                assert!(ed.undo(), "Single-step undo must exist after shortcut mutation");
                assert_eq!(ed.buf, orig_buf, "Single-step undo must restore exact pre-shortcut bytes!");
                assert!(ed.redo(), "Single-step redo must exist after undo");
                assert_eq!(ed.buf, mutated, "Single-step redo must restore exact post-shortcut bytes!");
            }
            total_checks += 1;
        }
    }

    // 3. Incremental `MessengerController` vs Fresh Full-Scan Equivalence Oracle (5,000 Random Edit Steps!)
    let mut inc_ed = MockEditor::new(
        "(( 첫줄 )) 일반 텍스트\r\n[[ 둘째줄 ]] **강조** 테스트\r\n((( 셋째줄 ))) ((오타))\r\n".as_bytes(),
        65001,
    );
    let mut inc_ctrl = MessengerController::default();
    let key = ViewCacheKey { buffer_id: 1, view_slot: 0 };
    inc_ctrl.sync_view(&mut inc_ed, key, L_TEXT, "test.txt", true);

    for step in 0..5_000usize {
        let op = rng.range(5);
        let n = inc_ed.doc_len();
        match op {
            0 => {
                // Random insertion (including newlines, Korean UTF-8, markers)
                let pos = rng.range(n + 1);
                let ins = atoms[rng.range(atoms.len())];
                inc_ed.replace_target(pos, pos, ins);
                inc_ctrl.on_scn_modified(key, 0, ModEditEvent { pos, old_len: 0, new_len: ins.len() });
                inc_ed.set_sel(pos + ins.len(), pos + ins.len());
            }
            1 if n > 0 => {
                // Random deletion (potentially spanning multiple lines!)
                let a = rng.range(n);
                let b = (a + 1 + rng.range(24)).min(n);
                inc_ed.replace_target(a, b, b"");
                inc_ctrl.on_scn_modified(key, 0, ModEditEvent { pos: a, old_len: b - a, new_len: 0 });
                inc_ed.set_sel(a, a);
            }
            2 => {
                // Random cursor / selection move (tests Smart Reveal transition diffing!)
                let a = rng.range(n + 1);
                let b = if rng.range(3) == 0 { rng.range(n + 1) } else { a };
                inc_ed.set_sel(a, b);
            }
            3 => {
                // Simulate Scintilla LexNull unsealing `endStyled` mid-document!
                if n > 0 {
                    inc_ed.end_styled_pos = rng.range(n);
                }
            }
            _ => {
                // Cycle reveal mode dynamically!
                inc_ctrl.cycle_reveal_mode(&mut inc_ed, key, L_TEXT, "test.txt");
            }
        }
        inc_ctrl.sync_view(&mut inc_ed, key, L_TEXT, "test.txt", false);

        // Compare EVERY single byte's style ID and warning indicator bit against a brand-new Full-Scan controller!
        let mut ref_ed = MockEditor::new(&inc_ed.buf, 65001);
        ref_ed.set_sel(inc_ed.anchor, inc_ed.caret);
        let mut ref_ctrl = MessengerController::new(inc_ctrl.config.clone());
        ref_ctrl.sync_view(&mut ref_ed, key, L_TEXT, "test.txt", true);

        assert_eq!(
            inc_ed.styles, ref_ed.styles,
            "Incremental style mismatch at step {step} (len={})!",
            inc_ed.buf.len()
        );
        assert_eq!(
            inc_ed.warn_indic, ref_ed.warn_indic,
            "Incremental warning indicator mismatch at step {step}!"
        );
        assert_eq!(inc_ed.end_styled(), inc_ed.doc_len());
        total_checks += 1;

        // Keep buffer bounded around ~2KB-8KB so 5,000 full-scan oracle checks finish in ~0.3s
        if inc_ed.buf.len() > 6000 {
            let cut = 3000;
            inc_ed.replace_target(0, cut, b"");
            inc_ctrl.on_scn_modified(key, 0, ModEditEvent { pos: 0, old_len: cut, new_len: 0 });
            inc_ctrl.sync_view(&mut inc_ed, key, L_TEXT, "test.txt", false);
        }
    }

    // [A-1] Regression: interleaved valid + tight-typo spans `"(( a )) ((b)) " * 20,000` (280 KB) must run in O(N) (< 40 ms)!
    {
        let adv_w = b"(( a )) ((b)) ".repeat(20_000);
        let tw0 = Instant::now();
        let sp = parse_segment(&adv_w, 0, adv_w.len(), 65001);
        let wn = find_missing_space_warnings(&adv_w, 0, adv_w.len(), &sp, 65001);
        let ms = tw0.elapsed().as_secs_f64() * 1000.0;
        println!("[COMPLEXITY_PROOF] trap4_interleaved_valid_and_warn (N=20,000, bytes={}): {ms:.3} ms (spans={}, warns={})", adv_w.len(), sp.len(), wn.len());
        assert_eq!(sp.len(), 20_000);
        assert_eq!(wn.len(), 20_000);
        assert!(ms < 40.0, "trap4 exceeded O(N) budget: {ms:.2} ms");
        total_checks += 3;
    }

    // [A-2] Regression: unclosed brackets beneath 10,000 bold spans `"(( "*10000 + "**a** "*10000` must run in O(N) (< 25 ms)!
    {
        let mut adv_s = b"(( ".repeat(10_000);
        adv_s.extend_from_slice(&b"**a** ".repeat(10_000));
        let ts0 = Instant::now();
        let sp = parse_segment(&adv_s, 0, adv_s.len(), 65001);
        let ms = ts0.elapsed().as_secs_f64() * 1000.0;
        println!("[COMPLEXITY_PROOF] trap5_unclosed_paren_plus_bold_closes (N=10,000, bytes={}): {ms:.3} ms (spans={})", adv_s.len(), sp.len());
        assert_eq!(sp.len(), 10_000);
        assert!(ms < 25.0, "trap5 exceeded O(N) budget: {ms:.2} ms");
        total_checks += 2;
    }

    // [A-3 & A-4] Regression: CP932 DBCS trail byte 0x5B (`[`) before selection / empty caret / upgrade!
    {
        let cfg = PluginConfig::default();
        let mut ed1 = MockEditor::new(b"\x81\x5babc", 932);
        ed1.set_sel(2, 5);
        execute_shortcut_action(&mut ed1, &cfg, ShortcutAction::WrapRed);
        assert_eq!(ed1.buf, b"\x81\x5b[[ abc ]]");

        // Empty-caret word auto-expand includes full CP932 2-byte word char `\x81\x5b` (`ーabc`), while real ASCII `[abc` pads `[ [[ abc ]]`!
        let mut ed2 = MockEditor::new(b"\x81\x5babc", 932);
        ed2.set_sel(4, 4);
        execute_shortcut_action(&mut ed2, &cfg, ShortcutAction::WrapRed);
        assert_eq!(ed2.buf, b"[[ \x81\x5babc ]]");

        let mut ed2b = MockEditor::new(b"[abc", 932);
        ed2b.set_sel(2, 2);
        execute_shortcut_action(&mut ed2b, &cfg, ShortcutAction::WrapRed);
        assert_eq!(ed2b.buf, b"[ [[ abc ]]");

        let mut ed3 = MockEditor::new(b"\x81\x5b[[ abc ]]", 932);
        ed3.set_sel(5, 8);
        execute_shortcut_action(&mut ed3, &cfg, ShortcutAction::WrapRedLarge);
        assert_eq!(ed3.buf, b"\x81\x5b[[[ abc ]]]");
        total_checks += 3;
    }

    // [A-5 & B-03] Regression: ChunkedDocIndex pure insertion `lo == hi` & UNC prefix skip `win32_dir_root_skip_len`!
    {
        use crate::index::{CachedLine, ChunkedDocIndex};
        use crate::win32_plugin::win32_dir_root_skip_len;
        let init_lines: Vec<CachedLine> = (0..100)
            .map(|_| CachedLine::empty(10, 8))
            .collect();
        let mut idx = ChunkedDocIndex::build_from_lines(init_lines);
        idx.splice_lines(10, 10, vec![CachedLine::empty(5, 3)]);
        assert_eq!(idx.line_count(), 101);
        assert_eq!(idx.byte_len(), 1005);
        assert_eq!(idx.line_start(10), 100);
        assert_eq!(idx.line_start(11), 105);

        let w = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        assert_eq!(win32_dir_root_skip_len(&w(r"C:\Users\hong\AppData")), 3);
        assert_eq!(win32_dir_root_skip_len(&w(r"\\server\share\plugins\Config")), r"\\server\share\".len());
        assert_eq!(
            win32_dir_root_skip_len(&w(r"\\?\UNC\srv\sh\plugins\Config")),
            r"\\?\UNC\srv\sh\".len()
        );
        assert_eq!(win32_dir_root_skip_len(&w(r"\\?\C:\plugins\Config")), r"\\?\C:\".len());
        total_checks += 8;
    }

    // [C4-1] SWAR `scan_marker_mask_swar` & `has_any_marker_candidate` vs scalar oracle across 10,000 slices & alignments!
    {
        let swar_atoms: [&[u8]; 10] = [b"a", b"(", b"[", b"*", b"((", b"[[", b"**", b"\r\n", b"\r", b"\n"];
        for case_i in 0..10_000usize {
            let len = rng.range(48);
            let mut s = Vec::with_capacity(len + 8);
            for _ in 0..len {
                s.extend_from_slice(swar_atoms[rng.range(swar_atoms.len())]);
            }
            let got_mask = scan_marker_mask_swar(&s);
            let exp_lp = s.windows(2).any(|w| w == b"((");
            let exp_lb = s.windows(2).any(|w| w == b"[[");
            let exp_st = s.windows(2).any(|w| w == b"**");
            let exp_mask = (u8::from(exp_lp) * MARKER_MASK_LP2)
                | (u8::from(exp_lb) * MARKER_MASK_LB2)
                | (u8::from(exp_st) * MARKER_MASK_STAR2);
            assert_eq!(got_mask, exp_mask, "SWAR mask mismatch at case {case_i}");
            assert_eq!(has_any_marker_candidate(&s), exp_mask != 0, "SWAR cand mismatch at case {case_i}");

            // Also verify SWAR `LineIter` produces identical byte partition to scalar split
            let mut covered = 0usize;
            for (_, ls, lce, lnext) in LineIter::new(&s) {
                assert_eq!(ls, covered);
                assert!(ls <= lce && lce <= lnext && lnext <= s.len());
                assert!(!s[ls..lce].contains(&b'\r') && !s[ls..lce].contains(&b'\n'));
                covered = lnext;
            }
            assert_eq!(covered, s.len());
            total_checks += 3;
        }
    }

    // [C4-2] `strip_plain_bytes_fast` == `ChunkedDocIndex::strip_all_into` == `build_stripped_bytes_and_runs` equivalence!
    {
        let doc = "일반1\r\n(( 파랑 )) **볼드**\n일반2\r[[ 빨강 ]] ((( 큰파랑 )))\r\n\x00널포함 (( 테스트 ))\x00\n".as_bytes();
        let fast = strip_plain_bytes_fast(doc, false, 65001);
        let (slow, _) = build_stripped_bytes_and_runs(doc, false, 65001);
        assert_eq!(fast, slow, "strip_plain_bytes_fast must match build_stripped_bytes_and_runs bit-for-bit!");
        let mut ed = MockEditor::new(doc, 65001);
        let mut ctrl = MessengerController::default();
        let k = ViewCacheKey { buffer_id: 77, view_slot: 0 };
        ctrl.sync_view(&mut ed, k, L_TEXT, "chaos.txt", true);
        let clip = ctrl.run_shortcut(&mut ed, k, L_TEXT, "chaos.txt", ShortcutAction::CopyPlain).unwrap();
        assert_eq!(clip, slow, "Cached block-skipping CopyPlain must match oracle bit-for-bit!");
        assert!(clip.contains(&0u8), "Embedded NUL bytes must survive plain-text stripping intact!");
        total_checks += 3;
    }

    // [C4-3] Multi-selection & rectangular CopyPlain (`Ctrl+Alt+6`) + wrap guard (`Ctrl+Alt+1`)
    {
        let doc = "(( 하나 )) 일반 [[ 둘 ]] 끝".as_bytes();
        let mut ed = MockEditor::new(doc, 65001);
        let s1_end = "(( 하나 ))".len();
        let s2_start = "(( 하나 )) 일반 ".len();
        let s2_end = "(( 하나 )) 일반 [[ 둘 ]]".len();
        ed.selections = 2;
        ed.extra_selections = vec![(s2_start, s2_end), (0, s1_end)]; // intentionally unsorted!
        let cfg = PluginConfig::default();
        // Ctrl+Alt+1 must refuse multi-selection without mutating document
        let orig = ed.buf.clone();
        execute_shortcut_action(&mut ed, &cfg, ShortcutAction::WrapBlue);
        assert_eq!(ed.buf, orig);
        // Ctrl+Alt+6 must strip markers from both selections in document order and join with EOL
        let copied = execute_shortcut_action(&mut ed, &cfg, ShortcutAction::CopyPlain).unwrap();
        assert_eq!(copied, "하나\r\n둘".as_bytes());
        total_checks += 2;
    }

    // [C4-4] Comment-preserving `MessengerTheme.ini` updates + corrupted INI resilience
    {
        let user_ini = "; 사용자 맞춤 주석 1\r\n[MessengerTheme]\r\n; 회사 모니터용\r\nenabled=1 ; 켜짐 메모\r\nreveal_mode=smart\r\nwarn_missing_space=1\r\n";
        let mut cfg = PluginConfig::from_ini_str(user_ini);
        cfg.enabled = false;
        cfg.reveal_mode = RevealMode::Never;
        let updated = cfg.update_ini_preserving_comments(user_ini);
        assert!(updated.contains("; 사용자 맞춤 주석 1"));
        assert!(updated.contains("; 회사 모니터용"));
        assert!(updated.contains("enabled=0 ; 켜짐 메모"));
        assert!(updated.contains("reveal_mode=never"));
        let reparsed = PluginConfig::from_ini_str(&updated);
        assert_eq!(reparsed, cfg);

        // Corrupted / garbage INI must fall back safely to valid defaults without panicking
        let garbage = "\u{feff}===corrupt===\nenabled=maybe\nlarge_font_delta=-999\nlight_blue_rgb=999,abc\nmax_auto_style_bytes=1\n";
        let gcfg = PluginConfig::from_ini_str(garbage);
        assert!(gcfg.enabled);
        assert_eq!(gcfg.large_font_delta, 1);
        assert_eq!(gcfg.light_blue_rgb, DEFAULT_LIGHT_BLUE_RGB);
        assert_eq!(gcfg.max_auto_style_bytes, 65_536);
        total_checks += 9;
    }

    // Cycle 6 Adversarial SWAR 8-byte boundary alignment & tail length stress (offsets 0..=15, tails 0..=15)
    for pad in 0..=15usize {
        for tail in 0..=15usize {
            for &(tok, expected_bit) in &[
                (b"((".as_slice(), MARKER_MASK_LP2),
                (b"[[".as_slice(), MARKER_MASK_LB2),
                (b"**".as_slice(), MARKER_MASK_STAR2),
            ] {
                let mut buf = vec![b'a'; pad];
                buf.extend_from_slice(tok);
                buf.extend(core::iter::repeat_n(b'z', tail));
                assert_eq!(scan_marker_mask_swar(&buf), expected_bit, "SWAR boundary fail pad={pad} tail={tail}");
                total_checks += 1;
            }
            let mut lbuf = vec![b'x'; pad];
            lbuf.extend_from_slice(b"\r\n");
            lbuf.extend(core::iter::repeat_n(b'y', tail));
            let lines: Vec<_> = LineIter::new(&lbuf).collect();
            assert_eq!(lines[0], (0, 0, pad, pad + 2), "LineIter CRLF boundary fail pad={pad} tail={tail}");
            total_checks += 1;
        }
    }
    // Cycle 6 INI multi-section isolation & CR-only EOL preservation check
    {
        let ini_multi = "[OtherPlugin]\renabled=0\r[MessengerTheme]\renabled=1 ; keep\r";
        let mut cfg = PluginConfig::default();
        cfg.enabled = false;
        let updated = cfg.update_ini_preserving_comments(ini_multi);
        assert!(updated.contains("[OtherPlugin]\renabled=0\r"), "OtherPlugin section must not be mutated");
        assert!(updated.contains("[MessengerTheme]\renabled=0 ; keep\r"), "MessengerTheme key + inline comment must update");
        total_checks += 2;
    }

    total_checks += run_stateful_fuzzer(10_000, false);

    // Direct-Scan vs Precomputed-Table 100,000-Case Bit-Exact Equivalence Proof (including 512B boundary!)
    {
        let eq_toks: [&[u8]; 28] = [
            b"(( ", b" ))", b"[[ ", b" ]]", b"((( ", b" )))", b"[[[ ", b" ]]]",
            b"**", b"***", b"****", b"(", b")", b"[", b"]", b" ", b"\t", b"\r\n", b"\n",
            b"a**2", b"x+y**3", b"010-****-1234", b":))",
            "한글".as_bytes(), "\u{00A0}".as_bytes(), "\u{2003}".as_bytes(), "\u{3000}".as_bytes(), "🚀".as_bytes(),
        ];
        let mut erng = XorShift64(0x4100_FA57_D12E_C700);
        for eq_i in 0..100_000usize {
            let mut ebuf = Vec::with_capacity(64);
            let n_t = if eq_i % 50 == 0 { 85 } else { 1 + erng.range(22) };
            for _ in 0..n_t {
                if erng.range(16) == 0 {
                    ebuf.push((erng.next() & 0xFF) as u8);
                } else {
                    ebuf.extend_from_slice(eq_toks[erng.range(eq_toks.len())]);
                }
            }
            let s_direct = parse_segment(&ebuf, 0, ebuf.len(), 65001);
            let s_table = parse_segment_forced_table(&ebuf, 0, ebuf.len(), 65001);
            assert_eq!(
                s_direct, s_table,
                "fast_direct vs forced_table mismatch at case {eq_i} (len={}): {:?}",
                ebuf.len(),
                String::from_utf8_lossy(&ebuf)
            );
            total_checks += 1;
        }
        println!("[DIRECT_VS_TABLE_EQUIV_PASS] cases=100000 mismatches=0");
    }

    println!(
        "[SELF_STRESS_PASS] total_checks={} elapsed={:.3} s",
        total_checks,
        t_start.elapsed().as_secs_f64()
    );
}

fn oracle_full_styles_and_warnings(
    raw: &[u8],
    eff_cp: u32,
    reveal_mode: RevealMode,
    warn_on: bool,
    active_line: isize,
    caret_pos: isize,
    sel_s: isize,
    sel_e: isize,
) -> (Vec<u8>, Vec<bool>) {
    let n = raw.len();
    let mut styles = vec![STYLE_DEFAULT_TEXT; n];
    let mut warns = vec![false; n];
    let mut runs = Vec::new();
    for (ln, l_s, l_ce, l_next) in LineIter::new(raw) {
        let spans = parse_segment(raw, l_s, l_ce, eff_cp);
        if !spans.is_empty() {
            let ctx = RevealContext {
                span_line: ln as isize,
                active_line,
                caret_pos,
                sel_start: sel_s,
                sel_end: sel_e,
                reveal_mode,
            };
            runs.clear();
            spans_to_runs(l_s, l_next, &spans, ctx, &mut runs);
            for r in &runs {
                if r.style != STYLE_DEFAULT_TEXT {
                    let e = (r.start + r.len).min(n);
                    if e > r.start {
                        styles[r.start..e].fill(r.style);
                    }
                }
            }
        }
        if warn_on {
            for w in find_missing_space_warnings(raw, l_s, l_ce, &spans, eff_cp) {
                let e = (w.start + w.len).min(n);
                if e > w.start {
                    warns[w.start..e].fill(true);
                }
            }
        }
    }
    (styles, warns)
}

fn run_stateful_fuzzer(steps: usize, verbose: bool) -> usize {
    let t0 = Instant::now();
    let mut rng = XorShift64(0x57A7_EF01_2026_1226);
    let mut checks = 0usize;

    let mut cfg = PluginConfig::default();
    cfg.max_auto_style_bytes = 2 * 1024 * 1024;
    let mut ctrl = MessengerController::new(cfg);

    let frags: [&[u8]; 24] = [
        b"(( ", b" ))", b"[[ ", b" ]]", b"((( ", b" )))", b"[[[ ", b" ]]]",
        b"**", b"((", b"))", b"[[", b"]]", b" ", b"\t", b"\r\n", b"\n", b"\r",
        "한글".as_bytes(), "공지사항".as_bytes(), "(( **중첩** ))".as_bytes(),
        "\u{3000}".as_bytes(), b"010-****-1234", b"((missing))",
    ];
    let actions = [
        ShortcutAction::WrapBlue,
        ShortcutAction::WrapRed,
        ShortcutAction::WrapBlueLarge,
        ShortcutAction::WrapRedLarge,
        ShortcutAction::WrapBold,
        ShortcutAction::CopyPlain,
    ];
    let cps = [65001u32, 949, 932, 936, 950];

    let mut docs: [MockEditor; 3] = [
        MockEditor::new("(( 안녕 )) **세계**\r\n일반 줄\r\n[[ 중요 ]]\r\n".as_bytes(), 65001),
        MockEditor::new(b"(( ANSI )) **bold**\n[[ red ]]\n", 949),
        MockEditor::new("((( **큰제목** )))\r[[[ 경고 ]]]\r\n보통 텍스트\n".as_bytes(), 65001),
    ];
    let keys = [
        ViewCacheKey { buffer_id: 100, view_slot: 0 },
        ViewCacheKey { buffer_id: 200, view_slot: 0 },
        ViewCacheKey { buffer_id: 100, view_slot: 1 }, // split view sharing doc 0!
    ];
    let filenames = ["note1.txt", "note2.txt", "note1.txt"];

    for v_idx in 0..3 {
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        ctrl.sync_view(&mut docs[d_idx], keys[v_idx], L_TEXT, filenames[v_idx], false);
    }

    for step in 0..steps {
        let v_idx = rng.range(3);
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        let key = keys[v_idx];
        let doc_ptr = d_idx + 1;
        let op = rng.range(100);

        if op < 35 {
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            let pos = if len == 0 { 0 } else { rng.range(len + 1) };
            let del_len = if len > pos && rng.range(2) == 0 {
                rng.range((len - pos).min(32) + 1)
            } else {
                0
            };
            let mut ins = Vec::new();
            if del_len == 0 || rng.range(2) == 0 {
                let n_f = 1 + rng.range(4);
                for _ in 0..n_f {
                    ins.extend_from_slice(frags[rng.range(frags.len())]);
                }
            }
            if len + ins.len() > 2048 {
                ins.clear();
            }
            ed.replace_target(pos, pos + del_len, &ins);
            ctrl.on_scn_modified(
                key,
                doc_ptr,
                ModEditEvent {
                    pos,
                    old_len: del_len,
                    new_len: ins.len(),
                },
            );
            let new_len = ed.buf.len();
            let c = (pos + ins.len()).min(new_len);
            ed.set_sel(c, c);
        } else if op < 50 {
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            let a = rng.range(len + 1);
            let b = rng.range(len + 1);
            ed.set_sel(a, b);
        } else if op < 68 {
            let act = actions[rng.range(actions.len())];
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            if act == ShortcutAction::CopyPlain && len > 8 && rng.range(3) == 0 {
                let a1 = rng.range(len);
                let b1 = (a1 + 1 + rng.range(len - a1)).min(len);
                let a2 = rng.range(len);
                let b2 = (a2 + 1 + rng.range(len - a2)).min(len);
                ed.set_sel(a1, b1);
                ed.extra_selections = vec![(a2, b2)];
                ed.selections = 2;
            } else {
                ed.extra_selections.clear();
                ed.selections = 1;
                let a = rng.range(len + 1);
                let b = if rng.range(2) == 0 { a } else { rng.range(len + 1) };
                ed.set_sel(a, b);
            }
            let pre_buf = ed.buf.clone();
            let pre_sel_ranges = ed.selection_ranges();
            let pre_cp = ed.cp;
            ctrl.run_shortcut(ed, key, L_TEXT, filenames[v_idx], act);
            if ed.buf != pre_buf {
                ctrl.on_scn_modified(
                    key,
                    doc_ptr,
                    ModEditEvent {
                        pos: 0,
                        old_len: pre_buf.len(),
                        new_len: ed.buf.len(),
                    },
                );
            }
            if act == ShortcutAction::CopyPlain && !pre_buf.is_empty() {
                let non_empty: Vec<(usize, usize)> = pre_sel_ranges.into_iter().filter(|(s, e)| e > s).collect();
                if non_empty.len() <= 1 {
                    let (s, e) = if let Some(&(a, b)) = non_empty.first() {
                        (a, b)
                    } else {
                        (0, pre_buf.len())
                    };
                    let expected = strip_plain_bytes_fast(&pre_buf[s..e], false, pre_cp);
                    assert_eq!(
                        ed.clipboard, expected,
                        "Stateful fuzz step {step}: CopyPlain mismatch!"
                    );
                    checks += 1;
                }
            }
            ed.extra_selections.clear();
            ed.selections = 1;
        } else if op < 78 {
            let ed = &mut docs[d_idx];
            let old_len = ed.buf.len();
            let changed = if rng.range(2) == 0 { ed.undo() } else { ed.redo() };
            if changed {
                ctrl.on_scn_modified(
                    key,
                    doc_ptr,
                    ModEditEvent {
                        pos: 0,
                        old_len,
                        new_len: ed.buf.len(),
                    },
                );
            }
        } else if op < 86 {
            match rng.range(5) {
                0 => ctrl.config.reveal_mode = ctrl.config.reveal_mode.next_cycle(),
                1 => ctrl.config.warn_missing_space = !ctrl.config.warn_missing_space,
                2 => ctrl.config.enabled = !ctrl.config.enabled,
                3 => {
                    // Simulate live INI hot-reload mid-edit with valid / corrupted / out-of-range values
                    let ini_samples = [
                        "[MessengerTheme]\nenabled=1\nreveal_mode=smart\nwarn_missing_space=1\nlarge_font_delta=3\nblue_color=#0055CC\n",
                        "[MessengerTheme]\nenabled=1\nreveal_mode=bogus\nwarn_missing_space=0\nlarge_font_delta=-999\nblue_color=ZZZZZZ\nmax_auto_style_mb=-5\n",
                        "[MessengerTheme]\nenabled=1\nreveal_mode=always\nwarn_missing_space=1\nlarge_font_delta=999\nred_color=#FF0000\n",
                        "[MessengerTheme]\nenabled=0\nreveal_mode=never\nwarn_missing_space=1\ngarbage_without_equals\n",
                    ];
                    let parsed = PluginConfig::from_ini_str(ini_samples[rng.range(ini_samples.len())]);
                    assert!(parsed.large_font_delta >= 0 && parsed.large_font_delta <= 24);
                    ctrl.config = parsed;
                    checks += 1;
                }
                _ => ctrl.config.enabled = !ctrl.config.enabled,
            }
        } else if op < 94 {
            let ed = &mut docs[d_idx];
            ed.cp = cps[rng.range(cps.len())];
        } else {
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            if len > 0 {
                let wipe_pos = rng.range(len);
                ed.styles[wipe_pos..].fill(STYLE_DEFAULT_TEXT);
                ed.end_styled_pos = wipe_pos;
            }
        }

        let ed = &mut docs[d_idx];
        ctrl.sync_view(ed, key, L_TEXT, filenames[v_idx], false);

        if ctrl.config.enabled {
            let (caret, sel_s, sel_e) = ed.selection_bounds();
            let active_line = ed.line_from_position(caret) as isize;
            let (exp_styles, exp_warns) = oracle_full_styles_and_warnings(
                &ed.buf,
                ed.cp,
                ctrl.config.reveal_mode,
                ctrl.config.warn_missing_space,
                active_line,
                caret as isize,
                sel_s as isize,
                sel_e as isize,
            );
            assert_eq!(
                ed.styles, exp_styles,
                "Stateful fuzz step {step} (v={v_idx}, d={d_idx}, op={op}, mode={:?}, cp={}): style mismatch!",
                ctrl.config.reveal_mode, ed.cp
            );
            assert_eq!(
                ed.warn_indic, exp_warns,
                "Stateful fuzz step {step} (v={v_idx}, d={d_idx}, op={op}, warn={}): warning indicator mismatch!",
                ctrl.config.warn_missing_space
            );
            checks += 2;
        }
    }

    // Dedicated 2MB Circuit-Breaker Boundary Oscillation Test (1.99 MiB <-> 2.01 MiB)!
    {
        let mut cb_ctrl = MessengerController::new(PluginConfig::default());
        let cb_key = ViewCacheKey { buffer_id: 999, view_slot: 0 };
        let line = "(( 공지 )) **확인** 일반 텍스트 라인\r\n".as_bytes();
        let target_under = 2 * 1024 * 1024 - 8192;
        let mut big = Vec::with_capacity(2 * 1024 * 1024 + 32_768);
        while big.len() < target_under {
            big.extend_from_slice(line);
        }
        let mut ed = MockEditor::new(&big, 65001);
        cb_ctrl.sync_view(&mut ed, cb_key, L_TEXT, "cb_test.txt", false);
        assert_eq!(ed.style_at(0), STYLE_HIDDEN, "1.99 MiB must be auto-styled");
        assert_eq!(ed.style_at(3), STYLE_BLUE, "1.99 MiB content must be STYLE_BLUE");
        checks += 2;

        let extra = "(( 추가 )) **경계**\r\n".repeat(1000).into_bytes();
        let pos_eof = ed.buf.len();
        ed.replace_target(pos_eof, pos_eof, &extra);
        cb_ctrl.on_scn_modified(
            cb_key,
            999,
            ModEditEvent {
                pos: pos_eof,
                old_len: 0,
                new_len: extra.len(),
            },
        );
        assert!(ed.buf.len() > 2 * 1024 * 1024);
        cb_ctrl.sync_view(&mut ed, cb_key, L_TEXT, "cb_test.txt", false);
        assert!(
            ed.status_bar.contains("대용량 보호"),
            "2.01 MiB must trigger circuit breaker status, got: {}",
            ed.status_bar
        );
        checks += 1;

        let del_len = extra.len();
        ed.replace_target(pos_eof, pos_eof + del_len, b"");
        cb_ctrl.on_scn_modified(
            cb_key,
            999,
            ModEditEvent {
                pos: pos_eof,
                old_len: del_len,
                new_len: 0,
            },
        );
        assert!(ed.buf.len() < 2 * 1024 * 1024);
        cb_ctrl.sync_view(&mut ed, cb_key, L_TEXT, "cb_test.txt", false);
        assert_eq!(ed.style_at(0), STYLE_HIDDEN, "Back below 2 MiB must recover styling");
        assert_eq!(ed.style_at(3), STYLE_BLUE, "Back below 2 MiB content must be STYLE_BLUE");
        checks += 2;
    }

    // Dedicated Single Huge Line Stress (256 KiB disjoint, 256 KiB nested, 1 MiB dense markers)!
    {
        let mut h_ctrl = MessengerController::new(PluginConfig::default());
        let h_key = ViewCacheKey { buffer_id: 777, view_slot: 0 };

        // (a) 256 KiB single huge line with ~10,000 dense disjoint markers
        let unit_disjoint = "(( 항목 )) [[ 경고 ]] **굵게** ";
        let mut huge_disjoint = String::with_capacity(262_144 + 128);
        while huge_disjoint.len() < 262_144 {
            huge_disjoint.push_str(unit_disjoint);
        }
        let mut ed_d = MockEditor::new(huge_disjoint.as_bytes(), 65001);
        let t_d = Instant::now();
        h_ctrl.sync_view(&mut ed_d, h_key, L_TEXT, "huge_disjoint.txt", false);
        let ms_d = t_d.elapsed().as_secs_f64() * 1000.0;
        let (exp_sd, exp_wd) = oracle_full_styles_and_warnings(&ed_d.buf, 65001, RevealMode::Smart, true, 0, 0, 0, 0);
        assert_eq!(ed_d.styles, exp_sd, "256 KiB single huge disjoint line style mismatch!");
        assert_eq!(ed_d.warn_indic, exp_wd, "256 KiB single huge disjoint line warn mismatch!");
        // CopyPlain on 256 KiB single huge line
        h_ctrl.run_shortcut(&mut ed_d, h_key, L_TEXT, "huge_disjoint.txt", ShortcutAction::CopyPlain);
        assert_eq!(ed_d.clipboard, strip_plain_bytes_fast(&ed_d.buf, false, 65001), "256 KiB huge disjoint CopyPlain mismatch!");
        // Mid-line edit on 256 KiB single huge line
        let mid_p = ed_d.buf.len() / 2;
        ed_d.replace_target(mid_p, mid_p, " (( 삽입 )) ".as_bytes());
        h_ctrl.on_scn_modified(h_key, 777, ModEditEvent { pos: mid_p, old_len: 0, new_len: " (( 삽입 )) ".len() });
        h_ctrl.sync_view(&mut ed_d, h_key, L_TEXT, "huge_disjoint.txt", false);
        let (exp_sd2, _) = oracle_full_styles_and_warnings(&ed_d.buf, 65001, RevealMode::Smart, true, 0, 0, 0, 0);
        assert_eq!(ed_d.styles, exp_sd2, "256 KiB single huge disjoint mid-edit mismatch!");
        checks += 4;

        // (b) 256 KiB single huge line with ~10,000 dense NESTED markers (`(( **항목** )) [[ **경고** ]] `)
        let unit_nested = "(( **항목** )) [[ **경고** ]] ";
        let mut huge_nested = String::with_capacity(262_144 + 128);
        while huge_nested.len() < 262_144 {
            huge_nested.push_str(unit_nested);
        }
        let mut ed_n = MockEditor::new(huge_nested.as_bytes(), 65001);
        let h_key_n = ViewCacheKey { buffer_id: 778, view_slot: 0 };
        let t_n = Instant::now();
        h_ctrl.sync_view(&mut ed_n, h_key_n, L_TEXT, "huge_nested.txt", false);
        let ms_n = t_n.elapsed().as_secs_f64() * 1000.0;
        let (exp_sn, _) = oracle_full_styles_and_warnings(&ed_n.buf, 65001, RevealMode::Smart, true, 0, 0, 0, 0);
        assert_eq!(ed_n.styles, exp_sn, "256 KiB single huge nested line style mismatch!");
        h_ctrl.run_shortcut(&mut ed_n, h_key_n, L_TEXT, "huge_nested.txt", ShortcutAction::CopyPlain);
        assert_eq!(ed_n.clipboard, strip_plain_bytes_fast(&ed_n.buf, false, 65001), "256 KiB huge nested CopyPlain mismatch!");
        checks += 2;

        // (c) 1 MiB single huge line with ~30,000 dense markers + RSS scratch shrink check
        let mut huge_1m = String::with_capacity(1_048_576 + 128);
        while huge_1m.len() < 1_048_576 {
            huge_1m.push_str(unit_disjoint);
        }
        let mut ed_1m = MockEditor::new(huge_1m.as_bytes(), 65001);
        let h_key_1m = ViewCacheKey { buffer_id: 779, view_slot: 0 };
        let t_1m = Instant::now();
        h_ctrl.sync_view(&mut ed_1m, h_key_1m, L_TEXT, "huge_1m.txt", false);
        let ms_1m = t_1m.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(ed_1m.style_at(0), STYLE_HIDDEN);
        assert_eq!(ed_1m.style_at(3), STYLE_BLUE);
        assert!(h_ctrl.scratch_styles_capacity() <= 65_536, "1 MiB huge line scratch RSS not shrunk!");
        h_ctrl.run_shortcut(&mut ed_1m, h_key_1m, L_TEXT, "huge_1m.txt", ShortcutAction::CopyPlain);
        assert_eq!(ed_1m.clipboard, strip_plain_bytes_fast(&ed_1m.buf, false, 65001), "1 MiB huge line CopyPlain mismatch!");
        checks += 4;

        if verbose {
            println!(
                "[SINGLE_HUGE_LINE_PASS] 256K_disjoint={ms_d:.2}ms 256K_nested={ms_n:.2}ms 1M_dense={ms_1m:.2}ms scratch_cap={}",
                h_ctrl.scratch_styles_capacity()
            );
        }
    }

    if verbose {
        println!(
            "[STATEFUL_FUZZ_PASS] steps={steps} checks={checks} elapsed={:.3}s",
            t0.elapsed().as_secs_f64()
        );
    }
    checks
}

fn run_pipe_server() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else { break };
        let parts: Vec<&str> = line.trim().split('\t').collect();
        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }
        match parts[0] {
            "PING" => {
                writeln!(out, "PONG").unwrap();
            }
            "WCAG" => {
                // WCAG \t fr,fg,fb \t br,bg,bb
                let f: Vec<u8> = parts[1].split(',').map(|x| x.parse().unwrap()).collect();
                let b: Vec<u8> = parts[2].split(',').map(|x| x.parse().unwrap()).collect();
                let (r, g, bl) = ensure_wcag_contrast((f[0], f[1], f[2]), (b[0], b[1], b[2]), 4.5);
                writeln!(out, "{r},{g},{bl}").unwrap();
            }
            "PARSE" => {
                // PARSE \t cp \t hex_bytes
                let cp: u32 = parts[1].parse().unwrap();
                let raw = hex_decode(parts[2]);
                let spans = parse_segment(&raw, 0, raw.len(), cp);
                let mut s = String::new();
                for (idx, sp) in spans.iter().enumerate() {
                    if idx > 0 {
                        s.push(';');
                    }
                    s.push_str(&format!("{},{},{},{},{}", sp.o_start, sp.o_end, sp.c_start, sp.c_end, sp.flag));
                }
                writeln!(out, "{s}").unwrap();
            }
            "WARN" => {
                // WARN \t cp \t hex_bytes
                let cp: u32 = parts[1].parse().unwrap();
                let raw = hex_decode(parts[2]);
                let spans = parse_segment(&raw, 0, raw.len(), cp);
                let mut warns = Vec::new();
                for (_, ls, lce, _) in LineIter::new(&raw) {
                    warns.extend(find_missing_space_warnings(&raw, ls, lce, &spans, cp));
                }
                let mut s = String::new();
                for (idx, w) in warns.iter().enumerate() {
                    if idx > 0 {
                        s.push(';');
                    }
                    s.push_str(&format!("{},{}", w.start, w.len));
                }
                writeln!(out, "{s}").unwrap();
            }
            "RUNS" => {
                // RUNS \t cp \t multiline(0/1) \t reveal_mode \t active_line \t caret \t sel_s \t sel_e \t hex_bytes
                let cp: u32 = parts[1].parse().unwrap();
                let ml = parts[2] == "1";
                let mode = RevealMode::parse(parts[3]);
                let active_ln: isize = parts[4].parse().unwrap();
                let caret: isize = parts[5].parse().unwrap();
                let sel_s: isize = parts[6].parse().unwrap();
                let sel_e: isize = parts[7].parse().unwrap();
                let raw = hex_decode(parts[8]);
                let runs = parse_runs(&raw, ml, active_ln, mode, caret, sel_s, sel_e, cp);
                let mut s = String::new();
                for (idx, r) in runs.iter().enumerate() {
                    if idx > 0 {
                        s.push(';');
                    }
                    s.push_str(&format!("{},{},{}", r.start, r.len, r.style));
                }
                writeln!(out, "{s}").unwrap();
            }
            "STRIP" => {
                // STRIP \t cp \t multiline(0/1) \t hex_bytes
                let cp: u32 = parts[1].parse().unwrap();
                let ml = parts[2] == "1";
                let raw = hex_decode(parts[3]);
                let (stripped, _) = build_stripped_bytes_and_runs(&raw, ml, cp);
                writeln!(out, "{}", hex_encode(&stripped)).unwrap();
            }
            "SHORTCUT" => {
                // SHORTCUT \t cp \t multiline(0/1) \t cmd(1..6) \t anchor \t caret \t hex_bytes
                let cp: u32 = parts[1].parse().unwrap();
                let ml = parts[2] == "1";
                let cmd: u8 = parts[3].parse().unwrap();
                let anchor: usize = parts[4].parse().unwrap();
                let caret: usize = parts[5].parse().unwrap();
                let raw = hex_decode(parts[6]);
                let mut ed = MockEditor::new(&raw, cp);
                ed.set_sel(anchor, caret);
                let mut cfg = PluginConfig::default();
                cfg.allow_multiline = ml;
                let act = match cmd {
                    1 => ShortcutAction::WrapBlue,
                    2 => ShortcutAction::WrapRed,
                    3 => ShortcutAction::WrapBlueLarge,
                    4 => ShortcutAction::WrapRedLarge,
                    5 => ShortcutAction::WrapBold,
                    _ => ShortcutAction::CopyPlain,
                };
                let clip = execute_shortcut_action(&mut ed, &cfg, act).unwrap_or_default();
                let (_, ss, se) = ed.selection_bounds();
                writeln!(
                    out,
                    "{}\t{}\t{}\t{}\t{}",
                    hex_encode(&ed.buf),
                    ed.current_pos(),
                    ss,
                    se,
                    hex_encode(&clip)
                )
                .unwrap();
            }
            _ => {
                writeln!(out, "ERR").unwrap();
            }
        }
        out.flush().unwrap();
    }
}


fn run_multiline_fuzzer(steps: usize, verbose: bool) -> usize {
    let t0 = Instant::now();
    let mut rng = XorShift64(0xB10C_4A11_2026_3600);
    let mut checks = 0usize;

    let mut cfg = PluginConfig::default();
    cfg.allow_multiline = true;
    cfg.max_auto_style_bytes = 2 * 1024 * 1024;
    let mut ctrl = MessengerController::new(cfg);

    let ml_frags: [&[u8]; 24] = [
        b"(( ", b" ))", b"[[ ", b" ]]", b"((( ", b" )))", b"[[[ ", b" ]]]",
        b"**", b"\r\n", b"\n", b"\r", b"\r\n\r\n", b"\n\n", b"   \r\n",
        "(( 여러줄\r\n블록 ))".as_bytes(),
        "[[ 중요\n문단 ]]".as_bytes(),
        "((( 큰제목\r\n부제 )))".as_bytes(),
        "(( **중첩\r\n강조** ))".as_bytes(),
        "한글본문".as_bytes(),
        b"((typo))",
        b" ",
        b"\t",
        "\u{3000}".as_bytes(),
    ];
    let actions = [
        ShortcutAction::WrapBlue,
        ShortcutAction::WrapRed,
        ShortcutAction::WrapBlueLarge,
        ShortcutAction::WrapRedLarge,
        ShortcutAction::WrapBold,
        ShortcutAction::CopyPlain,
    ];
    let rev_modes = [RevealMode::Smart, RevealMode::Line, RevealMode::Always, RevealMode::Never];
    let cps = [65001u32, 949, 932, 936, 950];

    let mut docs: [MockEditor; 2] = [
        MockEditor::new("(( 첫줄\r\n둘째줄 ))\r\n\r\n[[ **중첩\r\n블록** ]]\r\n".as_bytes(), 65001),
        MockEditor::new("((( 제목1\n제목2 )))\n\n일반 문단\n".as_bytes(), 949),
    ];
    let mut undo_hist: [Vec<Vec<u8>>; 2] = [vec![docs[0].buf.clone()], vec![docs[1].buf.clone()]];
    let mut redo_hist: [Vec<Vec<u8>>; 2] = [Vec::new(), Vec::new()];
    let keys = [
        ViewCacheKey { buffer_id: 300, view_slot: 0 },
        ViewCacheKey { buffer_id: 400, view_slot: 0 },
        ViewCacheKey { buffer_id: 300, view_slot: 1 }, // split view sharing doc 0
    ];
    let filenames = ["ml_note1.txt", "ml_note2.txt", "ml_note1.txt"];

    for v_idx in 0..3 {
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        ctrl.sync_view(&mut docs[d_idx], keys[v_idx], L_TEXT, filenames[v_idx], false);
    }

    for step in 0..steps {
        let v_idx = rng.range(3);
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        let key = keys[v_idx];
        let doc_ptr = d_idx + 1;
        let op = rng.range(100);

        if op < 40 {
            // Insert / Delete / Enter split / Backspace merge / Blank-line paragraph add/remove
            let ed = &mut docs[d_idx];
            let old_buf = ed.buf.clone();
            let len = ed.buf.len();
            let pos = if len == 0 { 0 } else { rng.range(len + 1) };
            let del_len = if len > pos && rng.range(2) == 0 {
                rng.range((len - pos).min(24) + 1)
            } else {
                0
            };
            let mut ins = Vec::new();
            if del_len == 0 || rng.range(2) == 0 {
                let n_f = 1 + rng.range(3);
                for _ in 0..n_f {
                    ins.extend_from_slice(ml_frags[rng.range(ml_frags.len())]);
                }
            }
            if len + ins.len() > 2048 {
                ins.clear();
            }
            ed.replace_target(pos, pos + del_len, &ins);
            ctrl.on_scn_modified(
                key,
                doc_ptr,
                ModEditEvent { pos, old_len: del_len, new_len: ins.len() },
            );
            if ed.buf != old_buf {
                if undo_hist[d_idx].len() > 16 {
                    undo_hist[d_idx].remove(0);
                }
                undo_hist[d_idx].push(old_buf);
                redo_hist[d_idx].clear();
            }
        } else if op < 52 {
            // Caret / Selection move across multiline blocks
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            let a = if len == 0 { 0 } else { rng.range(len + 1) };
            let c = if len == 0 { 0 } else if rng.range(2) == 0 { a } else { rng.range(len + 1) };
            ed.set_sel(a, c);
        } else if op < 68 {
            // Ctrl+Alt+1..6 (including CopyPlain oracle check!)
            let act = actions[rng.range(actions.len())];
            let ed = &mut docs[d_idx];
            let old_buf = ed.buf.clone();
            let len = ed.buf.len();
            let a = if len == 0 { 0 } else { rng.range(len + 1) };
            let c = if len == 0 { 0 } else if rng.range(3) == 0 { a } else { rng.range(len + 1) };
            ed.set_sel(a, c);
            let res = ctrl.run_shortcut_with_drain(ed, key, L_TEXT, filenames[v_idx], act, |_| {});
            if act == ShortcutAction::CopyPlain && len > 0 {
                let (_, ss, se) = ed.selection_bounds();
                let (rs, re) = if se > ss { (ss, se) } else { (0, len) };
                let eff_cp = encoding::resolve_effective_codepage(ed.codepage(), ed.system_acp());
                let exp_plain = strip_plain_bytes_fast(&ed.buf[rs..re], ctrl.config.allow_multiline, eff_cp);
                assert_eq!(
                    res.as_deref().unwrap_or(&[]),
                    exp_plain.as_slice(),
                    "multiline CopyPlain mismatch at step {step} (ml={})",
                    ctrl.config.allow_multiline
                );
                checks += 1;
            } else if ed.buf != old_buf {
                if undo_hist[d_idx].len() > 16 {
                    undo_hist[d_idx].remove(0);
                }
                let old_len_ml = old_buf.len(); undo_hist[d_idx].push(old_buf);
                redo_hist[d_idx].clear();
                ctrl.on_scn_modified(
                    key,
                    doc_ptr,
                    ModEditEvent { pos: 0, old_len: old_len_ml, new_len: ed.buf.len() },
                );
            }
        } else if op < 78 {
            // Simulated Undo / Redo
            let ed = &mut docs[d_idx];
            if rng.range(2) == 0 {
                if let Some(prev) = undo_hist[d_idx].pop() {
                    let cur_len = ed.buf.len();
                    redo_hist[d_idx].push(ed.buf.clone());
                    ed.replace_target(0, cur_len, &prev);
                    ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos: 0, old_len: cur_len, new_len: prev.len() });
                }
            } else if let Some(next) = redo_hist[d_idx].pop() {
                let cur_len = ed.buf.len();
                undo_hist[d_idx].push(ed.buf.clone());
                ed.replace_target(0, cur_len, &next);
                ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos: 0, old_len: cur_len, new_len: next.len() });
            }
        } else if op < 86 {
            // Toggle allow_multiline (0 <-> 1) to stress cache eviction & mode transition!
            ctrl.config.allow_multiline = !ctrl.config.allow_multiline;
        } else if op < 92 {
            // Cycle reveal_mode
            ctrl.config.reveal_mode = rev_modes[rng.range(rev_modes.len())];
        } else if op < 96 {
            // Toggle warn_missing_space
            ctrl.config.warn_missing_space = !ctrl.config.warn_missing_space;
        } else {
            // Switch codepage
            docs[d_idx].cp = cps[rng.range(cps.len())];
        }

        // Sync active view and verify exact style & warning oracle!
        let ed = &mut docs[d_idx];
        ctrl.sync_view(ed, key, L_TEXT, filenames[v_idx], false);
        let eff_cp = encoding::resolve_effective_codepage(ed.codepage(), ed.system_acp());
        let (caret_pos, sel_s, sel_e) = ed.selection_bounds();
        let active_ln = ed.line_from_position(caret_pos) as isize;
        let exp_runs = parse_runs(
            &ed.buf,
            ctrl.config.allow_multiline,
            active_ln,
            ctrl.config.reveal_mode,
            caret_pos as isize,
            sel_s as isize,
            sel_e as isize,
            eff_cp,
        );
        let mut exp_styles = vec![STYLE_DEFAULT_TEXT; ed.buf.len()];
        write_runs_to_style_buffer(0, ed.buf.len(), &exp_runs, &mut exp_styles);
        assert_eq!(
            ed.styles, exp_styles,
            "multiline style mismatch at step {step} (v={v_idx}, d={d_idx}, op={op}, ml={}, mode={:?}, cp={eff_cp})",
            ctrl.config.allow_multiline, ctrl.config.reveal_mode
        );
        checks += 1;
    }

    if verbose {
        println!(
            "[MULTILINE_FUZZ_PASS] steps={steps} checks={checks} elapsed={:.3}s",
            t0.elapsed().as_secs_f64()
        );
    }
    checks
}


/// 500,000-Step Unified Chaos Fuzzer:
/// Interleaves single-line <-> multiline switching, valid & corrupted INI hot-reloads,
/// split-view shared document editing, multi/rectangular selection CopyPlain & wrap guard,
/// Undo/Redo, circuit-breaker boundary oscillation & manual force recovery, codepage switching,
/// Ctrl+Alt+1..6 shortcuts, and bit-exact full-reparse style + CopyPlain oracle checks!
fn run_unified_chaos_fuzzer(steps: usize, verbose: bool) -> usize {
    let t0 = Instant::now();
    let mut rng = XorShift64(0xC0DE_5000_0000_3900);
    let mut checks = 0usize;

    let mut ctrl = MessengerController::new(PluginConfig::default());
    let mut docs = [
        MockEditor::new("(( 파랑 )) [[ **중요** ]]\r\n일반 줄\r\n((( 제목 )))\r\n".as_bytes(), 65001),
        MockEditor::new("(( 멀티1\r\n멀티2 ))\r\n\r\n[[ 경고 ]]".as_bytes(), 949),
    ];
    let mut undo_hist: [Vec<Vec<u8>>; 2] = [vec![docs[0].buf.clone()], vec![docs[1].buf.clone()]];
    let mut redo_hist: [Vec<Vec<u8>>; 2] = [Vec::new(), Vec::new()];
    let keys = [
        ViewCacheKey { buffer_id: 500, view_slot: 0 },
        ViewCacheKey { buffer_id: 600, view_slot: 0 },
        ViewCacheKey { buffer_id: 500, view_slot: 1 }, // split view sharing doc 0
    ];
    let filenames = ["chaos_a.txt", "chaos_b.txt", "chaos_a.txt"];
    let frags: [&[u8]; 24] = [
        b"(( ", b" ))", b"[[ ", b" ]]", b"((( ", b" )))", b"[[[ ", b" ]]]",
        b"**", b"(", b")", b"[", b"]", b"\r\n", b"\n", b"\r\n\r\n",
        "한글".as_bytes(), "🚀테스트".as_bytes(), "((오타))".as_bytes(),
        "\u{00A0}".as_bytes(), "\u{3000}".as_bytes(), b" ", b"\t", b"\x81\x5B",
    ];
    let ini_samples: [&str; 6] = [
        "[MessengerTheme]\nallow_multiline=0\nreveal_mode=smart\nwarn_missing_space=1\nmax_auto_style_bytes=2097152\n",
        "[MessengerTheme]\nallow_multiline=1\nreveal_mode=line\nwarn_missing_space=0\nmax_auto_style_bytes=2097152\n",
        "[MessengerTheme]\nallow_multiline=0\nreveal_mode=always\nwarn_missing_space=1\nmax_auto_style_bytes=64\n",
        "[MessengerTheme]\nallow_multiline=1\nreveal_mode=never\nwarn_missing_space=1\nmax_auto_style_bytes=2097152\n",
        "[MessengerTheme]\nallow_multiline=bad\nreveal_mode=garbage\nlarge_size_delta=999\nblue_rgb=zzzzzz\nmax_auto_style_bytes=-5\n",
        "[OtherSection]\nallow_multiline=1\n[MessengerTheme]\nallow_multiline=0\nreveal_mode=smart\nmax_auto_style_bytes=2097152\n",
    ];
    let actions = [
        ShortcutAction::WrapBlue,
        ShortcutAction::WrapRed,
        ShortcutAction::WrapBlueLarge,
        ShortcutAction::WrapRedLarge,
        ShortcutAction::WrapBold,
        ShortcutAction::CopyPlain,
    ];
    let cps = [65001u32, 949, 932, 936, 950];
    let rev_modes = [RevealMode::Smart, RevealMode::Line, RevealMode::Always, RevealMode::Never];

    for v_idx in 0..3 {
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        ctrl.sync_view(&mut docs[d_idx], keys[v_idx], L_TEXT, filenames[v_idx], false);
    }

    for step in 0..steps {
        let v_idx = rng.range(3);
        let d_idx = if v_idx == 2 { 0 } else { v_idx };
        let key = keys[v_idx];
        let doc_ptr = d_idx + 1;
        let op = rng.range(100);

        if op < 36 {
            // Random edit (insert/delete/replace/blank-line)
            let ed = &mut docs[d_idx];
            let old_buf = ed.buf.clone();
            let len = ed.buf.len();
            let pos = if len == 0 { 0 } else { rng.range(len + 1) };
            let del_len = if len > pos && rng.range(2) == 0 {
                rng.range((len - pos).min(20) + 1)
            } else {
                0
            };
            let mut ins = Vec::new();
            if del_len == 0 || rng.range(2) == 0 {
                for _ in 0..(1 + rng.range(2)) {
                    ins.extend_from_slice(frags[rng.range(frags.len())]);
                }
            }
            if len + ins.len() > 1024 {
                ins.clear();
            }
            ed.replace_target(pos, pos + del_len, &ins);
            ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos, old_len: del_len, new_len: ins.len() });
            if ed.buf != old_buf {
                if undo_hist[d_idx].len() > 12 {
                    undo_hist[d_idx].remove(0);
                }
                undo_hist[d_idx].push(old_buf);
                redo_hist[d_idx].clear();
            }
        } else if op < 48 {
            // Caret / Selection move
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            let a = if len == 0 { 0 } else { rng.range(len + 1) };
            let c = if len == 0 { 0 } else if rng.range(2) == 0 { a } else { rng.range(len + 1) };
            ed.set_sel(a, c);
        } else if op < 62 {
            // Ctrl+Alt+1..6 + CopyPlain exact oracle
            let act = actions[rng.range(actions.len())];
            let ed = &mut docs[d_idx];
            let old_buf = ed.buf.clone();
            let len = ed.buf.len();
            let a = if len == 0 { 0 } else { rng.range(len + 1) };
            let c = if len == 0 { 0 } else if rng.range(3) == 0 { a } else { rng.range(len + 1) };
            ed.set_sel(a, c);
            let res = ctrl.run_shortcut_with_drain(ed, key, L_TEXT, filenames[v_idx], act, |_| {});
            if act == ShortcutAction::CopyPlain && len > 0 {
                let (_, ss, se) = ed.selection_bounds();
                let (rs, re) = if se > ss { (ss, se) } else { (0, len) };
                let eff_cp = encoding::resolve_effective_codepage(ed.codepage(), ed.system_acp());
                let exp_plain = strip_plain_bytes_fast(&ed.buf[rs..re], ctrl.config.allow_multiline, eff_cp);
                assert_eq!(res.as_deref().unwrap_or(&[]), exp_plain.as_slice(), "chaos CopyPlain mismatch at step {step}");
                checks += 1;
            } else if ed.buf != old_buf {
                let old_len = old_buf.len();
                if undo_hist[d_idx].len() > 12 {
                    undo_hist[d_idx].remove(0);
                }
                undo_hist[d_idx].push(old_buf);
                redo_hist[d_idx].clear();
                ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos: 0, old_len, new_len: ed.buf.len() });
            }
        } else if op < 70 {
            // Undo / Redo
            let ed = &mut docs[d_idx];
            if rng.range(2) == 0 {
                if let Some(prev) = undo_hist[d_idx].pop() {
                    let cur_len = ed.buf.len();
                    redo_hist[d_idx].push(ed.buf.clone());
                    ed.replace_target(0, cur_len, &prev);
                    ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos: 0, old_len: cur_len, new_len: prev.len() });
                }
            } else if let Some(next) = redo_hist[d_idx].pop() {
                let cur_len = ed.buf.len();
                undo_hist[d_idx].push(ed.buf.clone());
                ed.replace_target(0, cur_len, &next);
                ctrl.on_scn_modified(key, doc_ptr, ModEditEvent { pos: 0, old_len: cur_len, new_len: next.len() });
            }
        } else if op < 78 {
            // Multi-selection / Rectangular column selection wrap guard & CopyPlain check
            let ed = &mut docs[d_idx];
            let len = ed.buf.len();
            if len >= 4 {
                let s1 = rng.range(len / 2);
                let e1 = (s1 + 1 + rng.range((len / 2 - s1).max(1))).min(len);
                let s2 = (len / 2 + rng.range((len - len / 2).max(1))).min(len);
                let e2 = (s2 + rng.range((len - s2).max(1))).min(len);
                ed.selections = 2;
                ed.extra_selections = vec![(s1, e1), (s2, e2)];
                let before = ed.buf.clone();
                let _ = ctrl.run_shortcut_with_drain(ed, key, L_TEXT, filenames[v_idx], ShortcutAction::WrapBlue, |_| {});
                assert_eq!(ed.buf, before, "multi-selection wrap guard violated at step {step}");
                let _ = ctrl.run_shortcut_with_drain(ed, key, L_TEXT, filenames[v_idx], ShortcutAction::CopyPlain, |_| {});
                ed.selections = 1;
                ed.extra_selections.clear();
                checks += 1;
            }
        } else if op < 86 {
            // INI hot-reload (valid + corrupted + circuit-breaker threshold oscillation!)
            let sample = ini_samples[rng.range(ini_samples.len())];
            ctrl.config = PluginConfig::from_ini_str(sample);
            if rng.range(4) == 0 {
                // Force enable over circuit breaker occasionally
                ctrl.set_manual_force_buffer(key.buffer_id, true);
            } else if rng.range(3) == 0 {
                ctrl.set_manual_force_buffer(key.buffer_id, false);
            }
        } else if op < 92 {
            // Toggle allow_multiline & reveal_mode
            ctrl.config.allow_multiline = !ctrl.config.allow_multiline;
            ctrl.config.reveal_mode = rev_modes[rng.range(rev_modes.len())];
        } else if op < 96 {
            // Switch codepage
            docs[d_idx].cp = cps[rng.range(cps.len())];
        } else {
            // Toggle enabled off & back on
            ctrl.config.enabled = false;
            ctrl.sync_view(&mut docs[d_idx], key, L_TEXT, filenames[v_idx], false);
            assert!(docs[d_idx].styles.iter().all(|&s| s == STYLE_DEFAULT_TEXT), "disabled styles not cleared at step {step}");
            ctrl.config.enabled = true;
            checks += 1;
        }

        // Sync active view and verify exact oracle on every step (or every 1 step when small)!
        let ed = &mut docs[d_idx];
        ctrl.sync_view(ed, key, L_TEXT, filenames[v_idx], false);
        let max_b = ctrl.config.max_auto_style_bytes;
        let is_cb_blocked = ed.buf.len() > max_b && !ctrl.is_buffer_manually_forced(key.buffer_id);
        if is_cb_blocked {
            assert!(
                ed.styles.iter().all(|&s| s == STYLE_DEFAULT_TEXT) && ed.warn_indic.iter().all(|&w| !w),
                "circuit-breaker leaked styles or warnings at step {step} (len={}, max={max_b})",
                ed.buf.len()
            );
            checks += 1;
        } else if step % 5 == 0 || ed.buf.len() <= 256 {
            let eff_cp = encoding::resolve_effective_codepage(ed.codepage(), ed.system_acp());
            let (caret_pos, sel_s, sel_e) = ed.selection_bounds();
            let active_ln = ed.line_from_position(caret_pos) as isize;
            let exp_runs = parse_runs(
                &ed.buf,
                ctrl.config.allow_multiline,
                active_ln,
                ctrl.config.reveal_mode,
                caret_pos as isize,
                sel_s as isize,
                sel_e as isize,
                eff_cp,
            );
            let mut exp_styles = vec![STYLE_DEFAULT_TEXT; ed.buf.len()];
            write_runs_to_style_buffer(0, ed.buf.len(), &exp_runs, &mut exp_styles);
            assert_eq!(
                ed.styles, exp_styles,
                "unified chaos style mismatch at step {step} (v={v_idx}, d={d_idx}, op={op}, ml={}, mode={:?}, cp={eff_cp}, len={}, max={max_b})",
                ctrl.config.allow_multiline, ctrl.config.reveal_mode, ed.buf.len()
            );
            // Also verify bit-exact warning indicator oracle across the entire document!
            let mut exp_warn = vec![false; ed.buf.len()];
            if ctrl.config.warn_missing_space && !ed.buf.is_empty() {
                if ctrl.config.allow_multiline {
                    let mut lines_vec = Vec::new();
                    for (_, s, ce, next) in LineIter::new(&ed.buf) {
                        lines_vec.push((s, ce, next));
                    }
                    let mut li = 0usize;
                    while li < lines_vec.len() {
                        if encoding::is_whitespace_only(&ed.buf, lines_vec[li].0, lines_vec[li].1, eff_cp) {
                            li += 1;
                            continue;
                        }
                        let p_start = lines_vec[li].0;
                        let mut p_end = lines_vec[li].1;
                        li += 1;
                        while li < lines_vec.len() && !encoding::is_whitespace_only(&ed.buf, lines_vec[li].0, lines_vec[li].1, eff_cp) {
                            p_end = lines_vec[li].1;
                            li += 1;
                        }
                        let p_spans = parse_segment(&ed.buf, p_start, p_end, eff_cp);
                        for w in find_missing_space_warnings(&ed.buf, p_start, p_end, &p_spans, eff_cp) {
                            let ws = w.start.min(exp_warn.len());
                            let we = (ws + w.len).min(exp_warn.len());
                            exp_warn[ws..we].fill(true);
                        }
                    }
                } else {
                    for (_, s, ce, _) in LineIter::new(&ed.buf) {
                        let l_spans = parse_segment(&ed.buf, s, ce, eff_cp);
                        for w in find_missing_space_warnings(&ed.buf, s, ce, &l_spans, eff_cp) {
                            let ws = w.start.min(exp_warn.len());
                            let we = (ws + w.len).min(exp_warn.len());
                            exp_warn[ws..we].fill(true);
                        }
                    }
                }
            }
            assert_eq!(
                ed.warn_indic, exp_warn,
                "unified chaos warning indicator mismatch at step {step} (v={v_idx}, d={d_idx}, op={op}, ml={}, warn={}, cp={eff_cp})",
                ctrl.config.allow_multiline, ctrl.config.warn_missing_space
            );
            checks += 1;
        }
    }

    if verbose {
        println!(
            "[UNIFIED_CHAOS_PASS] steps={steps} checks={checks} elapsed={:.3}s",
            t0.elapsed().as_secs_f64()
        );
    }
    checks
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--pipe") {
        run_pipe_server();
    } else if args.iter().any(|a| a == "--stateful-fuzz") {
        run_stateful_fuzzer(200_000, true);
    } else if args.iter().any(|a| a == "--multiline-fuzz") {
        run_multiline_fuzzer(50_000, true);
    } else if args.iter().any(|a| a == "--unified-chaos") {
        run_unified_chaos_fuzzer(1_000_000, true);
    } else {
        run_self_stress();
    }
}
