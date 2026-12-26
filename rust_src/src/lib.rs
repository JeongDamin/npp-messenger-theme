#![deny(unsafe_op_in_unsafe_fn)]

pub mod constants;
pub mod controller;
#[cfg(windows)]
#[cfg(feature = "e2e-selftest")]
pub mod e2e_selftest;
pub mod editor;
pub mod encoding;
pub mod index;
pub mod parser;
pub mod shortcuts;
pub mod wcag;
pub mod win32_plugin;

impl controller::MessengerController {
    /// Helper for split-view background pane lookup by Scintilla `Document*` pointer.
    pub fn find_cached_key_by_doc_ptr(
        &self,
        slot: u8,
        doc_ptr: usize,
    ) -> Option<(controller::ViewCacheKey, bool)> {
        self.find_key_for_slot_and_doc(slot, doc_ptr)
    }
}

#[cfg(test)]
mod qa_unit_tests {
    use crate::constants::*;
    use crate::controller::{MessengerController, ViewCacheKey};
    use crate::editor::{EditorOps, MockEditor};
    use crate::encoding::split_list_bullet_prefix;
    use crate::index::{CachedLine, ChunkedDocIndex, InlineSpans, InlineWarnings, TinySpan7};
    use crate::parser::{parse_segment, parse_segment_forced_table};
    use crate::shortcuts::{execute_shortcut_action, ShortcutAction};

    #[test]
    fn a1_cp950_reference_mark_bullet_mapping() {
        let (pfx_ok, _) = split_list_bullet_prefix(&[0xA1, 0xB0, b' ', b'a'], true, 950);
        assert_eq!(pfx_ok.len(), 3, "CP950 U+203B (0xA1B0) must match list bullet");
        let (pfx_ditto, _) = split_list_bullet_prefix(&[0xA1, 0xB2, b' ', b'a'], true, 950);
        assert!(pfx_ditto.is_empty(), "CP950 U+3003 ditto (0xA1B2) must NOT match");
    }

    #[test]
    fn a2_index_strip_all_into_empty_many_no_panic() {
        let idx = ChunkedDocIndex::build_from_lines(vec![CachedLine {
            byte_len: 1,
            content_len: 0,
            rel_spans: InlineSpans::Many(Box::new([])),
            rel_warnings: InlineWarnings::Empty,
        }]);
        let mut out = Vec::new();
        idx.strip_all_into(b"\n", &mut out);
        assert_eq!(out, b"\n");
    }

    #[test]
    fn a3_index_layout_sizes() {
        assert_eq!(core::mem::size_of::<TinySpan7>(), 7);
        assert_eq!(core::mem::size_of::<InlineSpans>(), 24);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<InlineWarnings>(), 24);
    }

    #[test]
    fn b2_b3_d1_ini_cr_newlines_and_section_isolation() {
        let ini = "[MessengerTheme] ; main\renabled=0\r[OtherSection] ; ignore me\renabled=1\rallow_multiline=1\r";
        let cfg = PluginConfig::from_ini_str(ini);
        assert!(!cfg.enabled, "[OtherSection] with inline comment must not override [MessengerTheme]");
        assert!(!cfg.allow_multiline, "[OtherSection] allow_multiline must be ignored");

        let updated = cfg.update_ini_preserving_comments(
            "[MessengerTheme]\nenabled=1\n\n[OtherSection]\nfoo=bar\n",
        );
        let other_pos = updated.find("[OtherSection]").expect("OtherSection preserved");
        let allow_pos = updated.find("allow_multiline=").expect("missing key inserted");
        assert!(
            allow_pos < other_pos,
            "missing keys must be inserted inside [MessengerTheme] before [OtherSection], got:\n{updated}"
        );
        let roundtrip = PluginConfig::from_ini_str(&updated);
        assert_eq!(roundtrip.enabled, cfg.enabled);
    }

    #[test]
    fn m1_m2_fast_direct_guards_dbcs_and_512b_boundary() {
        let sjis = b"\x81\x5B[[ hello ]]]";
        let sjis_spans = parse_segment(sjis, 0, sjis.len(), 932);
        assert_eq!(sjis_spans.len(), 1);
        assert_eq!(sjis_spans[0].flag, FLAG_RED);
        assert_eq!(sjis_spans[0].o_start, 2, "DBCS trail byte 0x5B must never fuse into `[[[`");
        assert!(!crate::parser::should_use_fast_direct(sjis.len(), 932));
        assert!(crate::parser::should_use_fast_direct(512, 65001));
        assert!(!crate::parser::should_use_fast_direct(513, 65001));

        let mut long_line = vec![b'a'; 500];
        long_line.extend_from_slice(b" **bold** ((( blue )))");
        assert!(long_line.len() > 512);
        let direct = parse_segment(&long_line, 0, long_line.len(), 65001);
        let forced = parse_segment_forced_table(&long_line, 0, long_line.len(), 65001);
        assert_eq!(direct, forced);
    }

    #[test]
    fn m3_m4_tinyspan7_u16_and_u8_boundaries() {
        assert!(TinySpan7::try_from_rel(65535, 65535, 65535, 65535, FLAG_BOLD).is_some());
        assert!(TinySpan7::try_from_rel(65532, 65533, 65535, 65536, FLAG_BOLD).is_some());
        assert!(TinySpan7::try_from_rel(65536, 65537, 65539, 65540, FLAG_BOLD).is_none());
        assert!(TinySpan7::try_from_rel(0, 255, 260, 261, FLAG_BOLD).is_some());
        assert!(TinySpan7::try_from_rel(0, 256, 260, 261, FLAG_BOLD).is_none());
    }

    #[test]
    fn m5_shortcut_read_only_guard_blocks_wrap_and_sets_status() {
        let mut ed = MockEditor::new(b"hello", 65001);
        ed.read_only = true;
        ed.set_sel(0, 5);
        let cfg = PluginConfig::default();
        execute_shortcut_action(&mut ed, &cfg, ShortcutAction::WrapBold);
        assert_eq!(ed.buf, b"hello");
        assert!(ed.status_bar.contains("읽기 전용"));
    }

    #[test]
    fn b4_d3_m6_controller_clears_l_text_and_l_ascii_but_not_syntax_lexer() {
        let key = ViewCacheKey { buffer_id: 1, view_slot: 0 };
        for &lang in &[L_TEXT, L_ASCII] {
            let mut ctrl = MessengerController::new(PluginConfig::default());
            let mut ed = MockEditor::new(b"**bold**", 65001);
            ctrl.sync_view(&mut ed, key, lang, "notes.txt", true);
            assert_eq!(ed.style_at(2), STYLE_BOLD);
            ctrl.sync_view(&mut ed, key, lang, "notes.log", false);
            assert_eq!(ed.style_at(2), 0, "style must be cleared for lang={lang}");
        }
        let mut ctrl = MessengerController::new(PluginConfig::default());
        let mut ed = MockEditor::new(b"**bold**", 65001);
        ctrl.sync_view(&mut ed, key, L_TEXT, "notes.txt", true);
        ed.styles[2] = 7;
        ctrl.sync_view(&mut ed, key, 22, "notes.py", false);
        assert_eq!(ed.style_at(2), 7, "syntax lexer styles must not be wiped");
    }

    #[test]
    fn b5_d2_m7_circuit_breaker_evicts_cache_clears_styles_and_warnings() {
        let mut cfg = PluginConfig::default();
        cfg.max_auto_style_bytes = 65_536;
        let mut ctrl = MessengerController::new(cfg);
        let key = ViewCacheKey { buffer_id: 7, view_slot: 0 };

        let mut ed = MockEditor::new(b"**bold** (((nospace)))\n", 65001);
        ctrl.sync_view(&mut ed, key, L_TEXT, "big.txt", true);
        assert_eq!(ed.style_at(2), STYLE_BOLD);
        assert_ne!(ed.indicator_value_at(ctrl.warn_indic_id, 9), 0, "warning indicator should be set initially");

        let mut big = ed.buf.clone();
        big.resize(70_000, b'x');
        ed.set_text_raw(&big);
        ctrl.sync_view(&mut ed, key, L_TEXT, "big.txt", false);

        assert!(ed.status_bar.contains("대용량 보호"));
        assert_eq!(ed.style_at(2), 0, "stale style must be cleared on circuit breaker");
        assert_eq!(ed.indicator_value_at(ctrl.warn_indic_id, 9), 0, "stale warning indicator must be cleared on circuit breaker");
    }

    #[test]
    fn b6_shortcuts_multiline_utf8_mid_char_boundary_snap() {
        let text = "가나다\n라마바".as_bytes();
        let mut ed = MockEditor::new(text, 65001);
        ed.set_sel(1, 14);
        let cfg = PluginConfig::default();
        execute_shortcut_action(&mut ed, &cfg, ShortcutAction::WrapBold);
        assert!(
            core::str::from_utf8(&ed.buf).is_ok(),
            "multiline wrap with mid-UTF-8 selection must preserve valid UTF-8, got: {:?}",
            ed.buf
        );
    }

    #[test]
    fn d6_theme_sig_detects_custom_rgb_change() {
        let mut ctrl = MessengerController::new(PluginConfig::default());
        let key = ViewCacheKey { buffer_id: 9, view_slot: 0 };
        let mut ed = MockEditor::new(b"((( blue )))", 65001);
        ctrl.sync_view(&mut ed, key, L_TEXT, "color.txt", true);
        let before_blue = ed.style_fore[STYLE_BLUE_LARGE_UL as usize];
        ctrl.config.light_blue_rgb = (10, 20, 200);
        ctrl.sync_view(&mut ed, key, L_TEXT, "color.txt", false);
        let after_blue = ed.style_fore[STYLE_BLUE_LARGE_UL as usize];
        assert_ne!(before_blue, after_blue, "changing custom RGB must trigger style reconfiguration");
    }

    #[test]
    fn e1_updateui_hscroll_gate_skips_clean_and_runs_on_pending_or_unstyled() {
        let mut ctrl = MessengerController::new(PluginConfig::default());
        let key = ViewCacheKey { buffer_id: 11, view_slot: 0 };
        let mut ed = MockEditor::new(b"(( blue ))\n", 65001);
        let dptr = ed.doc_pointer();
        assert!(!ctrl.can_skip_non_content_updateui(key, dptr, ed.doc_len(), ed.end_styled()));

        ctrl.sync_view(&mut ed, key, L_TEXT, "hscroll.txt", true);
        assert!(
            ctrl.can_skip_non_content_updateui(key, dptr, ed.doc_len(), ed.end_styled()),
            "clean styled buffer must fast-skip H_SCROLL / resize SCN_UPDATEUI"
        );
        assert!(!ctrl.can_skip_non_content_updateui(key, dptr, ed.doc_len(), ed.doc_len() - 1));
        ctrl.on_scn_modified(key, dptr, crate::controller::ModEditEvent { pos: 0, old_len: 0, new_len: 1 });
        assert!(!ctrl.can_skip_non_content_updateui(key, dptr, ed.doc_len() + 1, ed.doc_len() + 1));
    }

    #[test]
    fn e2_communication_info_abi_and_version_sync() {
        assert_eq!(PLUGIN_VERSION, "4.2.6");
        assert_eq!(MT_PLUGIN_VERSION_HEX, 0x0004_0206);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<crate::win32_plugin::CommunicationInfo>(), 24);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(core::mem::size_of::<crate::win32_plugin::CommunicationInfo>(), 12);
    }

    #[test]
    fn e3_dynamic_warn_indicator_id_propagates_to_controller() {
        let mut ctrl = MessengerController::new(PluginConfig::default());
        ctrl.warn_indic_id = 9;
        let key = ViewCacheKey { buffer_id: 12, view_slot: 0 };
        let mut ed = MockEditor::new(b"((nospace))", 65001);
        ctrl.sync_view(&mut ed, key, L_TEXT, "indic.txt", true);
        assert_eq!(ed.indicator_value_at(9, 0), 1, "allocated indicator 9 must receive space-typo hint");
        assert_eq!(ed.indicator_value_at(INDIC_SPACE_WARN_DEFAULT, 0), 0, "default indicator 21 must remain untouched");
    }

    #[test]
    fn e4_bug12_shared_doc_split_view_reveal_mode_oscillation() {
        let mut cfg = PluginConfig::default();
        cfg.reveal_mode = RevealMode::Always;
        let mut ctrl = MessengerController::new(cfg);
        let k0 = ViewCacheKey { buffer_id: 1, view_slot: 0 };
        let k1 = ViewCacheKey { buffer_id: 1, view_slot: 1 };
        let mut ed = MockEditor::new(b"(( line1 ))\n\n(( line3 ))\n", 65001);
        ed.set_sel(12, 12);

        ctrl.sync_view(&mut ed, k0, L_TEXT, "shared.txt", true);
        assert_eq!(ed.style_at(0), STYLE_DIM_MARKER);
        ctrl.sync_view(&mut ed, k1, L_TEXT, "shared.txt", false);

        ctrl.config.reveal_mode = RevealMode::Never;
        ctrl.sync_view(&mut ed, k1, L_TEXT, "shared.txt", false);
        assert_eq!(ed.style_at(0), STYLE_HIDDEN);

        ctrl.config.reveal_mode = RevealMode::Always;
        ctrl.sync_view(&mut ed, k0, L_TEXT, "shared.txt", false);
        assert_eq!(ed.style_at(0), STYLE_DIM_MARKER, "Pane 0 must detect shared-doc reveal_mode change");
    }

    #[test]
    fn e5_corporate_exact_hex_colors_bold_and_ini_migration() {
        let mut ctrl = MessengerController::new(PluginConfig::default());
        let key = ViewCacheKey { buffer_id: 21, view_slot: 0 };
        let mut ed = MockEditor::new(b"(( blue )) [[ red ]] ((( lblue ))) [[[ lred ]]]", 65001);
        ctrl.sync_view(&mut ed, key, L_TEXT, "msg.txt", true);

        // Exact #0000FF and #FF0000 on white background + Bold ON by default!
        assert_eq!(ed.style_fore[STYLE_BLUE as usize], (0, 0, 255));
        assert_eq!(ed.style_fore[STYLE_RED as usize], (255, 0, 0));
        assert!(ed.style_bold[STYLE_BLUE as usize]);
        assert!(ed.style_bold[STYLE_RED as usize]);
        assert!(ed.style_bold[STYLE_BLUE_LARGE_UL as usize]);
        assert!(ed.style_bold[STYLE_RED_LARGE_UL as usize]);

        // Verify #RRGGBB hex syntax in INI
        let hex_cfg = PluginConfig::from_ini_str("[MessengerTheme]\nlight_blue_rgb=#0000FF\nlight_red_rgb=#FF0000\ncolor_bold=0\n");
        assert_eq!(hex_cfg.light_blue_rgb, (0, 0, 255));
        assert_eq!(hex_cfg.light_red_rgb, (255, 0, 0));
        assert!(!hex_cfg.color_bold);

        // Verify seamless upgrade from v4.2.4 INI defaults
        let old_v424_ini = "; Notepad++ 사내메신저 테마 (MessengerTheme v4.2.4) 설정 파일\r\n[MessengerTheme]\r\nenabled=1\r\nreveal_mode=never\r\nlight_blue_rgb=0,74,173\r\nlight_red_rgb=212,42,32\r\n";
        let mut mig_cfg = PluginConfig::from_ini_str(old_v424_ini);
        assert!(mig_cfg.migrate_pre_v425_defaults(old_v424_ini));
        assert_eq!(mig_cfg.light_blue_rgb, (0, 0, 255));
        assert_eq!(mig_cfg.light_red_rgb, (255, 0, 0));
        assert!(mig_cfg.color_bold);
        assert_eq!(mig_cfg.reveal_mode, RevealMode::Never);
    }

    #[test]
    fn e6_tab_and_window_focus_return_heals_wiped_styles_and_large_font() {
        let mut ctrl = MessengerController::new(PluginConfig::default());
        let key = ViewCacheKey { buffer_id: 31, view_slot: 0 };
        let mut ed = MockEditor::new(b"(( blue )) ((( bigblue ))) [[ red ]]\r\n", 65001);
        ed.set_sel(30, 30);
        ctrl.sync_view(&mut ed, key, L_TEXT, "2026.12.26 업무메모", true);

        assert!(!ed.style_visible[STYLE_HIDDEN as usize]);
        assert_eq!(ed.style_fore[STYLE_BLUE as usize], (0, 0, 255));
        assert_eq!(ed.style_size[STYLE_BLUE_LARGE_UL as usize], 13);
        assert_eq!(ed.style_at(0), STYLE_HIDDEN);
        assert_eq!(ed.style_at(3), STYLE_BLUE);
        assert_eq!(ed.style_at(15), STYLE_BLUE_LARGE_UL);

        // Simulate Notepad++ `activateBuffer` / `SCI_STYLECLEARALL` + `LexNull` wiping both ViewStyle AND Document style bytes!
        ed.style_visible = [true; 256];
        ed.style_fore = [(0, 0, 0); 256];
        ed.style_bold = [false; 256];
        ed.style_size = [10; 256];
        ed.styles.fill(0);
        ed.end_styled_pos = ed.buf.len(); // LexNull sets endStyled = doc_len!

        // Returning from another tab or window calls `sync_view(..., force_full = false)`!
        ctrl.sync_view(&mut ed, key, L_TEXT, "2026.12.26 업무메모", false);

        assert!(!ed.style_visible[STYLE_HIDDEN as usize], "STYLE_HIDDEN visibility must be restored to false");
        assert_eq!(ed.style_fore[STYLE_BLUE as usize], (0, 0, 255), "#0000FF must be restored");
        assert_eq!(ed.style_fore[STYLE_RED as usize], (255, 0, 0), "#FF0000 must be restored");
        assert!(ed.style_bold[STYLE_BLUE as usize], "bold must be restored");
        assert_eq!(ed.style_size[STYLE_BLUE_LARGE_UL as usize], 13, "+3pt large size must be restored");
        assert_eq!(ed.style_at(0), STYLE_HIDDEN, "marker style byte must be repainted");
        assert_eq!(ed.style_at(3), STYLE_BLUE, "blue body style byte must be repainted");
        assert_eq!(ed.style_at(15), STYLE_BLUE_LARGE_UL, "large blue body style byte must be repainted");
    }
}
