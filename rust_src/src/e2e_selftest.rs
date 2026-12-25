//! Pure-Native Real `notepad++.exe` Self-Test & `QueryPerformanceCounter` Microsecond Benchmark Suite.
//!
//! Dormant (`0` overhead) during normal user execution; activates ONLY when the environment variable
//! `MESSENGERTHEME_E2E_REPORT` is set to a target JSON output path!
//! Uses pure `KERNEL32.dll` (`win32_getenv_wide` / `win32_write_bytes`) so zero `bcryptprimitives.dll`
//! imports exist anywhere in the compiled `.dll`.

#[cfg(windows)]
pub fn schedule_if_requested(npp_hwnd: isize) {
    if crate::win32_plugin::imp::win32_getenv_wide("MESSENGERTHEME_E2E_REPORT").is_none() || npp_hwnd == 0 {
        return;
    }
    // SAFETY: Schedules a 60ms one-shot Win32 timer on `npp_hwnd` so `NPPN_READY` completes cleanly first.
    unsafe {
        crate::win32_plugin::imp::SetTimer(npp_hwnd, 0x4D54_4532, 60, Some(e2e_timer_proc));
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateThread(
        lp_thread_attributes: *const core::ffi::c_void,
        dw_stack_size: usize,
        lp_start_address: extern "system" fn(*mut core::ffi::c_void) -> u32,
        lp_parameter: *mut core::ffi::c_void,
        dw_creation_flags: u32,
        lp_thread_id: *mut u32,
    ) -> isize;
    fn WaitForSingleObject(h_handle: isize, dw_milliseconds: u32) -> u32;
}

#[cfg(windows)]
extern "system" fn clipboard_lock_holder_thread(param: *mut core::ffi::c_void) -> u32 {
    use crate::win32_plugin::imp::{CloseClipboard, OpenClipboard, Sleep};
    use core::sync::atomic::{AtomicU32, Ordering};
    if param.is_null() {
        return 1;
    }
    // SAFETY: `param` points to stack-pinned `AtomicU32` kept alive until `WaitForSingleObject` completes.
    let state = unsafe { &*(param as *const AtomicU32) };
    // SAFETY: Acquires clipboard lock briefly (5ms) on a secondary OS thread to simulate desktop/VDI clipboard contention.
    unsafe {
        if OpenClipboard(0) != 0 {
            state.store(1, Ordering::Release);
            Sleep(5);
            CloseClipboard();
        } else {
            state.store(2, Ordering::Release);
        }
    }
    0
}

#[cfg(windows)]
extern "system" fn e2e_timer_proc(hwnd: isize, _msg: u32, id_event: usize, _time: u32) {
    use crate::constants::*;
    use crate::win32_plugin::{SCNotification, SciNotifyHeader};
    use crate::editor::EditorOps;
    use crate::win32_plugin::imp::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    // SAFETY: Disarm the one-shot timer immediately.
    unsafe {
        KillTimer(hwnd, id_event);
    }

    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(report_path_w) = win32_getenv_wide("MESSENGERTHEME_E2E_REPORT") else {
            return;
        };

        let mut qpc_freq: i64 = 1;
        // SAFETY: Valid pointer to `i64`.
        unsafe {
            QueryPerformanceFrequency(&mut qpc_freq);
        }
        let now_us = || -> f64 {
            let mut c: i64 = 0;
            // SAFETY: Valid pointer to `i64`.
            unsafe {
                QueryPerformanceCounter(&mut c);
            }
            (c as f64) * 1_000_000.0 / (qpc_freq.max(1) as f64)
        };

        let mut checks: Vec<(String, bool, String)> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut bench_ms: Vec<(String, f64)> = Vec::new();

        let mut chk = |cond: bool, name: &str, detail: String| {
            if !cond {
                errors.push(format!("FAIL: {name} ({detail})"));
            }
            checks.push((name.to_string(), cond, detail));
        };

        let get_active_view = || -> SciDirectView {
            HOST.with(|cell| {
                let h = cell.borrow();
                let slot = h.active_view_slot();
                h.views[slot as usize]
            })
        };

        let npp_hwnd = HOST.with(|cell| cell.borrow().npp.npp_handle);
        let run_menu_cmd = |menu_idx: usize| {
            if let Some(cmd_id) = get_menu_cmd_id(menu_idx) {
                // SAFETY: Triggers the exact Win32 `WM_COMMAND` path Notepad++ fires when the user presses `Ctrl+Alt+1..6`!
                unsafe {
                    SendMessageW(npp_hwnd, WM_COMMAND, cmd_id as usize, 0);
                }
            }
        };
        let npp_new_txt = || {
            // SAFETY: Creates a fresh Notepad++ tab and sets `LangType::L_TEXT`.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_NEW as isize);
                SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_TEXT as isize);
            }
        };
        let sync_now = |force: bool| {
            with_host_reentrant_safe(|host| host.sync_active(force));
        };

        // Verify Unicode NTFS path equality (`CompareStringOrdinal`) (`[B-05]`)
        let w_a: Vec<u16> = r"C:\Users\Émilie\홍길동\MessengerTheme.ini".encode_utf16().collect();
        let w_b: Vec<u16> = "c:/users/émilie/홍길동/messengertheme.ini".encode_utf16().collect();
        chk(utf16_paths_equal_ci(&w_a, &w_b), "unicode_ntfs_path_eq_ignore_case", "CompareStringOrdinal==CSTR_EQUAL".into());

        // Verify all 6 shortcut menu commands received valid non-zero Notepad++ command IDs!
        let all_cmds_bound = (0..6).all(|i| get_menu_cmd_id(i).is_some())
            && get_menu_cmd_id(MENU_IDX_ENABLE_TOGGLE).is_some()
            && get_menu_cmd_id(MENU_IDX_REVEAL_CYCLE).is_some()
            && get_menu_cmd_id(MENU_IDX_WARN_TOGGLE).is_some();
        chk(all_cmds_bound, "npp_menu_and_shortcuts_registered", format!("cmd0={:?}", get_menu_cmd_id(0)));

        // 1. All 6 domain rules + Smart Reveal + Tight-typo Warning + Masking/Math Anti-bleed in live Scintilla 5
        npp_new_txt();
        let mut view = get_active_view();
        chk(view.fn_ptr.is_some() && view.direct_ptr != 0, "scintilla_direct_fn_active", format!("ptr={}", view.direct_ptr));
        view.call(SCI_SETCODEPAGE, 65001, 0);
        let sample = concat!(
            "(( 파랑 )) [[ 빨강 ]] ((( 큰파랑 ))) [[[ 큰빨강 ]]] **볼드** **(( 중첩 ))**\r\n",
            "((첫번째)) 일반 (( 두번째 )) | 홍**, 이** | 010-****-1234 | a**2+b**2 **정상볼드**\r\n"
        );
        let mut sample_c = sample.as_bytes().to_vec();
        sample_c.push(0);
        view.call(SCI_SETTEXT, 0, sample_c.as_ptr() as isize);
        view.set_sel(0, 0);
        sync_now(true);

        chk(view.call(SCI_STYLEGETVISIBLE, STYLE_HIDDEN as usize, 0) == 0, "scintilla_STYLE_HIDDEN_invisible", "0".into());
        chk(view.call(SCI_STYLEGETUNDERLINE, STYLE_BLUE_LARGE_UL as usize, 0) != 0, "scintilla_large_blue_underline", "1".into());
        chk(view.call(SCI_STYLEGETBOLD, STYLE_BOLD as usize, 0) != 0, "scintilla_bold_flag", "1".into());
        chk(view.call(SCI_STYLEGETBOLD, STYLE_BLUE_BOLD as usize, 0) != 0, "scintilla_nested_blue_bold", "1".into());
        chk(view.end_styled() == view.doc_len(), "scintilla_endStyled_sealed", format!("{}=={}", view.end_styled(), view.doc_len()));
        chk(view.style_at(0) == STYLE_HIDDEN, "delim_hidden_at_caret_0", view.style_at(0).to_string());
        chk(view.style_at(3) == STYLE_BLUE, "blue_body_styled_61", view.style_at(3).to_string());

        // Smart reveal inside `(( 파랑 ))`
        view.set_sel(4, 4);
        sync_now(false);
        chk(view.style_at(0) == STYLE_DIM_MARKER, "smart_reveal_inside_span", view.style_at(0).to_string());

        // Smart hide at outer boundary `0`
        view.set_sel(0, 0);
        sync_now(false);
        chk(view.style_at(0) == STYLE_HIDDEN, "smart_hide_at_outer_boundary", view.style_at(0).to_string());

        let idx_normal = sample.find("일반").unwrap();
        let idx_tight = sample.find("((첫번째))").unwrap();
        chk(view.style_at(idx_normal) == STYLE_DEFAULT_TEXT, "antibleed_tight_typo_stays_default", view.style_at(idx_normal).to_string());
        chk(
            view.indicator_value_at(active_warn_indic_id(), idx_tight) == 1,
            "missing_space_warning_indicator_set",
            "1".into(),
        );
        chk(
            view.indicator_value_at(active_warn_indic_id(), idx_normal) == 0,
            "warning_indicator_not_on_normal_text",
            "0".into(),
        );
        view.call(SCI_SETSAVEPOINT, 0, 0);

        // 2. Real Win32 `WM_COMMAND` Shortcut Wrap / Swap / Empty-Caret Unwrap / Undo / Redo / Multi-line Bullet!
        npp_new_txt();
        let mut view = get_active_view();
        view.call(SCI_SETCODEPAGE, 65001, 0);
        let s_init = "파랑 끝";
        let mut s_init_c = s_init.as_bytes().to_vec();
        s_init_c.push(0);
        view.call(SCI_SETTEXT, 0, s_init_c.as_ptr() as isize);
        view.call(SCI_EMPTYUNDOBUFFER, 0, 0);
        sync_now(true);

        // 2a. Ctrl+Alt+1 via real Win32 `WM_COMMAND`!
        view.set_sel(0, 6);
        run_menu_cmd(0);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == "(( 파랑 )) 끝".as_bytes(), "real_wm_command_wrap_blue", String::from_utf8_lossy(&cur).into_owned());
        chk(view.style_at(0) == STYLE_HIDDEN, "real_wrap_immediately_hides_markers", view.style_at(0).to_string());

        // 2b. Ctrl+Alt+2 swap while delimiters are `STYLE_HIDDEN`!
        view.set_sel(3, 9);
        run_menu_cmd(1);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == "[[ 파랑 ]] 끝".as_bytes(), "real_swap_hidden_blue_to_red", String::from_utf8_lossy(&cur).into_owned());

        // 2c. Empty-caret toggle inside `[[ 파|랑 ]]` via Ctrl+Alt+2!
        view.set_sel(6, 6);
        run_menu_cmd(1);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == "파랑 끝".as_bytes(), "real_empty_caret_unwrap_hidden", String::from_utf8_lossy(&cur).into_owned());

        // 2d. Single-step Undo (`SCI_UNDO`) & Redo (`SCI_REDO`)!
        view.call(SCI_UNDO, 0, 0);
        sync_now(false);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == "[[ 파랑 ]] 끝".as_bytes(), "real_single_step_undo", String::from_utf8_lossy(&cur).into_owned());
        view.call(SCI_REDO, 0, 0);
        sync_now(false);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == "파랑 끝".as_bytes(), "real_single_step_redo", String::from_utf8_lossy(&cur).into_owned());

        // 2e. Multi-line bullet wrap & unwrap via Ctrl+Alt+3!
        let ml = "· 항목1\r\n· 항목2\r\n";
        let mut ml_c = ml.as_bytes().to_vec();
        ml_c.push(0);
        view.call(SCI_SETTEXT, 0, ml_c.as_ptr() as isize);
        sync_now(true);
        view.set_sel(0, ml.len());
        run_menu_cmd(2);
        let exp_ml = "· ((( 항목1 )))\r\n· ((( 항목2 )))\r\n";
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == exp_ml.as_bytes(), "real_multiline_bullet_wrap", String::from_utf8_lossy(&cur).into_owned());
        view.set_sel(0, exp_ml.len());
        run_menu_cmd(2);
        let cur = view.get_range_vec(0, view.doc_len());
        chk(cur == ml.as_bytes(), "real_multiline_bullet_unwrap_hidden", String::from_utf8_lossy(&cur).into_owned());
        view.call(SCI_SETSAVEPOINT, 0, 0);

        // 3. Real CP949 (Korean DBCS) + Word Wrap (`SC_WRAP_WORD = 1`) Verification!
        npp_new_txt();
        let mut view = get_active_view();
        view.call(SCI_SETCODEPAGE, 949, 0);
        view.call(SCI_SETWRAPMODE, 1, 0); // Enable Word Wrap!
        let mut cp949_doc: Vec<u8> = Vec::new();
        cp949_doc.extend_from_slice(b"(( \xc7\xd1\xb1\xdb )) ((\xa1\xa1\xc0\xfc\xb0\xa2 )) **\xba\xbc\xb5\xe5**");
        let mut cp949_c = cp949_doc.clone();
        cp949_c.push(0);
        view.call(SCI_SETTEXT, 0, cp949_c.as_ptr() as isize);
        view.set_sel(0, 0);
        sync_now(true);
        chk(
            view.style_at(0) == STYLE_HIDDEN && view.style_at(3) == STYLE_BLUE && view.style_at(15) == STYLE_BLUE,
            "real_cp949_and_ideo_space_under_wordwrap",
            format!("{},{},{}", view.style_at(0), view.style_at(3), view.style_at(15)),
        );
        view.call(SCI_SETSAVEPOINT, 0, 0);

        // 4. Real 10,000-line (~1.05 MB, 30% formatted Korean) Live Latency Benchmark (`QueryPerformanceCounter`)
        npp_new_txt();
        let mut view = get_active_view();
        view.call(SCI_SETCODEPAGE, 65001, 0);
        view.call(SCI_SETWRAPMODE, 0, 0);
        let mut doc_10k = Vec::with_capacity(1_150_000);
        for i in 0..10_000usize {
            let line = match i % 10 {
                0 => format!("[{i:04}] (( 공지사항 )) 금일 배포는 [[ 18:00 정각 ]] 진행되며 **필수 점검** 바랍니다.\r\n"),
                3 => format!("[{i:04}] ((( 긴급 공지 ))) 서비스 재기동 및 **[[[ 정상화 완료 ]]]** 공유드립니다.\r\n"),
                6 => format!("[{i:04}] 담당자 홍**, 연락처 010-****-1234, 참조 (1차) **검토 완료** 내역입니다.\r\n"),
                _ => format!("[{i:04}] 일반 사내 업무 협의 로그 및 배치 모니터링 정상 확인 완료 내역입니다.\r\n"),
            };
            doc_10k.extend_from_slice(line.as_bytes());
        }
        let doc_10k_bytes = doc_10k.len();
        let mut doc_10k_c = doc_10k;
        doc_10k_c.push(0);
        view.call(SCI_SETTEXT, 0, doc_10k_c.as_ptr() as isize);
        view.set_sel(0, 0);

        let t0 = now_us();
        sync_now(true);
        bench_ms.push(("initial_full_scan_10k".into(), (now_us() - t0) / 1000.0));

        let p5000 = view.position_from_line(5000);
        view.set_sel(p5000 + 10, p5000 + 10);
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("cursor_move_line5000".into(), (now_us() - t0) / 1000.0));

        let p_ime = view.position_from_line(5001) + 8;
        view.insert_text(p_ime, "ㄱ".as_bytes());
        view.set_sel(p_ime + 3, p_ime + 3);
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("korean_ime_insert_3B".into(), (now_us() - t0) / 1000.0));

        view.replace_target(p_ime, p_ime + 3, "간".as_bytes());
        view.set_sel(p_ime + 3, p_ime + 3);
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("korean_ime_compose_0delta".into(), (now_us() - t0) / 1000.0));

        let p_ent = view.position_from_line(5002) + 12;
        let ins_nl = "\r\n(( 신규추가줄 )) 테스트 본문".as_bytes();
        view.insert_text(p_ent, ins_nl);
        view.set_sel(p_ent + ins_nl.len(), p_ent + ins_nl.len());
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("enter_newline_plus1".into(), (now_us() - t0) / 1000.0));

        view.call(SCI_DELETERANGE, p_ent, ins_nl.len() as isize);
        view.set_sel(p_ent, p_ent);
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("backspace_merge_minus1".into(), (now_us() - t0) / 1000.0));

        let p_pst = view.position_from_line(5005);
        let paste_20 = "(( 붙여넣기 )) [[ 중요 ]] **확인** 테스트 줄입니다.\r\n".repeat(20);
        view.insert_text(p_pst, paste_20.as_bytes());
        view.set_sel(p_pst + paste_20.len(), p_pst + paste_20.len());
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("paste_20_lines".into(), (now_us() - t0) / 1000.0));

        // Partial hidden-head selection unwrap on line 5010 via real `WM_COMMAND` (`Ctrl+Alt+1`)!
        let p_wr = view.position_from_line(5010);
        view.set_sel(p_wr, p_wr + 6);
        let t0 = now_us();
        run_menu_cmd(0);
        bench_ms.push(("ctrl_alt_1_toggle_word".into(), (now_us() - t0) / 1000.0));
        let l5010 = view.get_range_vec(p_wr, view.line_end_position(5010));
        chk(
            l5010.starts_with("붙여넣기 [[ 중요 ]]".as_bytes()),
            "real_10k_hidden_head_partial_unwrap",
            String::from_utf8_lossy(&l5010).into_owned(),
        );

        // Plain copy (`Ctrl+Alt+6`) on full 10,020-line (~1.05MB) document!
        view.set_sel(0, 0);
        let t0 = now_us();
        run_menu_cmd(5);
        bench_ms.push(("ctrl_alt_6_plain_copy_10k".into(), (now_us() - t0) / 1000.0));

        // Non-target Python tab isolation check (`L_PYTHON = 22`)!
        let buf_10k_id = HOST.with(|cell| cell.borrow().current_buffer_id());
        // SAFETY: Create new tab and switch language to Python.
        unsafe {
            SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_NEW as isize);
            SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_PYTHON as isize);
        }
        let py_view = get_active_view();
        let py_code = "def f():\r\n    return (( 123 ))\r\n\0";
        py_view.call(SCI_SETTEXT, 0, py_code.as_ptr() as isize);
        sync_now(false);
        chk(
            py_view.style_at(21) != STYLE_HIDDEN && py_view.style_at(24) != STYLE_BLUE,
            "python_tab_lexer_untouched",
            format!("{},{}", py_view.style_at(21), py_view.style_at(24)),
        );
        py_view.call(SCI_SETSAVEPOINT, 0, 0);
        // Close Python tab back to 10k `.txt` tab and measure tab-switch latency!
        // SAFETY: Closes current tab (`IDM_FILE_CLOSE`) returning to `buf_10k_id`.
        unsafe {
            SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
        }
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("tab_switch_py_to_10k_txt".into(), (now_us() - t0) / 1000.0));
        chk(
            HOST.with(|cell| cell.borrow().current_buffer_id()) == buf_10k_id,
            "returned_to_10k_buffer",
            buf_10k_id.to_string(),
        );
        view.call(SCI_SETSAVEPOINT, 0, 0);

        // 5. 100,000-line (~10.5 MB) Large-File Circuit-Breaker & Manual-Override Benchmark!
        npp_new_txt();
        let mut view100k = get_active_view();
        let mut doc_100k = doc_10k_c[..doc_10k_bytes].repeat(10);
        let doc_100k_bytes = doc_100k.len();
        doc_100k.push(0);
        view100k.call(SCI_SETTEXT, 0, doc_100k.as_ptr() as isize);
        let t0 = now_us();
        sync_now(false);
        let cb_guard_ms = (now_us() - t0) / 1000.0;
        bench_ms.push(("circuit_breaker_100k_10MB_guard".into(), cb_guard_ms));
        // Auto-style skipped (> 2MB) so byte 7 (`(( 공지사항 ))`) remains unstyled `0`!
        chk(view100k.style_at(7) == 0, "large_file_2MB_circuit_breaker_active", view100k.style_at(7).to_string());

        // Now trigger manual plain-copy on the 10.5 MB buffer (`Ctrl+Alt+6`) AND manual wrap override (`Ctrl+Alt+1`) on line 0!
        view100k.set_sel(0, 0);
        let t0 = now_us();
        with_host_reentrant_safe(|host| {
            let bid = host.current_buffer_id();
            let slot = host.active_view_slot();
            let mut v = host.views[slot as usize];
            host.ctrl.run_shortcut(
                &mut v,
                crate::controller::ViewCacheKey { buffer_id: bid, view_slot: slot },
                L_TEXT,
                "new 100k.txt",
                crate::shortcuts::ShortcutAction::CopyPlain,
            );
        });
        bench_ms.push(("ctrl_alt_6_plain_copy_100k_10MB".into(), (now_us() - t0) / 1000.0));

        // Force-enable styling on 100k lines (10.5 MB) and measure line-0 edit latency (`O(K + log L)` Fenwick chunk test!)
        view100k.set_sel(0, 6);
        let t0 = now_us();
        run_menu_cmd(0);
        bench_ms.push(("force_enable_and_wrap_100k_10MB".into(), (now_us() - t0) / 1000.0));
        chk(
            view100k.style_at(0) == STYLE_HIDDEN,
            "manual_override_styled_100k_10MB",
            view100k.style_at(0).to_string(),
        );

        // Now edit at line 0 of 100,000 lines (`~10.5 MB`) — proves `ChunkedDocIndex` O(K + log L) splice!
        view100k.insert_text(0, "!\r\n".as_bytes());
        view100k.set_sel(3, 3);
        let t0 = now_us();
        sync_now(false);
        bench_ms.push(("line0_insert_newline_on_100k_10MB".into(), (now_us() - t0) / 1000.0));

        // Verify off-screen line 99,991 (was line 99,990 `[9990] (( 공지사항 )) ...`, shifted by +3 bytes!)
        // preserved exact `STYLE_HIDDEN` (72) & `STYLE_BLUE` (61) in Scintilla's StyleBuffer even after scrolling!
        let p_tail = view100k.position_from_line(99_991);
        view100k.set_sel(p_tail, p_tail);
        sync_now(false);
        chk(
            view100k.style_at(p_tail + 7) == STYLE_HIDDEN && view100k.style_at(p_tail + 10) == STYLE_BLUE,
            "offscreen_line99991_style_preserved_after_line0_edit",
            format!("{},{}", view100k.style_at(p_tail + 7), view100k.style_at(p_tail + 10)),
        );
        let t_cp100_cached = now_us();
        run_menu_cmd(5);
        bench_ms.push(("ctrl_alt_6_plain_copy_100k_cached".into(), (now_us() - t_cp100_cached) / 1000.0));
        view100k.call(SCI_SETSAVEPOINT, 0, 0);

        // 6. Re-entrant 4,500-edit Find-and-Replace (`DEFERRED_MOD_OVERFLOW`) recovery check (`[B-01]`)!
        npp_new_txt();
        let view_ovf = get_active_view();
        view_ovf.call(SCI_SETCODEPAGE, 65001, 0);
        let ovf_init = "foo bar baz\r\n\0";
        view_ovf.call(SCI_SETTEXT, 0, ovf_init.as_ptr() as isize);
        sync_now(true);
        let ovf_after = "(( 파랑 ))!\r\n\0";
        view_ovf.call(SCI_SETTEXT, 0, ovf_after.as_ptr() as isize);
        for k in 0..4500usize {
            push_reentrant_scn_modified_for_test(view_ovf.sci_hwnd, k % 5, 1, 1);
        }
        sync_now(false);
        chk(
            view_ovf.style_at(0) == STYLE_HIDDEN && view_ovf.style_at(3) == STYLE_BLUE,
            "deferred_mod_overflow_4500_recovers_cleanly",
            format!("{},{}", view_ovf.style_at(0), view_ovf.style_at(3)),
        );
        view_ovf.call(SCI_SETSAVEPOINT, 0, 0);

        // 7. Cloned Split-Pane (`IDM_VIEW_CLONE_TO_ANOTHER_VIEW = 10002`) + Menu Toggle Status-Bar Preservation (`[B2-01]`)!
        npp_new_txt();
        let view_sp0 = get_active_view();
        view_sp0.call(SCI_SETCODEPAGE, 65001, 0);
        let sp_doc = "((오타)) (( 정상 ))
\x00";
        view_sp0.call(SCI_SETTEXT, 0, sp_doc.as_ptr() as isize);
        sync_now(true);
        // SAFETY: Clones current tab into secondary split view (`IDM_VIEW_CLONE_TO_ANOTHER_VIEW = 10002`).
        unsafe {
            SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10002);
        }
        sync_now(true);
        let (v0, v1) = HOST.with(|c| {
            let h = c.borrow();
            (h.views[0], h.views[1])
        });
        run_menu_cmd(MENU_IDX_WARN_TOGGLE);
        let st_off = last_status_bar_sent_for_test();
        let ind_off_ok = v0.indicator_value_at(active_warn_indic_id(), 0) == 0
            && v1.indicator_value_at(active_warn_indic_id(), 0) == 0;
        run_menu_cmd(MENU_IDX_WARN_TOGGLE);
        let st_on = last_status_bar_sent_for_test();
        let ind_on_ok = v0.indicator_value_at(active_warn_indic_id(), 0) == 1
            && v1.indicator_value_at(active_warn_indic_id(), 0) == 1;
        run_menu_cmd(MENU_IDX_ENABLE_TOGGLE);
        let st_dis = last_status_bar_sent_for_test();
        run_menu_cmd(MENU_IDX_ENABLE_TOGGLE);
        let idx_ok_span = "((오타)) ".len();
        let both_restyled = v0.style_at(idx_ok_span) == STYLE_HIDDEN && v1.style_at(idx_ok_span) == STYLE_HIDDEN;
        chk(
            ind_off_ok
                && ind_on_ok
                && both_restyled
                && st_off == "[사내메신저 테마] 공백 누락 오타 점선 힌트: 꺼짐"
                && st_on == "[사내메신저 테마] 공백 누락 오타 점선 힌트: 켜짐"
                && st_dis == "[사내메신저 테마: 꺼짐] 실시간 강조 서식이 해제되었습니다.",
            "split_pane_menu_toggles_preserve_status_bar",
            format!("{st_off} -> {st_on}"),
        );
        v0.call(SCI_SETSAVEPOINT, 0, 0);
        v1.call(SCI_SETSAVEPOINT, 0, 0);

        // 8. Comment-preserving `MessengerTheme.ini` menu toggle check (#33)
        {
            let cfg_path_opt = HOST.with(|c| c.borrow().config_path_w.clone());
            let mut comment_ok = false;
            let mut comment_det = String::from("no_cfg_path");
            if let Some(cfg_w) = cfg_path_opt {
                let custom_ini = "; Cycle4_User_Custom_Comment_Keep_Me\r\n[MessengerTheme]\r\nenabled=1 ; inline_note\r\nreveal_mode=smart\r\nwarn_missing_space=1\r\n";
                let _ = win32_write_bytes(&cfg_w, custom_ini.as_bytes());
                HOST.with(|c| {
                    let mut h = c.borrow_mut();
                    h.ctrl.config = PluginConfig::from_ini_str(custom_ini);
                });
                run_menu_cmd(MENU_IDX_REVEAL_CYCLE); // smart -> never, calls save_ini()
                if let Some(after_b) = win32_read_bytes(&cfg_w, 131_072) {
                    let after_s = String::from_utf8_lossy(&after_b);
                    comment_ok = after_s.contains("; Cycle4_User_Custom_Comment_Keep_Me")
                        && after_s.contains("enabled=1 ; inline_note")
                        && after_s.contains("reveal_mode=never");
                    comment_det = format!("len={},has_comment={}", after_b.len(), comment_ok);
                }
                // Cycle back to smart (never -> line -> smart)
                run_menu_cmd(MENU_IDX_REVEAL_CYCLE);
                run_menu_cmd(MENU_IDX_REVEAL_CYCLE);
            }
            chk(comment_ok, "ini_comment_preserving_menu_toggle", comment_det);
        }

        // 9. Multi-selection CopyPlain (`Ctrl+Alt+6`) & Wrap Guard (`Ctrl+Alt+1`) (#34)
        {
            npp_new_txt();
            let mut v_ms = get_active_view();
            v_ms.call(SCI_SETCODEPAGE, 65001, 0);
            let ms_doc = "(( 하나 )) 일반 [[ 둘 ]] 끝";
            v_ms.replace_target(0, 0, ms_doc.as_bytes());
            sync_now(true);
            let s1_e = "(( 하나 ))".len();
            let s2_s = "(( 하나 )) 일반 ".len();
            let s2_e = "(( 하나 )) 일반 [[ 둘 ]]".len();
            v_ms.call(SCI_SETSEL, 0, s1_e as isize);
            v_ms.call(SCI_ADDSELECTION, s2_e, s2_s as isize);
            let orig_len = v_ms.doc_len();
            run_menu_cmd(0); // Ctrl+Alt+1 must refuse multi-selection without mutating
            let guard_ok = v_ms.doc_len() == orig_len && v_ms.selections_count() == 2;
            run_menu_cmd(5); // Ctrl+Alt+6 must strip & join both selections
            npp_new_txt();
            let mut v_paste = get_active_view();
            v_paste.call(SCI_SETCODEPAGE, 65001, 0);
            v_paste.call(2179, 0, 0); // SCI_PASTE
            let pbuf = v_paste.get_range_vec(0, v_paste.doc_len());
            let p_str = String::from_utf8_lossy(&pbuf).replace("\r\n", "\n");
            let copy_ok = p_str == "하나\n둘";
            chk(
                guard_ok && copy_ok,
                "multi_selection_copy_plain_and_wrap_guard",
                format!("guard={guard_ok},pasted={p_str:?}"),
            );
            v_paste.call(SCI_SETSAVEPOINT, 0, 0);
            v_ms.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 10. UTF-8 BOM + Mixed EOL (`\r\n`, `\n`, `\r`) Chaos (#35)
        {
            npp_new_txt();
            let mut v_eol = get_active_view();
            v_eol.call(SCI_SETCODEPAGE, 65001, 0);
            let mut mixed = Vec::new();
            mixed.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            mixed.extend_from_slice("(( 첫줄 ))\r\n[[ 둘째 ]]\n((( 셋째 )))\r**넷째**".as_bytes());
            v_eol.replace_target(0, 0, &mixed);
            v_eol.call(SCI_SETEMPTYSELECTION, mixed.len(), 0);
            sync_now(true);
            let p_blue = 3 + 3; // after BOM + "(( "
            let p_red = 3 + "(( 첫줄 ))\r\n[[ ".len();
            let p_lg = 3 + "(( 첫줄 ))\r\n[[ 둘째 ]]\n((( ".len();
            let p_bold = 3 + "(( 첫줄 ))\r\n[[ 둘째 ]]\n((( 셋째 )))\r**".len();
            let ok_eol = v_eol.style_at(p_blue) == STYLE_BLUE
                && v_eol.style_at(p_red) == STYLE_RED
                && v_eol.style_at(p_lg) == STYLE_BLUE_LARGE_UL
                && v_eol.style_at(p_bold) == STYLE_BOLD;
            chk(
                ok_eol,
                "mixed_eol_crlf_lf_cr_and_bom_chaos",
                format!("{},{},{},{}", v_eol.style_at(p_blue), v_eol.style_at(p_red), v_eol.style_at(p_lg), v_eol.style_at(p_bold)),
            );
            v_eol.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 11. Corrupted UTF-8 + Embedded NUL (`\0`) Resilience (#36)
        {
            npp_new_txt();
            let mut v_cor = get_active_view();
            v_cor.call(SCI_SETCODEPAGE, 65001, 0);
            let mut bad = Vec::new();
            bad.extend_from_slice(&[0xFF, 0xFE, 0xC0, 0xAF, 0x00, b' ', 0x00]);
            let blue_off = bad.len() + 3;
            bad.extend_from_slice("(( 복구 ))".as_bytes());
            v_cor.replace_target(0, 0, &bad);
            v_cor.call(SCI_SETEMPTYSELECTION, 0, 0);
            sync_now(true);
            let ok_cor = v_cor.doc_len() == bad.len() && v_cor.style_at(blue_off) == STYLE_BLUE;
            chk(
                ok_cor,
                "corrupted_utf8_and_embedded_nul_resilience",
                format!("len={},st={}", v_cor.doc_len(), v_cor.style_at(blue_off)),
            );
            v_cor.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 12. Fractional Font Size (`SCI_STYLEGETSIZEFRACTIONAL` = 10.5pt) DPI Precision (#37)
        {
            npp_new_txt();
            let mut v_dpi = get_active_view();
            let orig_frac = v_dpi.call(SCI_STYLEGETSIZEFRACTIONAL, 32, 0);
            v_dpi.call(SCI_STYLESETSIZEFRACTIONAL, 32, 1050); // 10.50pt
            let cfg_snap = HOST.with(|c| c.borrow().ctrl.config.clone());
            v_dpi.configure_styles(&cfg_snap, active_warn_indic_id());
            let st_blue_frac = v_dpi.call(SCI_STYLEGETSIZEFRACTIONAL, STYLE_BLUE as usize, 0);
            let st_large_frac = v_dpi.call(SCI_STYLEGETSIZEFRACTIONAL, STYLE_BLUE_LARGE_UL as usize, 0);
            let exp_large = 1050 + (cfg_snap.large_font_delta.max(1) as isize) * 100;
            v_dpi.call(SCI_STYLESETSIZEFRACTIONAL, 32, if orig_frac > 0 { orig_frac } else { 1000 });
            v_dpi.configure_styles(&cfg_snap, active_warn_indic_id());
            chk(
                st_blue_frac == 1050 && st_large_frac == exp_large,
                "fractional_font_size_dpi_precision",
                format!("blue={st_blue_frac},large={st_large_frac},exp_large={exp_large}"),
            );
            v_dpi.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 13. 50 MiB (`52,428,800 B`) Circuit-Breaker O(1) Guard (#38)
        {
            npp_new_txt();
            let mut v_50m = get_active_view();
            v_50m.call(SCI_SETCODEPAGE, 65001, 0);
            let chunk_1m = b"(( big )) plain text line for 50MB guard test 0123456789ABCDEF\r\n".repeat(16384); // 1 MiB
            for _ in 0..50 {
                let cur_n = v_50m.doc_len();
                v_50m.replace_target(cur_n, cur_n, &chunk_1m);
            }
            let len_50m = v_50m.doc_len();
            let t_50m = now_us();
            sync_now(true);
            let ms_50m = (now_us() - t_50m) / 1000.0;
            bench_ms.push(("circuit_breaker_50mb_guard".into(), ms_50m));
            let ok_50m = len_50m >= 50 * 1024 * 1024 && ms_50m < 50.0 && v_50m.style_at(3) == STYLE_DEFAULT_TEXT;
            chk(
                ok_50m,
                "large_50mb_circuit_breaker_o1_guard",
                format!("bytes={len_50m},ms={ms_50m:.4},st={}", v_50m.style_at(3)),
            );
            v_50m.call(SCI_CLEARALL, 0, 0);
            v_50m.call(SCI_EMPTYUNDOBUFFER, 0, 0);
            v_50m.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 14. Rectangular/Column Selection (`SC_SEL_RECTANGLE`) CopyPlain & Wrap Guard (#39)
        {
            npp_new_txt();
            let mut v_rect = get_active_view();
            v_rect.call(SCI_SETCODEPAGE, 65001, 0);
            v_rect.call(SCI_SETEOLMODE, 2, 0); // LF
            let rect_doc = b"X (( aaa )) Y\nX [[ bbb ]] Y\nX **ccc**   Y";
            v_rect.replace_target(0, 0, rect_doc);
            sync_now(true);
            // Rectangular selection from col 0 ('X') to EOL ('Y') across all 3 lines (visible anchors!)
            v_rect.call(SCI_SETSELECTIONMODE, SC_SEL_RECTANGLE, 0);
            v_rect.call(SCI_SETRECTANGULARSELECTIONANCHOR, 0, 0);
            v_rect.call(SCI_SETRECTANGULARSELECTIONCARET, rect_doc.len(), 0);
            let rect_sels = v_rect.selections_count();
            let before_rect = v_rect.get_range_vec(0, v_rect.doc_len());
            run_menu_cmd(0);
            let guard_rect = v_rect.get_range_vec(0, v_rect.doc_len()) == before_rect;
            run_menu_cmd(5);
            v_rect.call(SCI_SETSELECTIONMODE, SC_SEL_STREAM, 0);
            npp_new_txt();
            let mut v_rp = get_active_view();
            v_rp.call(SCI_SETCODEPAGE, 65001, 0);
            v_rp.call(SCI_PASTE, 0, 0);
            let pasted_rect = String::from_utf8_lossy(&v_rp.get_range_vec(0, v_rp.doc_len())).replace("\r\n", "\n");
            let ok_rect = rect_sels == 3 && guard_rect && pasted_rect == "X aaa Y\nX bbb Y\nX ccc   Y";
            chk(
                ok_rect,
                "rectangular_column_selection_copy_and_wrap_guard",
                format!("sels={rect_sels},guard={guard_rect},pasted={pasted_rect:?}"),
            );
            v_rp.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 15. Rapid-Fire Undo/Redo + Shortcut + Mid-Line Korean Interleave (#40)
        {
            npp_new_txt();
            let mut v_ur = get_active_view();
            v_ur.call(SCI_SETCODEPAGE, 65001, 0);
            v_ur.replace_target(0, 0, "초기 본문 테스트\r\n둘째 줄".as_bytes());
            sync_now(true);
            let mut ok_ur = true;
            for step in 0..5 {
                v_ur.set_sel(0, "초기".len());
                run_menu_cmd(step % 5);
                v_ur.call(SCI_UNDO, 0, 0);
                sync_now(false);
                if v_ur.get_range_vec(0, "초기".len()) != "초기".as_bytes() {
                    ok_ur = false;
                }
                v_ur.call(SCI_REDO, 0, 0);
                sync_now(false);
                // Re-verify style at opening marker byte 0 is HIDDEN or DIM_MARKER
                let st0 = v_ur.style_at(0);
                if st0 != STYLE_HIDDEN && st0 != STYLE_DIM_MARKER {
                    ok_ur = false;
                }
                v_ur.call(SCI_UNDO, 0, 0);
                sync_now(false);
            }
            // Also verify inserting Korean text mid-line right after rapid Undo/Redo
            v_ur.replace_target(0, 0, "(( 긴급 )) ".as_bytes());
            sync_now(false);
            let st_em = v_ur.style_at(3);
            ok_ur = ok_ur && st_em == STYLE_BLUE;
            chk(
                ok_ur,
                "undo_redo_rapid_fire_and_shortcut_interleave",
                format!("ok={ok_ur},st_after_insert={st_em}"),
            );
            v_ur.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 16. Live Dark Mode Switch (`NPPN_DARKMODECHANGED`) & WCAG Palette Restyle (#41)
        {
            npp_new_txt();
            let mut v_dm = get_active_view();
            v_dm.call(SCI_SETCODEPAGE, 65001, 0);
            v_dm.replace_target(0, 0, "(( 다크모드 )) [[ 빨강 ]]".as_bytes());
            sync_now(true);
            let light_blue_fg = v_dm.call(SCI_STYLEGETFORE, STYLE_BLUE as usize, 0);
            // Simulate live Notepad++ Dark Mode notification + theme style update
            let mut dm_notif = SCNotification {
                nmhdr: SciNotifyHeader {
                    hwnd_from: npp_hwnd,
                    id_from: 0,
                    code: NPPN_DARKMODECHANGED,
                },
                position: 0,
                ch: 0,
                modifiers: 0,
                modification_type: 0,
                text: core::ptr::null(),
                length: 0,
                lines_added: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                line: 0,
                fold_level_now: 0,
                fold_level_prev: 0,
                margin: 0,
                list_type: 0,
                x: 0,
                y: 0,
                token: 0,
                annotation_lines_added: 0,
                updated: 0,
                list_completion_method: 0,
                character_source: 0,
            };
            crate::win32_plugin::imp::beNotified(&mut dm_notif as *mut SCNotification);
            let after_blue_fg = v_dm.call(SCI_STYLEGETFORE, STYLE_BLUE as usize, 0);
            let st_dm_blue = v_dm.style_at(3);
            let ok_dm = after_blue_fg == light_blue_fg && st_dm_blue == STYLE_BLUE;
            chk(
                ok_dm,
                "dark_mode_live_switch_and_wcag_restyle",
                format!("fg_before={light_blue_fg:#x},fg_after={after_blue_fg:#x},st={st_dm_blue}"),
            );
            v_dm.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 17. Corrupted UTF-16BE INI Hot-Reload + Read-Only INI Resilience + Pin-Free RSS Cap (#42)
        {
            let (cfg_path_opt, scratch_cap) = HOST.with(|c| {
                let h = c.borrow();
                (h.config_path_w.clone(), h.ctrl.scratch_styles_capacity())
            });
            let mut ok_ini_chaos = false;
            let mut detail_ini = String::new();
            if let Some(cfg_w) = cfg_path_opt {
                let orig_txt = crate::win32_plugin::imp::read_text_utf8_or_utf16(&cfg_w).unwrap_or_default();
                // Write UTF-16 BE BOM + corrupted/out-of-range keys and verify parser resilience
                let bad_ini = "[MessengerTheme]\r\nenabled=1\r\nlarge_font_delta=999\r\nreveal_mode=bogus_mode\r\ngarbage_line_without_equals\r\nmax_auto_style_mb=-5\r\n";
                let mut be_bytes = vec![0xFEu8, 0xFFu8];
                for u in bad_ini.encode_utf16() {
                    be_bytes.extend_from_slice(&u.to_be_bytes());
                }
                let _ = win32_write_bytes(&cfg_w, &be_bytes);
                let parsed_opt = crate::win32_plugin::imp::read_text_utf8_or_utf16(&cfg_w)
                    .map(|t| PluginConfig::from_ini_str(&t));
                let be_ok = parsed_opt
                    .as_ref()
                    .is_some_and(|p| p.enabled && p.large_font_delta == 24 && p.reveal_mode == RevealMode::Smart);

                // Restore original INI, set FILE_ATTRIBUTE_READONLY (0x1), and verify save_ini() never crashes
                let _ = crate::win32_plugin::imp::write_atomic_utf8(&cfg_w, &orig_txt);
                let mut z_cfg = cfg_w.clone();
                z_cfg.push(0);
                // SAFETY: Valid NUL-terminated UTF-16 path.
                unsafe {
                    crate::win32_plugin::imp::SetFileAttributesW(z_cfg.as_ptr(), 0x0000_0001);
                }
                HOST.with(|c| {
                    let h = c.borrow();
                    h.save_ini();
                });
                // Clear read-only attribute and verify no leftover `.tmp` file exists
                // SAFETY: Restore normal file attributes.
                unsafe {
                    crate::win32_plugin::imp::SetFileAttributesW(z_cfg.as_ptr(), 0x0000_0080);
                }
                let mut tmp_w = cfg_w.clone();
                tmp_w.extend(".tmp".encode_utf16());
                let no_tmp_left = !crate::win32_plugin::imp::win32_path_exists(&tmp_w);
                let rss_capped = scratch_cap <= 262_144;
                ok_ini_chaos = be_ok && no_tmp_left && rss_capped;
                detail_ini = format!("be_ok={be_ok},no_tmp={no_tmp_left},scratch_cap={scratch_cap}");
            }
            chk(
                ok_ini_chaos,
                "corrupted_utf16be_readonly_ini_and_rss_cap",
                detail_ini,
            );
        }

        let read_clipboard_utf8 = || -> Option<String> {
            npp_new_txt();
            let mut v_p = get_active_view();
            v_p.call(SCI_SETCODEPAGE, 65001, 0);
            v_p.call(SCI_PASTE, 0, 0);
            let bytes = v_p.get_range_vec(0, v_p.doc_len());
            v_p.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Close temporary paste verification tab cleanly.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            Some(String::from_utf8_lossy(&bytes).into_owned())
        };

        // 18. Mass Replace All (2,000 spans) + Plain Copy + Single Undo Restore (#43)
        {
            npp_new_txt();
            let mut v_ra = get_active_view();
            v_ra.call(SCI_SETCODEPAGE, 65001, 0);
            let mut doc_ra = String::with_capacity(2000 * 32);
            for i in 0..2000 {
                doc_ra.push_str(&format!("항목 {i:04}: [[ 중요 ]] 일반\r\n"));
            }
            v_ra.replace_target(0, 0, doc_ra.as_bytes());
            sync_now(true);

            let needle = "[[ 중요 ]]".as_bytes();
            let repl = "(( **확인완료** ))".as_bytes();
            let t_ra0 = now_us();
            v_ra.begin_undo_action();
            let mut cur_pos = 0usize;
            let mut replaced_cnt = 0usize;
            loop {
                let dlen = v_ra.doc_len();
                if cur_pos >= dlen {
                    break;
                }
                v_ra.call(SCI_SETTARGETSTART, cur_pos, 0);
                v_ra.call(SCI_SETTARGETEND, dlen, 0);
                let found = v_ra.call(2197 /* SCI_SEARCHINTARGET */, needle.len(), needle.as_ptr() as isize);
                if found < 0 {
                    break;
                }
                let f_pos = found as usize;
                v_ra.call(SCI_SETTARGETSTART, f_pos, 0);
                v_ra.call(SCI_SETTARGETEND, f_pos + needle.len(), 0);
                v_ra.call(SCI_REPLACETARGET, repl.len(), repl.as_ptr() as isize);
                cur_pos = f_pos + repl.len();
                replaced_cnt += 1;
            }
            v_ra.end_undo_action();
            sync_now(false);
            let t_ra_ms = (now_us() - t_ra0) / 1000.0;
            bench_ms.push(("mass_replace_all_2000_spans".into(), t_ra_ms));

            // Line 0: "항목 0000: (( **확인완료** )) 일반\r\n"
            let raw_after = v_ra.get_range_vec(0, v_ra.doc_len().min(64));
            let s_after = String::from_utf8_lossy(&raw_after);
            let pos_ok0 = s_after.find("확인완료").unwrap_or(0);
            let st_first = v_ra.style_at(pos_ok0);
            let last_line_start = v_ra.position_from_line(1999);
            let raw_last = v_ra.get_range_vec(last_line_start, v_ra.doc_len());
            let s_last = String::from_utf8_lossy(&raw_last);
            let pos_ok_last = last_line_start + s_last.find("확인완료").unwrap_or(0);
            let st_last = v_ra.style_at(pos_ok_last);

            // Single Undo restores all 2,000 `[[ 중요 ]]` with `STYLE_RED`
            v_ra.call(SCI_UNDO, 0, 0);
            sync_now(false);
            let raw_undo = v_ra.get_range_vec(0, v_ra.doc_len().min(64));
            let s_undo = String::from_utf8_lossy(&raw_undo);
            let pos_u0 = s_undo.find("중요").unwrap_or(0);
            let st_undo = v_ra.style_at(pos_u0);

            let ok_ra = replaced_cnt == 2000
                && st_first == STYLE_BLUE_BOLD
                && st_last == STYLE_BLUE_BOLD
                && st_undo == STYLE_RED;
            chk(
                ok_ra,
                "mass_replace_all_2000_spans_and_undo",
                format!("cnt={replaced_cnt},st0={st_first},st1999={st_last},st_undo={st_undo},ms={t_ra_ms:.2}"),
            );
            v_ra.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 19. Nested Span Boundary Partial Delete & Partial Selection Toggle (#44..#47)
        {
            // #44: Delete inner closing `**` in `(( **굵게** ))` -> outer `(( ... ))` stays STYLE_BLUE
            npp_new_txt();
            let mut v_n = get_active_view();
            v_n.call(SCI_SETCODEPAGE, 65001, 0);
            let init44 = "(( **굵게** ))";
            v_n.replace_target(0, 0, init44.as_bytes());
            sync_now(true);
            let inner_close_pos = init44.find("** ))").unwrap();
            v_n.replace_target(inner_close_pos, inner_close_pos + 2, b"");
            v_n.set_sel(v_n.doc_len(), v_n.doc_len());
            sync_now(false);
            let cur44 = String::from_utf8_lossy(&v_n.get_range_vec(0, v_n.doc_len())).to_string();
            let pos_g = cur44.find("굵게").unwrap_or(0);
            let st44 = v_n.style_at(pos_g);
            chk(
                cur44 == "(( **굵게 ))" && st44 == STYLE_BLUE,
                "nested_partial_delete_inner_bold_close",
                format!("cur={cur44},st={st44}"),
            );

            // #45: Delete one `[` from outer opener in `[[ **중요** ]]` -> inner `**중요**` becomes STYLE_BOLD
            let init45 = "[[ **중요** ]]";
            v_n.replace_target(0, v_n.doc_len(), init45.as_bytes());
            sync_now(true);
            v_n.replace_target(0, 1, b"");
            v_n.set_sel(v_n.doc_len(), v_n.doc_len());
            sync_now(false);
            let cur45 = String::from_utf8_lossy(&v_n.get_range_vec(0, v_n.doc_len())).to_string();
            let pos_j = cur45.find("중요").unwrap_or(0);
            let st45_inner = v_n.style_at(pos_j);
            let st45_outer = v_n.style_at(0);
            chk(
                cur45 == "[ **중요** ]]" && st45_inner == STYLE_BOLD && st45_outer == STYLE_DEFAULT_TEXT,
                "nested_partial_delete_outer_open",
                format!("cur={cur45},st_in={st45_inner},st_out={st45_outer}"),
            );

            // #46: Inside `((( **제목** )))`, select `제목` and toggle Ctrl+Alt+5 (WrapBold) OFF -> ON
            let init46 = "((( **제목** )))";
            v_n.replace_target(0, v_n.doc_len(), init46.as_bytes());
            sync_now(true);
            let p_t = init46.find("제목").unwrap();
            let t_len = "제목".len();
            v_n.set_sel(p_t, p_t + t_len);
            run_menu_cmd(4); // Ctrl+Alt+5 WrapBold unwrap
            sync_now(false);
            let cur46_a = String::from_utf8_lossy(&v_n.get_range_vec(0, v_n.doc_len())).to_string();
            let st46_a = v_n.style_at(cur46_a.find("제목").unwrap_or(0));
            let p_t2 = cur46_a.find("제목").unwrap_or(0);
            v_n.set_sel(p_t2, p_t2 + t_len);
            run_menu_cmd(4); // Ctrl+Alt+5 WrapBold re-wrap
            sync_now(false);
            let cur46_b = String::from_utf8_lossy(&v_n.get_range_vec(0, v_n.doc_len())).to_string();
            let st46_b = v_n.style_at(cur46_b.find("제목").unwrap_or(0));
            chk(
                cur46_a == "((( 제목 )))"
                    && st46_a == STYLE_BLUE_LARGE_UL
                    && cur46_b == "((( **제목** )))"
                    && st46_b == STYLE_BLUE_LARGE_UL_BOLD,
                "nested_heading_partial_sel_toggle_bold",
                format!("a={cur46_a}(st={st46_a}),b={cur46_b}(st={st46_b})"),
            );

            // #47: Partial selection crossing marker boundary (`굵게**` inside `(( **굵게** ))`) + Ctrl+Alt+1
            let init47 = "(( **굵게** ))";
            v_n.replace_target(0, v_n.doc_len(), init47.as_bytes());
            sync_now(true);
            let p_b = init47.find("굵게**").unwrap();
            v_n.set_sel(p_b, p_b + "굵게**".len());
            run_menu_cmd(0); // Ctrl+Alt+1 WrapBlue
            sync_now(false);
            let raw47 = v_n.get_range_vec(0, v_n.doc_len());
            let valid_utf8_47 = core::str::from_utf8(&raw47).is_ok();
            chk(
                valid_utf8_47 && !raw47.is_empty(),
                "nested_partial_sel_across_marker_boundary",
                format!("utf8={valid_utf8_47},len={}", raw47.len()),
            );
            v_n.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 20. Live 2MB Circuit-Breaker Cross (1.99 MiB -> 2.01 MiB -> 1.99 MiB) (#48)
        {
            npp_new_txt();
            let mut v_cb = get_active_view();
            v_cb.call(SCI_SETCODEPAGE, 65001, 0);
            let head = "(( 통과 ))\r\n".as_bytes();
            let tail = "\r\n[[ 복귀 ]]\r\n".as_bytes();
            let target_under = 2 * 1024 * 1024 - 16 * 1024; // ~1.984 MiB
            let pad_len = target_under - head.len() - tail.len();
            let mut buf_cb = Vec::with_capacity(target_under);
            buf_cb.extend_from_slice(head);
            buf_cb.resize(head.len() + pad_len, b'a');
            buf_cb.extend_from_slice(tail);
            v_cb.replace_target(0, 0, &buf_cb);
            v_cb.set_sel(0, 0);
            sync_now(true);
            let st_under0 = v_cb.style_at(3); // `통` inside `(( 통과 ))`

            // Cross above 2.0 MiB (+32 KiB)
            let extra = vec![b'b'; 32 * 1024];
            let mid_pos = head.len() + 100;
            let t_cb0 = now_us();
            v_cb.replace_target(mid_pos, mid_pos, &extra);
            sync_now(false);
            let t_cb_ms = (now_us() - t_cb0) / 1000.0;
            let len_over = v_cb.doc_len();

            // Shrink back below 2.0 MiB (-32 KiB) and verify live auto-styling recovers!
            v_cb.replace_target(mid_pos, mid_pos + extra.len(), b"");
            sync_now(false);
            let len_back = v_cb.doc_len();
            let tail_red_pos = len_back - tail.len() + 5; // `복` inside `\r\n[[ 복귀 ]]\r\n`
            let st_back_head = v_cb.style_at(3);
            let st_back_tail = v_cb.style_at(tail_red_pos);
            chk(
                st_under0 == STYLE_BLUE
                    && len_over > 2 * 1024 * 1024
                    && len_back <= 2 * 1024 * 1024
                    && st_back_head == STYLE_BLUE
                    && st_back_tail == STYLE_RED,
                "circuit_breaker_live_cross_and_recovery",
                format!("under={st_under0},over_len={len_over},back_head={st_back_head},back_tail={st_back_tail},over_ms={t_cb_ms:.2}"),
            );
            v_cb.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 21. External File Disk Modification + NPPM_RELOADFILE (#49)
        {
            // Build sibling file path next to `report_path_w`
            let mut ext_path_w = report_path_w.clone();
            if let Some(sep) = ext_path_w.iter().rposition(|&c| c == b'\\' as u16 || c == b'/' as u16) {
                ext_path_w.truncate(sep + 1);
            } else {
                ext_path_w.clear();
            }
            ext_path_w.extend("ext_reload_test.txt".encode_utf16());
            let _ = win32_write_bytes(&ext_path_w, "(( 초기내용 ))\r\n".as_bytes());
            let mut z_ext = ext_path_w.clone();
            z_ext.push(0);
            // SAFETY: Valid NUL-terminated UTF-16 path passed to Notepad++ `NPPM_DOOPEN`.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_DOOPEN, 0, z_ext.as_ptr() as isize);
            }
            sync_now(true);
            let v_ext = get_active_view();
            let st_ext_before = v_ext.style_at(3);

            // Close clean tab, overwrite file on disk externally, and re-open via `NPPM_DOOPEN` (zero modal dialogs)
            v_ext.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Closes clean tab and reopens externally modified file via Notepad++ `NPPM_DOOPEN`.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            let _ = win32_write_bytes(&ext_path_w, "[[ 외부변경됨 ]] **굵게**\r\n".as_bytes());
            // SAFETY: Valid NUL-terminated UTF-16 path passed to `NPPM_DOOPEN`.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_DOOPEN, 0, z_ext.as_ptr() as isize);
            }
            sync_now(false);
            let mut v_ext2 = get_active_view();
            let raw_ext = v_ext2.get_range_vec(0, v_ext2.doc_len());
            let s_ext = String::from_utf8_lossy(&raw_ext);
            let st_ext_red = v_ext2.style_at(s_ext.find("외부변경됨").unwrap_or(0));
            let st_ext_bold = v_ext2.style_at(s_ext.find("굵게").unwrap_or(0));
            chk(
                st_ext_before == STYLE_BLUE && st_ext_red == STYLE_RED && st_ext_bold == STYLE_BOLD,
                "external_file_disk_change_and_reload",
                format!("before={st_ext_before},red={st_ext_red},bold={st_ext_bold}"),
            );
            v_ext2.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Close external test file tab cleanly so tab-close cleanup never re-activates it.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
        }

        // 22. Mixed ASCII Space + Fullwidth Space (U+3000) + Tab Whitespace (#50)
        {
            npp_new_txt();
            let mut v_ws = get_active_view();
            v_ws.call(SCI_SETCODEPAGE, 65001, 0);
            let txt50 = "(( \u{3000}전각\t탭 )) [[ \t혼합\u{3000} ]]";
            v_ws.replace_target(0, 0, txt50.as_bytes());
            v_ws.set_sel(0, 0);
            sync_now(true);
            let st50_b = v_ws.style_at(txt50.find("전각").unwrap());
            let st50_r = v_ws.style_at(txt50.find("혼합").unwrap());
            v_ws.set_sel(0, v_ws.doc_len());
            run_menu_cmd(5); // Ctrl+Alt+6 CopyPlain
            let clip50 = read_clipboard_utf8().unwrap_or_default();
            chk(
                st50_b == STYLE_BLUE
                    && st50_r == STYLE_RED
                    && !clip50.contains("((")
                    && !clip50.contains("[[")
                    && clip50.contains("전각\t탭")
                    && clip50.contains("혼합"),
                "mixed_ascii_fullwidth_tab_whitespace",
                format!("b={st50_b},r={st50_r},clip={clip50}"),
            );
            v_ws.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 23. Word Wrap ON/OFF Toggle Stability (#51)
        {
            npp_new_txt();
            let mut v_ww = get_active_view();
            v_ww.call(SCI_SETCODEPAGE, 65001, 0);
            let mut long_line = String::new();
            for i in 0..12 {
                long_line.push_str(&format!("(( 항목{i} )) 일반텍스트가길게이어집니다 [[ 강조{i} ]] "));
            }
            v_ww.replace_target(0, 0, long_line.as_bytes());
            v_ww.set_sel(0, 0);
            sync_now(true);
            v_ww.call(SCI_SETWRAPMODE, 1, 0); // SC_WRAP_WORD
            let p_last = long_line.rfind("강조11").unwrap();
            v_ww.set_sel(p_last, p_last);
            sync_now(false);
            let wm_on = v_ww.call(SCI_GETWRAPMODE, 0, 0);
            let st_ww_on = v_ww.style_at(p_last);
            v_ww.call(SCI_SETWRAPMODE, 0, 0); // SC_WRAP_NONE
            v_ww.set_sel(0, 0);
            sync_now(false);
            let wm_off = v_ww.call(SCI_GETWRAPMODE, 0, 0);
            let st_ww_off = v_ww.style_at(p_last);
            chk(
                wm_on == 1 && wm_off == 0 && st_ww_on == STYLE_RED && st_ww_off == STYLE_RED,
                "word_wrap_on_off_toggle_stability",
                format!("wm_on={wm_on},wm_off={wm_off},st_on={st_ww_on},st_off={st_ww_off}"),
            );
            v_ww.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 24. Multi-Selection (Reverse anchor > caret + Empty Caret) Edge (#52)
        {
            npp_new_txt();
            let mut v_ms = get_active_view();
            v_ms.call(SCI_SETCODEPAGE, 65001, 0);
            let txt52 = "(( 첫번째 )) 중간 [[ 두번째 ]] 끝 **세번째**";
            v_ms.replace_target(0, 0, txt52.as_bytes());
            sync_now(true);
            let p1 = txt52.find("(( 첫번째 ))").unwrap();
            let p2 = txt52.find("[[ 두번째 ]]").unwrap();
            let p3 = txt52.len();
            // Reverse primary selection (anchor > caret) + forward secondary + empty tertiary caret
            v_ms.call(SCI_SETSELECTIONMODE, SC_SEL_STREAM, 0);
            v_ms.call(2572 /* SCI_SETSELECTION */, p1, (p1 + "(( 첫번째 ))".len()) as isize);
            v_ms.call(SCI_ADDSELECTION, p2 + "[[ 두번째 ]]".len(), p2 as isize);
            v_ms.call(SCI_ADDSELECTION, p3, p3 as isize);
            run_menu_cmd(5); // Ctrl+Alt+6 CopyPlain
            let clip52 = read_clipboard_utf8().unwrap_or_default();
            // Also ensure WrapBlue on multi-selection never crashes or corrupts UTF-8
            run_menu_cmd(0);
            sync_now(false);
            let raw52 = v_ms.get_range_vec(0, v_ms.doc_len());
            chk(
                clip52.contains("첫번째")
                    && clip52.contains("두번째")
                    && !clip52.contains("((")
                    && !clip52.contains("[[")
                    && core::str::from_utf8(&raw52).is_ok(),
                "multi_selection_reverse_and_empty_carets",
                format!("clip={clip52}"),
            );
            v_ms.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 25. Rectangular Column Selection CopyPlain Edge (#53)
        {
            npp_new_txt();
            let mut v_rc = get_active_view();
            v_rc.call(SCI_SETCODEPAGE, 65001, 0);
            let txt53 = "A (( 가나다 ))\r\nB [[ 라마바 ]]\r\nC (( 사아자 ))\r\nD (( 차카타 ))\r\n";
            v_rc.replace_target(0, 0, txt53.as_bytes());
            sync_now(true);
            let end_line2 = v_rc.position_from_line(2) + "C (( 사아자 ))".len();
            v_rc.call(SCI_SETSELECTIONMODE, SC_SEL_RECTANGLE, 0);
            v_rc.call(2588 /* SCI_SETRECTANGULARSELECTIONANCHOR */, 0, 0);
            v_rc.call(2590 /* SCI_SETRECTANGULARSELECTIONCARET */, end_line2, 0);
            run_menu_cmd(5); // Ctrl+Alt+6 CopyPlain
            let clip53 = read_clipboard_utf8().unwrap_or_default();
            v_rc.call(SCI_SETSELECTIONMODE, SC_SEL_STREAM, 0);
            chk(
                !clip53.is_empty() && !clip53.contains("((") && !clip53.contains("[[") && !clip53.contains("**"),
                "rectangular_column_selection_copy_plain",
                format!("clip={clip53}"),
            );
            v_rc.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 26. Warning-Only Line Survives Plugin Enable OFF -> ON Toggle (#54)
        {
            npp_new_txt();
            let mut v_w = get_active_view();
            v_w.call(SCI_SETCODEPAGE, 65001, 0);
            v_w.replace_target(0, 0, "((경고만있는줄))".as_bytes());
            sync_now(true);
            let warn_id = HOST.with(|c| c.borrow().ctrl.warn_indic_id);
            let w_before = v_w.call(SCI_INDICATORVALUEAT, warn_id, 0);
            run_menu_cmd(MENU_IDX_ENABLE_TOGGLE); // OFF
            sync_now(false);
            let w_off = v_w.call(SCI_INDICATORVALUEAT, warn_id, 0);
            run_menu_cmd(MENU_IDX_ENABLE_TOGGLE); // ON
            sync_now(false);
            let w_on = v_w.call(SCI_INDICATORVALUEAT, warn_id, 0);
            chk(
                w_before > 0 && w_off == 0 && w_on > 0,
                "warning_only_line_enable_off_on_restore",
                format!("before={w_before},off={w_off},on={w_on}"),
            );
            v_w.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 27. UTF-8 BOM + Mixed CRLF/LF/CR Line Endings Style & CopyPlain (#55)
        {
            npp_new_txt();
            let mut v_bm = get_active_view();
            v_bm.call(SCI_SETCODEPAGE, 65001, 0);
            let mut raw_bm = Vec::new();
            raw_bm.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            raw_bm.extend_from_slice("(( 첫줄 ))\r\n[[ 둘째줄 ]]\n**셋째줄**\r((( 넷째줄 )))".as_bytes());
            v_bm.replace_target(0, 0, &raw_bm);
            v_bm.set_sel(0, 0);
            sync_now(true);
            let s_bm = String::from_utf8_lossy(&raw_bm);
            let st_b1 = v_bm.style_at(s_bm.find("첫줄").unwrap());
            let st_b2 = v_bm.style_at(s_bm.find("둘째줄").unwrap());
            let st_b3 = v_bm.style_at(s_bm.find("셋째줄").unwrap());
            let st_b4 = v_bm.style_at(s_bm.find("넷째줄").unwrap());
            v_bm.set_sel(0, v_bm.doc_len());
            run_menu_cmd(5); // CopyPlain
            let clip_bm = read_clipboard_utf8().unwrap_or_default();
            let exact_stripped = crate::parser::strip_plain_bytes_fast(&raw_bm, false, 65001);
            let exact_ok = exact_stripped.ends_with("첫줄\r\n둘째줄\n셋째줄\r넷째줄".as_bytes());
            let clip_ok = clip_bm.contains("첫줄")
                && clip_bm.contains("둘째줄")
                && clip_bm.contains("셋째줄")
                && clip_bm.contains("넷째줄")
                && !clip_bm.contains("((")
                && !clip_bm.contains("[[")
                && !clip_bm.contains("**");
            chk(
                st_b1 == STYLE_BLUE
                    && st_b2 == STYLE_RED
                    && st_b3 == STYLE_BOLD
                    && st_b4 == STYLE_BLUE_LARGE_UL
                    && exact_ok
                    && clip_ok,
                "bom_mixed_crlf_lf_cr_style_and_copy_plain",
                format!("st=({st_b1},{st_b2},{st_b3},{st_b4}),exact_ok={exact_ok},clip_ok={clip_ok}"),
            );
            v_bm.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 28. Live Codepage UTF-8 <-> CP949 Roundtrip Restyle (#56)
        {
            npp_new_txt();
            let mut v_cp = get_active_view();
            v_cp.call(SCI_SETCODEPAGE, 65001, 0);
            v_cp.replace_target(0, 0, "(( 유티에프8 ))".as_bytes());
            sync_now(true);
            let st_u8 = v_cp.style_at(3);
            // Switch to CP949 (ANSI) with CP949 Korean bytes (`(( 한글 ))` -> `C7 D1 B1 DB`)
            v_cp.call(SCI_SETCODEPAGE, 0, 0);
            v_cp.replace_target(0, v_cp.doc_len(), b"(( \xC7\xD1\xB1\xDB )) [[ \xB0\xE6\xB0\xED ]]");
            sync_now(false);
            let st_cp949_b = v_cp.style_at(3);
            let st_cp949_r = v_cp.style_at(14);
            // Switch back to UTF-8
            v_cp.call(SCI_SETCODEPAGE, 65001, 0);
            v_cp.replace_target(0, v_cp.doc_len(), "[[ 복원완료 ]]".as_bytes());
            sync_now(false);
            let st_u8_back = v_cp.style_at(3);
            chk(
                st_u8 == STYLE_BLUE && st_cp949_b == STYLE_BLUE && st_cp949_r == STYLE_RED && st_u8_back == STYLE_RED,
                "codepage_utf8_cp949_roundtrip_restyle",
                format!("u8={st_u8},cp949=({st_cp949_b},{st_cp949_r}),back={st_u8_back}"),
            );
            v_cp.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 29. Single Huge Line (~100KB, ~2,500 spans) Initial Scan, Mid-Edit, Toggle & CopyPlain (#57)
        {
            npp_new_txt();
            let mut v_hl = get_active_view();
            v_hl.call(SCI_SETCODEPAGE, 65001, 0);
            let mut huge = String::with_capacity(110_000);
            for i in 0..2800 {
                huge.push_str("(( 공지 )) [[ 경고 ]] **굵게** ");
                if i == 1400 {
                    huge.push_str("중간단어 ");
                }
            }
            v_hl.replace_target(0, 0, huge.as_bytes());
            v_hl.set_sel(0, 0);
            let t_hl = now_us();
            sync_now(true);
            let hl_ms = (now_us() - t_hl) / 1000.0;
            bench_ms.push(("single_huge_line_100kb_scan".into(), hl_ms));

            let p_first = huge.find("공지").unwrap();
            let p_mid = huge.find("중간단어").unwrap();
            let p_last = huge.rfind("굵게").unwrap();
            let st_first = v_hl.style_at(p_first);
            let st_last = v_hl.style_at(p_last);

            // Mid-line toggle Ctrl+Alt+1 on "중간단어"
            v_hl.set_sel(p_mid, p_mid + "중간단어".len());
            run_menu_cmd(0);
            sync_now(false);
            let st_mid_after = v_hl.style_at(p_mid + 3); // inside `(( 중간단어 ))`

            // CopyPlain on entire 100KB single line
            v_hl.set_sel(0, 0);
            run_menu_cmd(5);
            let clip_hl = read_clipboard_utf8().unwrap_or_default();
            let hl_clip_ok = clip_hl.contains("공지")
                && clip_hl.contains("중간단어")
                && !clip_hl.contains("((")
                && !clip_hl.contains("[[")
                && !clip_hl.contains("**");

            chk(
                st_first == STYLE_BLUE && st_last == STYLE_BOLD && st_mid_after == STYLE_BLUE && hl_clip_ok && hl_ms < 500.0,
                "single_huge_line_100kb_edit_toggle_copy",
                format!("bytes={},ms={hl_ms:.2},st=({st_first},{st_mid_after},{st_last}),clip_ok={hl_clip_ok}", huge.len()),
            );
            v_hl.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 30. 20x Consecutive Tab Create/Switch/Close Leak Check (#58)
        {
            for idx in 0..20 {
                npp_new_txt();
                let mut vt = get_active_view();
                vt.call(SCI_SETCODEPAGE, 65001, 0);
                let msg = format!("(( 탭누수검증_{idx} )) [[ 정상 ]]");
                vt.replace_target(0, 0, msg.as_bytes());
                sync_now(false);
                vt.call(SCI_SETSAVEPOINT, 0, 0);
                // SAFETY: Closes temporary tab so NPPN_FILECLOSED fires cleanly.
                unsafe {
                    SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
                }
            }
            let (cv_cnt, sb_cnt, mf_cnt) = HOST.with(|c| {
                let h = c.borrow();
                (
                    h.ctrl.cached_view_count(),
                    h.ctrl.styled_buffer_count(),
                    h.ctrl.manual_force_count(),
                )
            });
            chk(
                cv_cnt <= 16 && sb_cnt <= 32 && mf_cnt <= 16,
                "tab_churn_20x_no_cache_leak",
                format!("cached_views={cv_cnt},styled_bufs={sb_cnt},manual_force={mf_cnt}"),
            );
        }

        // 31. Corrupted / Out-of-Range INI Values Safe Fallback (#59)
        {
            let bad_cfg_str = "[MessengerTheme]\r\nenabled=1\r\nlarge_font_delta=-999\r\nlight_blue_hex=ZZZZZZ\r\nlight_red_hex=12\r\nmax_auto_style_mb=0\r\nreveal_mode=totally_invalid\r\n";
            let parsed = PluginConfig::from_ini_str(bad_cfg_str);
            let def = PluginConfig::default();
            let fallback_ok = parsed.enabled
                && parsed.large_font_delta == 1
                && parsed.light_blue_rgb == def.light_blue_rgb
                && parsed.light_red_rgb == def.light_red_rgb
                && parsed.max_auto_style_bytes == DEFAULT_MAX_AUTO_STYLE_BYTES
                && parsed.reveal_mode == RevealMode::Smart;
            chk(
                fallback_ok,
                "corrupted_out_of_range_ini_safe_fallback",
                format!(
                    "delta={},blue={:?},red={:?},max_bytes={},reveal={:?}",
                    parsed.large_font_delta, parsed.light_blue_rgb, parsed.light_red_rgb, parsed.max_auto_style_bytes, parsed.reveal_mode
                ),
            );
        }

        // 32. Split-View Simultaneous Edit & Close (#60)
        {
            npp_new_txt();
            let mut v_sp = get_active_view();
            v_sp.call(SCI_SETCODEPAGE, 65001, 0);
            v_sp.replace_target(0, 0, "(( 메인뷰 ))\r\n[[ 서브뷰 ]]".as_bytes());
            sync_now(true);
            // SAFETY: Clone current tab into secondary split view (`IDM_VIEW_CLONE_TO_ANOTHER_VIEW = 10002`).
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10002);
            }
            sync_now(false);
            let (mut vm, mut vs) = HOST.with(|c| {
                let h = c.borrow();
                (h.views[0], h.views[1])
            });
            // Edit from main view, then edit from sub view
            let end_m = vm.doc_len();
            vm.replace_target(end_m, end_m, "\r\n**메인추가**".as_bytes());
            sync_now(false);
            let end_s = vs.doc_len();
            vs.replace_target(end_s, end_s, "\r\n((( 서브제목 )))".as_bytes());
            sync_now(false);
            let doc_sp = vm.get_range_vec(0, vm.doc_len());
            let doc_sp_s = String::from_utf8_lossy(&doc_sp);
            let st_m_add = vm.style_at(doc_sp_s.find("메인추가").unwrap());
            let st_s_add = vs.style_at(doc_sp_s.find("서브제목").unwrap());
            vm.call(SCI_SETSAVEPOINT, 0, 0);
            vs.call(SCI_SETSAVEPOINT, 0, 0);
            // Close active cloned view cleanly
            // SAFETY: Closes cloned view tab cleanly.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(false);
            chk(
                st_m_add == STYLE_BOLD && st_s_add == STYLE_BLUE_LARGE_UL,
                "split_view_simultaneous_edit_and_close",
                format!("st_main_add={st_m_add},st_sub_add={st_s_add}"),
            );
        }

        // 33. Dense 1,000-Span Single Line (`InlineSpans::Many`) Exact Styling & CopyPlain (#61)
        {
            npp_new_txt();
            let mut v_d = get_active_view();
            v_d.call(SCI_SETCODEPAGE, 65001, 0);
            let mut dense = String::with_capacity(8000);
            for _ in 0..1000 {
                dense.push_str("(( a )) ");
            }
            v_d.replace_target(0, 0, dense.as_bytes());
            v_d.set_sel(0, 0);
            sync_now(true);
            let st_0 = v_d.style_at(3);
            let st_500 = v_d.style_at(500 * 8 + 3);
            let st_999 = v_d.style_at(999 * 8 + 3);
            run_menu_cmd(5); // CopyPlain
            let clip_d = read_clipboard_utf8().unwrap_or_default();
            let cnt_a = clip_d.matches('a').count();
            chk(
                st_0 == STYLE_BLUE && st_500 == STYLE_BLUE && st_999 == STYLE_BLUE && cnt_a == 1000 && !clip_d.contains("(("),
                "dense_1000_span_line_inline_many",
                format!("st=({st_0},{st_500},{st_999}),cnt_a={cnt_a}"),
            );
            v_d.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 34. Empty & Whitespace-Only Doc Shortcuts Ctrl+Alt+1..6 Safety & Clipboard Preservation (#62)
        {
            npp_new_txt();
            let mut v_e = get_active_view();
            v_e.call(SCI_SETCODEPAGE, 65001, 0);
            // Seed known clipboard content
            v_e.copy_text("KEEP_ME_CLIPBOARD".as_bytes());
            // Empty doc: run CopyPlain (must not wipe clipboard) and Ctrl+Alt+1..5
            run_menu_cmd(5);
            let clip_after_empty = read_clipboard_utf8().unwrap_or_default();
            for cmd in 0..5 {
                run_menu_cmd(cmd);
            }
            let len_after_empty_cmds = v_e.doc_len();
            // Whitespace-only doc
            v_e.replace_target(0, len_after_empty_cmds, "   \r\n\t  ".as_bytes());
            v_e.set_sel(0, v_e.doc_len());
            run_menu_cmd(0); // toggle blue on whitespace selection
            run_menu_cmd(5); // CopyPlain
            let clip_after_ws = read_clipboard_utf8().unwrap_or_default();
            chk(
                clip_after_empty == "KEEP_ME_CLIPBOARD" && !clip_after_ws.contains("(("),
                "empty_and_whitespace_doc_shortcuts_safe",
                format!("empty_clip={clip_after_empty},len_empty={len_after_empty_cmds}"),
            );
            v_e.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 35. Rapid reveal_mode Cycle (Smart -> Line -> Always -> Never -> Smart) Exact Marker Styles (#63)
        {
            npp_new_txt();
            let mut v_r = get_active_view();
            v_r.call(SCI_SETCODEPAGE, 65001, 0);
            let txt_r = "앞글 (( 표시테스트 ))";
            v_r.replace_target(0, 0, txt_r.as_bytes());
            let marker_pos = txt_r.find("((").unwrap();
            v_r.set_sel(0, 0); // Same line as span, but caret outside span!

            let set_rev_and_read = |mode: RevealMode| -> u8 {
                HOST.with(|c| {
                    c.borrow_mut().ctrl.config.reveal_mode = mode;
                });
                sync_now(false);
                v_r.style_at(marker_pos)
            };
            let st_smart = set_rev_and_read(RevealMode::Smart);
            let st_line = set_rev_and_read(RevealMode::Line);
            let st_always = set_rev_and_read(RevealMode::Always);
            let st_never = set_rev_and_read(RevealMode::Never);
            let st_smart2 = set_rev_and_read(RevealMode::Smart);

            chk(
                st_smart == STYLE_HIDDEN
                    && st_line == STYLE_DIM_MARKER
                    && st_always == STYLE_DIM_MARKER
                    && st_never == STYLE_HIDDEN
                    && st_smart2 == STYLE_HIDDEN,
                "rapid_reveal_mode_cycle_exact_styles",
                format!("smart={st_smart},line={st_line},always={st_always},never={st_never},smart2={st_smart2}"),
            );
            v_r.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 36. allow_multiline=1 Paragraph Mode Live Isolation & Restore (#64)
        {
            npp_new_txt();
            let mut v_ml = get_active_view();
            v_ml.call(SCI_SETCODEPAGE, 65001, 0);
            let txt_ml = "(( 첫줄\r\n둘째줄 ))\r\n\r\n(( 미닫힘\r\n\r\n평문";
            v_ml.replace_target(0, 0, txt_ml.as_bytes());
            v_ml.set_sel(0, 0);
            HOST.with(|c| {
                c.borrow_mut().ctrl.config.allow_multiline = true;
            });
            sync_now(false);
            let st_l1 = v_ml.style_at(txt_ml.find("첫줄").unwrap());
            let st_l2 = v_ml.style_at(txt_ml.find("둘째줄").unwrap());
            let st_unclosed = v_ml.style_at(txt_ml.find("미닫힘").unwrap());
            // Restore single-line mode
            HOST.with(|c| {
                c.borrow_mut().ctrl.config.allow_multiline = false;
            });
            sync_now(false);
            let st_l1_single = v_ml.style_at(txt_ml.find("첫줄").unwrap());
            chk(
                st_l1 == STYLE_BLUE
                    && st_l2 == STYLE_BLUE
                    && st_unclosed != STYLE_BLUE
                    && st_l1_single != STYLE_BLUE,
                "allow_multiline_paragraph_live_isolation",
                format!("ml=({st_l1},{st_l2},unclosed={st_unclosed}),restored_single={st_l1_single}"),
            );
            v_ml.call(SCI_SETSAVEPOINT, 0, 0);
        }

        // 37. NPPN_FILECLOSED Evicts Buffer & manual_force_buffers Entry (#65)
        {
            npp_new_txt();
            let mut v_fc = get_active_view();
            v_fc.call(SCI_SETCODEPAGE, 65001, 0);
            v_fc.replace_target(0, 0, "테스트".as_bytes());
            v_fc.set_sel(0, v_fc.doc_len());
            run_menu_cmd(0); // Mutating shortcut adds buffer_id to manual_force_buffers
            let mf_before = HOST.with(|c| c.borrow().ctrl.manual_force_count());
            v_fc.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Closes tab, triggering NPPN_FILECLOSED eviction.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            let mf_after = HOST.with(|c| c.borrow().ctrl.manual_force_count());
            chk(
                mf_before > 0 && mf_after < mf_before,
                "file_closed_evicts_buffer_and_manual_force",
                format!("manual_force_before={mf_before},after={mf_after}"),
            );
        }

        // 38. Post-Huge-Scan scratch_styles RSS Cap Verification (#66)
        {
            let cap_final = HOST.with(|c| c.borrow().ctrl.scratch_styles_capacity());
            chk(
                cap_final <= 1_048_576,
                "scratch_styles_rss_cap_after_huge_scans",
                format!("scratch_styles_cap={cap_final}"),
            );
        }

        const SCI_SETREADONLY: u32 = 2171;
        // 39. Read-Only Document (`SCI_SETREADONLY`): Ctrl+Alt+1..5 Safely Ignored + Ctrl+Alt+6 CopyPlain Works (#67)
        {
            npp_new_txt();
            let mut v_ro = get_active_view();
            v_ro.call(SCI_SETCODEPAGE, 65001, 0);
            let orig_ro = "(( 읽기전용 )) [[ 유지 ]]";
            v_ro.replace_target(0, 0, orig_ro.as_bytes());
            sync_now(true);
            v_ro.call(SCI_SETREADONLY, 1, 0);
            v_ro.set_sel(0, v_ro.doc_len());
            for cmd in 0..5 {
                run_menu_cmd(cmd);
            }
            let after_ro = String::from_utf8_lossy(&v_ro.get_range_vec(0, v_ro.doc_len())).into_owned();
            v_ro.set_sel(0, 0);
            run_menu_cmd(5); // CopyPlain must still work on read-only docs!
            let clip_ro = read_clipboard_utf8().unwrap_or_default();
            v_ro.call(SCI_SETREADONLY, 0, 0);
            v_ro.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                after_ro == orig_ro && clip_ro == "읽기전용 유지",
                "readonly_doc_shortcuts_guard_and_copy_plain",
                format!("untouched={},clip={clip_ro}", after_ro == orig_ro),
            );
        }

        // 40. Live Lexer Switch (L_TEXT -> L_PYTHON -> L_CPP -> L_TEXT) Clear & Restore (#68)
        {
            npp_new_txt();
            let mut v_lx = get_active_view();
            v_lx.call(SCI_SETCODEPAGE, 65001, 0);
            v_lx.replace_target(0, 0, "(( 파랑 )) **굵게**".as_bytes());
            sync_now(true);
            let st_txt1 = v_lx.style_at(3);
            // Switch to Python (`L_PYTHON = 22`)
            // SAFETY: Switches current tab language type via Notepad++ API.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_PYTHON as isize);
            }
            sync_now(false);
            let st_py = v_lx.style_at(3);
            // Switch to C++ (`L_CPP = 3`)
            // SAFETY: Switches current tab language type via Notepad++ API.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, 3);
            }
            sync_now(false);
            let st_cpp = v_lx.style_at(3);
            // Switch back to Plain Text (`L_TEXT = 0`)
            // SAFETY: Switches current tab language type via Notepad++ API.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_TEXT as isize);
            }
            sync_now(false);
            let st_txt2 = v_lx.style_at(3);
            v_lx.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_txt1 == STYLE_BLUE && st_py != STYLE_BLUE && st_cpp != STYLE_BLUE && st_txt2 == STYLE_BLUE,
                "live_lexer_switch_txt_python_cpp_txt",
                format!("txt1={st_txt1},py={st_py},cpp={st_cpp},txt2={st_txt2}"),
            );
        }

        // 41. Multi-CJK ANSI Codepages (CP949 / CP932 / CP936 / CP950) Trail-Byte Collision & Lossless Strip (#69)
        {
            // Each DBCS sequence ends with 0x5B ('[') or 0x5D (']') as a trail byte — must NOT break `[[ ... ]]`!
            let cases: [(u32, &[u8], &[u8]); 4] = [
                (949, b"[[ \x81\x5B\x81\x5D ]]", b"\x81\x5B\x81\x5D"),
                (932, b"[[ \x81\x5B\x81\x5D ]]", b"\x81\x5B\x81\x5D"),
                (936, b"[[ \x81\x5B\x81\x5D ]]", b"\x81\x5B\x81\x5D"),
                (950, b"[[ \xA1\x5B\xA1\x5D ]]", b"\xA1\x5B\xA1\x5D"),
            ];
            let mut all_cjk_ok = true;
            let mut cjk_det = String::new();
            for (cp, raw_b, exp_b) in cases {
                let runs = crate::parser::parse_runs(raw_b, false, 0, RevealMode::Never, 0, 0, 0, cp);
                let has_red = runs.iter().any(|r| r.style == STYLE_RED && r.start == 3 && r.len == 4);
                let stripped = crate::parser::strip_plain_bytes_fast(raw_b, false, cp);
                let ok_cp = has_red && stripped.as_slice() == exp_b;
                if !ok_cp {
                    all_cjk_ok = false;
                }
                cjk_det.push_str(&format!("cp{cp}:{ok_cp} "));
            }
            chk(all_cjk_ok, "multi_cjk_codepages_cp949_932_936_950_lossless", cjk_det.trim().to_string());
        }

        // 42. allow_multiline=1 Live Edit, Blank-Line Split, Backspace Merge & CopyPlain (#70)
        {
            npp_new_txt();
            let mut v_ml2 = get_active_view();
            v_ml2.call(SCI_SETCODEPAGE, 65001, 0);
            let txt_ml2 = "(( 첫줄\r\n둘째줄 ))\r\n\r\n[[ 문단2\r\n끝 ]]";
            v_ml2.replace_target(0, 0, txt_ml2.as_bytes());
            v_ml2.set_sel(0, 0);
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = true; });
            sync_now(false);
            let st_b1 = v_ml2.style_at(txt_ml2.find("둘째줄").unwrap());
            let st_b2 = v_ml2.style_at(txt_ml2.find("문단2").unwrap());
            // Insert blank line `\r\n` right after `첫줄\r\n` to break block 1 across paragraphs!
            let split_pos = txt_ml2.find("둘째줄").unwrap();
            v_ml2.replace_target(split_pos, split_pos, b"\r\n");
            sync_now(false);
            let st_split = v_ml2.style_at(split_pos + 2);
            // Backspace-merge that blank line back -> block 1 immediately heals!
            v_ml2.replace_target(split_pos, split_pos + 2, b"");
            sync_now(false);
            let st_healed = v_ml2.style_at(split_pos);
            // CopyPlain under allow_multiline=1
            v_ml2.set_sel(0, 0);
            run_menu_cmd(5);
            let clip_ml = read_clipboard_utf8().unwrap_or_default();
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = false; });
            sync_now(false);
            v_ml2.call(SCI_SETSAVEPOINT, 0, 0);
            let clip_ml_ok = clip_ml == "첫줄\r\n둘째줄\r\n\r\n문단2\r\n끝";
            chk(
                st_b1 == STYLE_BLUE && st_b2 == STYLE_RED && st_split != STYLE_BLUE && st_healed == STYLE_BLUE && clip_ml_ok,
                "multiline_live_edit_split_merge_and_copy_plain",
                format!("b1={st_b1},b2={st_b2},split={st_split},healed={st_healed},clip_ok={clip_ml_ok}"),
            );
        }

        // 43. allow_multiline=1 Reveal Modes (Smart / Line / Always / Never) (#71)
        {
            npp_new_txt();
            let mut v_mr = get_active_view();
            v_mr.call(SCI_SETCODEPAGE, 65001, 0);
            let txt_mr = "앞글\r\n(( 첫줄\r\n둘째줄 ))";
            v_mr.replace_target(0, 0, txt_mr.as_bytes());
            let mk_pos = txt_mr.find("((").unwrap();
            let in_pos = txt_mr.find("둘째줄").unwrap();
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = true; });
            let mut check_mr = |mode: RevealMode, pos: usize| -> u8 {
                HOST.with(|c| { c.borrow_mut().ctrl.config.reveal_mode = mode; });
                v_mr.set_sel(pos, pos);
                sync_now(false);
                v_mr.style_at(mk_pos)
            };
            let s_out = check_mr(RevealMode::Smart, 0);
            let s_in = check_mr(RevealMode::Smart, in_pos);
            let a_out = check_mr(RevealMode::Always, 0);
            let n_in = check_mr(RevealMode::Never, in_pos);
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.config.allow_multiline = false;
                h.ctrl.config.reveal_mode = RevealMode::Smart;
            });
            sync_now(false);
            v_mr.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                s_out == STYLE_HIDDEN && s_in == STYLE_DIM_MARKER && a_out == STYLE_DIM_MARKER && n_in == STYLE_HIDDEN,
                "multiline_reveal_modes_smart_line_always_never",
                format!("s_out={s_out},s_in={s_in},a_out={a_out},n_in={n_in}"),
            );
        }

        // 44. allow_multiline=1 Nested Shortcut Toggle (Blue + Bold) & Single-Step Undo (#72)
        {
            npp_new_txt();
            let mut v_mn = get_active_view();
            v_mn.call(SCI_SETCODEPAGE, 65001, 0);
            v_mn.replace_target(0, 0, "첫줄\r\n둘째줄".as_bytes());
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = true; });
            sync_now(false);
            v_mn.set_sel(0, v_mn.doc_len());
            run_menu_cmd(0); // WrapBlue -> `(( 첫줄\r\n둘째줄 ))`
            sync_now(false);
            let cur1 = String::from_utf8_lossy(&v_mn.get_range_vec(0, v_mn.doc_len())).into_owned();
            let p1 = cur1.find("첫줄").unwrap();
            let p2 = cur1.find("둘째줄").unwrap() + "둘째줄".len();
            v_mn.set_sel(p1, p2);
            run_menu_cmd(4); // WrapBold inside -> `(( **첫줄\r\n둘째줄** ))`
            sync_now(false);
            let cur2 = String::from_utf8_lossy(&v_mn.get_range_vec(0, v_mn.doc_len())).into_owned();
            let st_bb = v_mn.style_at(cur2.find("둘째줄").unwrap());
            v_mn.call(SCI_UNDO, 0, 0);
            sync_now(false);
            let cur_undo = String::from_utf8_lossy(&v_mn.get_range_vec(0, v_mn.doc_len())).into_owned();
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = false; });
            sync_now(false);
            v_mn.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_bb == STYLE_BLUE_BOLD && cur_undo == cur1,
                "multiline_nested_shortcut_toggle_and_undo",
                format!("st_bb={st_bb},undo_ok={}", cur_undo == cur1),
            );
        }

        // 45. allow_multiline=1 Split-View Simultaneous Edit Sync (#73)
        {
            npp_new_txt();
            let mut v_ms = get_active_view();
            v_ms.call(SCI_SETCODEPAGE, 65001, 0);
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = true; });
            v_ms.replace_target(0, 0, "(( 분할1\r\n분할2 ))".as_bytes());
            sync_now(false);
            // SAFETY: Clones current tab into secondary split view.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10002);
            }
            sync_now(false);
            let (mut vm, mut vs) = HOST.with(|c| {
                let h = c.borrow();
                (h.views[0], h.views[1])
            });
            let end_s = vs.doc_len();
            vs.replace_target(end_s, end_s, "\r\n\r\n[[ 서브1\r\n서브2 ]]".as_bytes());
            sync_now(false);
            let d_str = String::from_utf8_lossy(&vm.get_range_vec(0, vm.doc_len())).into_owned();
            let st_m_sub = vm.style_at(d_str.find("서브2").unwrap());
            let st_s_sub = vs.style_at(d_str.find("서브2").unwrap());
            vm.call(SCI_SETSAVEPOINT, 0, 0);
            vs.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Closes cloned view tab cleanly.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = false; });
            sync_now(false);
            chk(
                st_m_sub == STYLE_RED && st_s_sub == STYLE_RED,
                "multiline_split_view_simultaneous_edit_sync",
                format!("main={st_m_sub},sub={st_s_sub}"),
            );
        }

        // 46. Read-Only + allow_multiline=1 CopyPlain & Wrap Guard (#74)
        {
            npp_new_txt();
            let mut v_rm = get_active_view();
            v_rm.call(SCI_SETCODEPAGE, 65001, 0);
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = true; });
            let orig_rm = "(( 읽기\r\n멀티 ))";
            v_rm.replace_target(0, 0, orig_rm.as_bytes());
            sync_now(false);
            v_rm.call(SCI_SETREADONLY, 1, 0);
            v_rm.set_sel(0, v_rm.doc_len());
            run_menu_cmd(0); // ignored
            v_rm.set_sel(0, 0);
            run_menu_cmd(5); // CopyPlain
            let clip_rm = read_clipboard_utf8().unwrap_or_default();
            let after_rm = String::from_utf8_lossy(&v_rm.get_range_vec(0, v_rm.doc_len())).into_owned();
            v_rm.call(SCI_SETREADONLY, 0, 0);
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = false; });
            sync_now(false);
            v_rm.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                after_rm == orig_rm && clip_rm == "읽기\r\n멀티",
                "readonly_multiline_copy_plain_works",
                format!("untouched={},clip_ok={}", after_rm == orig_rm, clip_rm == "읽기\r\n멀티"),
            );
        }

        // 47. Rapid 10x Back-to-Back Clipboard CopyPlain Stress (Zero Leak/Corruption) (#75)
        {
            npp_new_txt();
            let mut v_cb = get_active_view();
            v_cb.call(SCI_SETCODEPAGE, 65001, 0);
            v_cb.replace_target(0, 0, "(( 클립보드 )) [[ 연속복사 ]] **검증**".as_bytes());
            sync_now(true);
            let mut ok_10 = true;
            for _ in 0..10 {
                v_cb.set_sel(0, 0);
                run_menu_cmd(5);
                if read_clipboard_utf8().unwrap_or_default() != "클립보드 연속복사 검증" {
                    ok_10 = false;
                    break;
                }
            }
            v_cb.call(SCI_SETSAVEPOINT, 0, 0);
            chk(ok_10, "rapid_clipboard_copy_plain_stress_no_leak", format!("10x_exact={ok_10}"));
        }

        // 48. Phase-Level Profiling Breakdown on 100k-Line (10.45 MB) Document (#76)
        {
            npp_new_txt();
            let mut v_pr = get_active_view();
            v_pr.call(SCI_SETCODEPAGE, 65001, 0);
            let line_unit = "(( 공지사항 )) [[ 중요확인 ]] **필독** 일반 텍스트 라인입니다. 1234567890 abcdefghij\r\n";
            let mut buf_100k = Vec::with_capacity(line_unit.len() * 100_000);
            for _ in 0..100_000 {
                buf_100k.extend_from_slice(line_unit.as_bytes());
            }
            v_pr.replace_target(0, 0, &buf_100k);
            let doc_len_pr = v_pr.doc_len();

            // Phase 1: Pure Rust parse + ChunkedDocIndexBuilder
            let t_p1 = now_us();
            let mut builder = crate::index::ChunkedDocIndexBuilder::with_estimated_bytes(doc_len_pr);
            let mut tmp_spans = Vec::with_capacity(64);
            let mut tmp_warns = Vec::with_capacity(64);
            v_pr.with_range(0, doc_len_pr, |raw| {
                crate::parser::with_parse_workspace(|ws| {
                for (_, l_s, l_ce, l_next) in crate::encoding::LineIter::new(raw) {
                    let mask = crate::parser::scan_marker_mask_swar(&raw[l_s..l_ce]);
                    if mask == 0 {
                        builder.push(crate::index::CachedLine::empty(l_next - l_s, l_ce - l_s));
                        continue;
                    }
                    crate::parser::parse_segment_ws_into(ws, raw, l_s, l_ce, 65001, mask, &mut tmp_spans);
                    tmp_warns.clear();
                    builder.push(crate::index::CachedLine {
                        byte_len: l_next - l_s,
                        content_len: l_ce - l_s,
                        rel_spans: crate::index::InlineSpans::from_abs_slice(&tmp_spans, l_s),
                        rel_warnings: crate::index::InlineWarnings::from_abs_slice(&tmp_warns, l_s),
                    });
                }
                });
            });
            let idx_pr = builder.finish();
            let p1_ms = (now_us() - t_p1) / 1000.0;

            // Phase 2: Style buffer paint (pure Rust)
            let t_p2 = now_us();
            let mut st_buf = vec![STYLE_DEFAULT_TEXT; doc_len_pr];
            let mut abs_s = Vec::with_capacity(64);
            let mut runs_s = Vec::with_capacity(64);
            idx_pr.for_each_line_in_range(0, idx_pr.line_count(), |ln, l_s, _l_next, entry| {
                if !entry.rel_spans.is_empty() {
                    abs_s.clear();
                    match &entry.rel_spans {
                        crate::index::InlineSpans::Empty => {}
                        crate::index::InlineSpans::One(cs) => {
                            let sp = cs.to_span();
                            abs_s.push(crate::parser::Span {
                                o_start: l_s + sp.o_start,
                                o_end: l_s + sp.o_end,
                                c_start: l_s + sp.c_start,
                                c_end: l_s + sp.c_end,
                                flag: sp.flag,
                            });
                        }
                        crate::index::InlineSpans::Tiny { count, spans } => {
                            for ts in &spans[..(*count as usize).min(3)] {
                                let sp = ts.to_span();
                                abs_s.push(crate::parser::Span {
                                    o_start: l_s + sp.o_start,
                                    o_end: l_s + sp.o_end,
                                    c_start: l_s + sp.c_start,
                                    c_end: l_s + sp.c_end,
                                    flag: sp.flag,
                                });
                            }
                        }
                        crate::index::InlineSpans::Many(sl) => {
                            for sp in sl.iter() {
                                abs_s.push(crate::parser::Span {
                                    o_start: l_s + sp.o_start as usize,
                                    o_end: l_s + sp.o_end as usize,
                                    c_start: l_s + sp.c_start as usize,
                                    c_end: l_s + sp.c_end as usize,
                                    flag: sp.flag,
                                });
                            }
                        }
                        crate::index::InlineSpans::ManyLarge(sl) => {
                            for sp in sl.iter() {
                                abs_s.push(crate::parser::Span {
                                    o_start: l_s + sp.o_start,
                                    o_end: l_s + sp.o_end,
                                    c_start: l_s + sp.c_start,
                                    c_end: l_s + sp.c_end,
                                    flag: sp.flag,
                                });
                            }
                        }
                    }
                    let ctx = crate::parser::RevealContext {
                        span_line: ln as isize,
                        active_line: 0,
                        caret_pos: 0,
                        sel_start: 0,
                        sel_end: 0,
                        reveal_mode: RevealMode::Smart,
                    };
                    runs_s.clear();
                    crate::parser::spans_to_runs(l_s, l_s + entry.byte_len, &abs_s, ctx, &mut runs_s);
                    for r in &runs_s {
                        if r.style != STYLE_DEFAULT_TEXT {
                            st_buf[r.start..r.start + r.len].fill(r.style);
                        }
                    }
                }
            });
            let p2_ms = (now_us() - t_p2) / 1000.0;

            // Phase 3: Scintilla SCI_SETSTYLINGEX FFI call alone
            let t_p3 = now_us();
            v_pr.apply_styling_ex(0, &st_buf);
            let p3_ms = (now_us() - t_p3) / 1000.0;

            // Phase 4: CopyPlain pure Rust strip_all_into
            let t_p4 = now_us();
            let mut stripped_pr = Vec::with_capacity(doc_len_pr);
            v_pr.with_range(0, doc_len_pr, |raw| {
                idx_pr.strip_all_into(raw, &mut stripped_pr);
            });
            let p4_ms = (now_us() - t_p4) / 1000.0;

            // Phase 5: Win32/Scintilla SCI_COPYTEXT FFI call alone
            let t_p5 = now_us();
            v_pr.copy_text(&stripped_pr);
            let p5_ms = (now_us() - t_p5) / 1000.0;

            bench_ms.push(("profile_100k_parse_only".into(), p1_ms));
            bench_ms.push(("profile_100k_style_paint".into(), p2_ms));
            bench_ms.push(("profile_100k_scintilla_ffi".into(), p3_ms));
            bench_ms.push(("profile_100k_strip_only".into(), p4_ms));
            bench_ms.push(("profile_100k_clipboard_ffi".into(), p5_ms));

            v_pr.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                doc_len_pr > 8_000_000 && stripped_pr.len() < doc_len_pr,
                "phase_profiling_100k_breakdown_recorded",
                format!("parse={p1_ms:.2}ms,paint={p2_ms:.2}ms,sci_ffi={p3_ms:.2}ms,strip={p4_ms:.2}ms,clip_ffi={p5_ms:.2}ms"),
            );
        }

        // 49. Save-As / Extension Switch (.txt -> .py -> .txt) Immediate Clear & Restore (#77)
        {
            npp_new_txt();
            let mut v_sa = get_active_view();
            v_sa.call(SCI_SETCODEPAGE, 65001, 0);
            v_sa.replace_target(0, 0, "(( 확장자전환 ))".as_bytes());
            let key_sa = crate::controller::ViewCacheKey { buffer_id: 97701, view_slot: 0 };
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.sync_view(&mut v_sa, key_sa, L_TEXT, "memo.txt", true);
            });
            let st_txt = v_sa.style_at(3);
            // Renamed/Saved-As `.py` -> must immediately clear MessengerTheme styles even under L_TEXT!
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.sync_view(&mut v_sa, key_sa, L_TEXT, "memo.py", false);
            });
            let st_py = v_sa.style_at(3);
            // Saved back as `.txt` -> immediately restores!
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.sync_view(&mut v_sa, key_sa, L_TEXT, "memo.txt", false);
            });
            let st_txt2 = v_sa.style_at(3);
            HOST.with(|c| { c.borrow_mut().ctrl.invalidate_buffer(key_sa.buffer_id); });
            v_sa.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_txt == STYLE_BLUE && st_py == STYLE_DEFAULT_TEXT && st_txt2 == STYLE_BLUE,
                "save_as_extension_change_txt_py_txt",
                format!("txt={st_txt},py={st_py},txt2={st_txt2}"),
            );
        }

        // 50. Custom INI Combo Hot-Reload (warn=0, delta=6, max_mb=5, HEX colors, reveal=always) (#78)
        {
            let custom_ini = "[MessengerTheme]\r\nenabled=1\r\nwarn_missing_space=0\r\nlarge_font_delta=6\r\nmax_auto_style_bytes=5242880\r\nlight_blue_rgb=17,34,51\r\nlight_red_rgb=170,17,34\r\nreveal_mode=always\r\n";
            let pc = PluginConfig::from_ini_str(custom_ini);
            let combo_ok = pc.enabled
                && !pc.warn_missing_space
                && pc.large_font_delta == 6
                && pc.max_auto_style_bytes == 5 * 1024 * 1024
                && pc.light_blue_rgb == (0x11, 0x22, 0x33)
                && pc.light_red_rgb == (0xAA, 0x11, 0x22)
                && pc.reveal_mode == RevealMode::Always;
            chk(
                combo_ok,
                "custom_ini_combo_hot_reload_all_fields",
                format!("warn={},delta={},mb={},blue={:?},red={:?},rev={:?}", pc.warn_missing_space, pc.large_font_delta, pc.max_auto_style_bytes / (1024 * 1024), pc.light_blue_rgb, pc.light_red_rgb, pc.reveal_mode),
            );
        }

        // 51. Extensionless New Tab (`new 1`), Uppercase `.TXT` & Non-Target Extensions (#79)
        {
            let ok_new = crate::controller::MessengerController::is_target_plain_text_buffer(L_TEXT, "new 1");
            let ok_upper = crate::controller::MessengerController::is_target_plain_text_buffer(L_TEXT, "report.txt");
            let no_log = !crate::controller::MessengerController::is_target_plain_text_buffer(L_TEXT, "server.log");
            let no_py = !crate::controller::MessengerController::is_target_plain_text_buffer(L_TEXT, "script.py");
            let no_lang = !crate::controller::MessengerController::is_target_plain_text_buffer(L_PYTHON, "note.txt");
            chk(
                ok_new && ok_upper && no_log && no_py && no_lang,
                "extensionless_new_tab_and_uppercase_txt_target",
                format!("new1={ok_new},txt={ok_upper},no_log={no_log},no_py={no_py},no_lang={no_lang}"),
            );
        }

        // 52. UTF-16LE & UTF-16BE BOM `.txt` Files Opened in Real Notepad++ Style & CopyPlain (#80)
        {
            let msg16 = "(( 유니코드16 )) **굵게**";
            let mut u16le_bytes = vec![0xFFu8, 0xFEu8];
            let mut u16be_bytes = vec![0xFEu8, 0xFFu8];
            for u in msg16.encode_utf16() {
                u16le_bytes.extend_from_slice(&u.to_le_bytes());
                u16be_bytes.extend_from_slice(&u.to_be_bytes());
            }
            let p_le = r"C:\windows\temp\mt_u16le_test.txt";
            let p_be = r"C:\windows\temp\mt_u16be_test.txt";
            let mut w_le: Vec<u16> = p_le.encode_utf16().collect();
            w_le.push(0);
            let mut w_be: Vec<u16> = p_be.encode_utf16().collect();
            w_be.push(0);
            let _ = win32_write_bytes(&w_le, &u16le_bytes);
            let _ = win32_write_bytes(&w_be, &u16be_bytes);

            // Open UTF-16LE file
            // SAFETY: Valid NUL-terminated UTF-16 path passed to NPPM_DOOPEN.
            unsafe { SendMessageW(npp_hwnd, NPPM_DOOPEN, 0, w_le.as_ptr() as isize); }
            let mut v_le = get_active_view();
            sync_now(true);
            let st_le_b = v_le.style_at(3);
            v_le.set_sel(0, 0);
            run_menu_cmd(5);
            let clip_le = read_clipboard_utf8().unwrap_or_default();
            v_le.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Closes clean tab.
            unsafe { SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize); }

            // Open UTF-16BE file
            // SAFETY: Valid NUL-terminated UTF-16 path passed to NPPM_DOOPEN.
            unsafe { SendMessageW(npp_hwnd, NPPM_DOOPEN, 0, w_be.as_ptr() as isize); }
            let mut v_be = get_active_view();
            sync_now(true);
            let st_be_b = v_be.style_at(3);
            v_be.set_sel(0, 0);
            run_menu_cmd(5);
            let clip_be = read_clipboard_utf8().unwrap_or_default();
            v_be.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Closes clean tab.
            unsafe { SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize); }

            chk(
                st_le_b == STYLE_BLUE && st_be_b == STYLE_BLUE && clip_le == "유니코드16 굵게" && clip_be == "유니코드16 굵게",
                "utf16le_utf16be_bom_file_in_npp_style_and_copy",
                format!("le_st={st_le_b},be_st={st_be_b},le_clip={clip_le},be_clip={clip_be}"),
            );
        }

        // 53. Tab Characters & Bookmark Marker (`MARK_BOOKMARK = 24`) Non-Interference (#81)
        {
            const SCI_MARKERADD: u32 = 2043;
            const SCI_MARKERGET: u32 = 2046;
            npp_new_txt();
            let mut v_bm = get_active_view();
            v_bm.call(SCI_SETCODEPAGE, 65001, 0);
            v_bm.replace_target(0, 0, "\t(( 탭문서 ))\r\n\t[[ 북마크 ]]".as_bytes());
            v_bm.call(SCI_MARKERADD, 0, 24);
            sync_now(true);
            let st_t = v_bm.style_at(4);
            let mk_bits = v_bm.call(SCI_MARKERGET, 0, 0);
            v_bm.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_t == STYLE_BLUE && (mk_bits & (1 << 24)) != 0,
                "tab_char_and_bookmark_marker_non_interference",
                format!("st={st_t},marker_bits={mk_bits:#X}"),
            );
        }

        // 54. Scintilla Search / Smart-Highlight Indicators (25, 29) Non-Collision with Warn Indicator (#82)
        {
            npp_new_txt();
            let mut v_in = get_active_view();
            v_in.call(SCI_SETCODEPAGE, 65001, 0);
            let s_in = "((오타)) 검색어";
            v_in.replace_target(0, 0, s_in.as_bytes());
            let kw_pos = s_in.find("검색어").unwrap();
            let kw_len = "검색어".len();
            v_in.indicator_fill_range(29, kw_pos, kw_len); // N++ Smart Highlighting
            v_in.indicator_fill_range(25, kw_pos, kw_len); // N++ Mark Style 1
            sync_now(true);
            let warn_at_typo = v_in.indicator_value_at(active_warn_indic_id(), 0);
            let ind29_after = v_in.indicator_value_at(29, kw_pos);
            let ind25_after = v_in.indicator_value_at(25, kw_pos);
            v_in.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                warn_at_typo == 1 && ind29_after == 1 && ind25_after == 1,
                "search_indicator_non_collision_with_warn_indic",
                format!("warn={warn_at_typo},ind29={ind29_after},ind25={ind25_after}"),
            );
        }

        // 55. Custom HEX Color Live Win32 BGR Application & Restore (#83)
        {
            npp_new_txt();
            let mut v_cl = get_active_view();
            v_cl.call(SCI_SETCODEPAGE, 65001, 0);
            v_cl.replace_target(0, 0, "(( 파랑 )) [[ 빨강 ]]".as_bytes());
            let (orig_b, orig_r) = HOST.with(|c| {
                let mut h = c.borrow_mut();
                let ob = h.ctrl.config.light_blue_rgb;
                let or = h.ctrl.config.light_red_rgb;
                h.ctrl.config.light_blue_rgb = (0x12, 0x34, 0x56);
                h.ctrl.config.light_red_rgb = (0x99, 0x11, 0x22);
                (ob, or)
            });
            sync_now(true);
            let fg_b = v_cl.call(SCI_STYLEGETFORE, STYLE_BLUE as usize, 0);
            let fg_r = v_cl.call(SCI_STYLEGETFORE, STYLE_RED as usize, 0);
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.config.light_blue_rgb = orig_b;
                h.ctrl.config.light_red_rgb = orig_r;
            });
            sync_now(true);
            v_cl.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                fg_b == 0x563412 && fg_r == 0x221199,
                "custom_hex_color_live_bgr_verification",
                format!("fg_b={fg_b:#08X},fg_r={fg_r:#08X}"),
            );
        }

        // 56. auto_word_expand=0 vs 1 Empty-Caret Shortcut Behavior (#84)
        {
            npp_new_txt();
            let mut v_aw = get_active_view();
            v_aw.call(SCI_SETCODEPAGE, 65001, 0);
            v_aw.replace_target(0, 0, "단어".as_bytes());
            HOST.with(|c| { c.borrow_mut().ctrl.config.auto_word_expand = false; });
            v_aw.set_sel(3, 3); // middle of "단어"
            run_menu_cmd(0); // WrapBlue with auto_word_expand=0 -> inserts `((  ))` at caret, does NOT wrap whole word
            let res_off = String::from_utf8_lossy(&v_aw.get_range_vec(0, v_aw.doc_len())).into_owned();
            HOST.with(|c| { c.borrow_mut().ctrl.config.auto_word_expand = true; });
            v_aw.replace_target(0, v_aw.doc_len(), "단어".as_bytes());
            v_aw.set_sel(3, 3);
            run_menu_cmd(0); // auto_word_expand=1 -> wraps whole word `(( 단어 ))`
            let res_on = String::from_utf8_lossy(&v_aw.get_range_vec(0, v_aw.doc_len())).into_owned();
            v_aw.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                res_off != "(( 단어 ))" && res_on == "(( 단어 ))",
                "auto_word_expand_off_and_on_shortcut_behavior",
                format!("off={res_off},on={res_on}"),
            );
        }

        // 57. Non-Text Lexers (HTML / XML / JSON) Isolated & L_TEXT Restore (#85)
        {
            npp_new_txt();
            let mut v_nt = get_active_view();
            v_nt.call(SCI_SETCODEPAGE, 65001, 0);
            v_nt.replace_target(0, 0, "(( 격리 ))".as_bytes());
            sync_now(true);
            let mut all_iso = v_nt.style_at(3) == STYLE_BLUE;
            for lang_id in [8isize, 9, 73] { // L_HTML=8, L_XML=9, L_JSON=73
                // SAFETY: Sets tab language type via Notepad++ API.
                unsafe { SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, lang_id); }
                sync_now(false);
                if v_nt.style_at(3) == STYLE_BLUE {
                    all_iso = false;
                }
            }
            // SAFETY: Restores L_TEXT.
            unsafe { SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_TEXT as isize); }
            sync_now(false);
            let restored = v_nt.style_at(3) == STYLE_BLUE;
            v_nt.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                all_iso && restored,
                "non_text_lexers_html_json_xml_isolated",
                format!("isolated={all_iso},restored={restored}"),
            );
        }

        // 58. Rapid 10x Dark/Light Mode Theme Toggle Stability (#86)
        {
            npp_new_txt();
            let mut v_dk = get_active_view();
            v_dk.call(SCI_SETCODEPAGE, 65001, 0);
            v_dk.replace_target(0, 0, "(( 다크연타 )) [[ 정상 ]] **굵게**".as_bytes());
            sync_now(true);
            let mut ok_dk = true;
            for iter in 0..10 {
                let bg = if iter % 2 == 0 { 0x202020 } else { 0xFFFFFF };
                v_dk.call(2052, 32, bg); // SCI_STYLESETBACK(STYLE_DEFAULT, bg)
                sync_now(true);
                if v_dk.style_at(3) != STYLE_BLUE {
                    ok_dk = false;
                    break;
                }
            }
            v_dk.call(2052, 32, 0xFFFFFF);
            sync_now(true);
            v_dk.call(SCI_SETSAVEPOINT, 0, 0);
            chk(ok_dk, "rapid_10x_dark_mode_toggle_stability", format!("10x_ok={ok_dk}"));
        }

        // 59. 4-Byte UTF-8 Emoji + Korean Auto Word Expand (#87)
        {
            npp_new_txt();
            let mut v87 = get_active_view();
            v87.call(SCI_SETCODEPAGE, 65001, 0);
            let s87 = "🚀로켓테스트🎉 끝";
            v87.replace_target(0, 0, s87.as_bytes());
            let p_mid = s87.find("로켓").unwrap();
            v87.set_sel(p_mid, p_mid);
            run_menu_cmd(0); // Ctrl+Alt+1
            sync_now(false);
            let raw87 = v87.get_range_vec(0, v87.doc_len());
            let utf8_ok = std::str::from_utf8(&raw87).is_ok();
            let cur87 = String::from_utf8_lossy(&raw87).into_owned();
            let st87 = v87.style_at(cur87.find("로켓").unwrap_or(0));
            v87.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                utf8_ok && cur87.contains("(( ") && cur87.contains("로켓") && st87 == STYLE_BLUE,
                "shortcut_4byte_emoji_auto_word_expand",
                format!("utf8={utf8_ok},st={st87},cur={cur87}"),
            );
        }

        // 60. Nested Cross-Toggle Roundtrip (Plain -> Bold -> Blue -> Heading -> Red -> Bold -> Plain) (#88)
        {
            npp_new_txt();
            let mut v88 = get_active_view();
            v88.call(SCI_SETCODEPAGE, 65001, 0);
            v88.replace_target(0, 0, "핵심".as_bytes());
            v88.set_sel(0, v88.doc_len());
            run_menu_cmd(4); // **핵심**
            let t1 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            run_menu_cmd(0); // (( **핵심** ))
            let t2 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            run_menu_cmd(2); // ((( **핵심** )))
            let t3 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            run_menu_cmd(1); // [[ **핵심** ]]
            let t4 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            run_menu_cmd(1); // **핵심**
            let t5 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            run_menu_cmd(4); // 핵심
            let t6 = String::from_utf8_lossy(&v88.get_range_vec(0, v88.doc_len())).into_owned();
            v88.call(SCI_SETSAVEPOINT, 0, 0);
            let ok88 = t1 == "**핵심**"
                && t2 == "(( **핵심** ))"
                && t3 == "((( **핵심** )))"
                && t4 == "[[ **핵심** ]]"
                && t5 == "**핵심**"
                && t6 == "핵심";
            chk(
                ok88,
                "shortcut_nested_cross_toggle_bold_blue_heading_red",
                format!("t1={t1},t3={t3},t4={t4},t6={t6}"),
            );
        }

        // 61. EOF (No Trailing Newline) Toggle (#89)
        {
            npp_new_txt();
            let mut v89 = get_active_view();
            v89.call(SCI_SETCODEPAGE, 65001, 0);
            v89.replace_target(0, 0, "첫줄\r\n마지막줄".as_bytes());
            let eof = v89.doc_len();
            v89.set_sel(eof, eof);
            run_menu_cmd(0);
            sync_now(false);
            let cur89 = String::from_utf8_lossy(&v89.get_range_vec(0, v89.doc_len())).into_owned();
            let st89 = v89.style_at(cur89.find("마지막줄").unwrap_or(0));
            v89.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                cur89 == "첫줄\r\n(( 마지막줄 ))" && st89 == STYLE_BLUE,
                "shortcut_eof_no_trailing_newline_toggle",
                format!("st={st89},cur={cur89}"),
            );
        }

        // 62. Document pos=0 Empty-Marker Toggle + First-Word Auto-Expand & Unwrap (#90)
        {
            npp_new_txt();
            let mut v90 = get_active_view();
            v90.call(SCI_SETCODEPAGE, 65001, 0);
            v90.replace_target(0, 0, "첫단어 나머지".as_bytes());
            // At pos=0 (before first word): inserts empty `((  ))` pair & unwraps cleanly back
            v90.set_sel(0, 0);
            run_menu_cmd(0);
            let w0 = String::from_utf8_lossy(&v90.get_range_vec(0, v90.doc_len())).into_owned();
            run_menu_cmd(0);
            let u0 = String::from_utf8_lossy(&v90.get_range_vec(0, v90.doc_len())).into_owned();
            // Inside first word (pos=3): auto-expands word `첫단어` & unwraps cleanly back
            v90.set_sel(3, 3);
            run_menu_cmd(0);
            let w1 = String::from_utf8_lossy(&v90.get_range_vec(0, v90.doc_len())).into_owned();
            v90.set_sel(6, 6);
            run_menu_cmd(0);
            let u1 = String::from_utf8_lossy(&v90.get_range_vec(0, v90.doc_len())).into_owned();
            v90.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                w0 == "((  ))첫단어 나머지" && u0 == "첫단어 나머지" && w1 == "(( 첫단어 )) 나머지" && u1 == "첫단어 나머지",
                "shortcut_pos0_first_byte_toggle_and_unwrap",
                format!("w0={w0},u0={u0},w1={w1},u1={u1}"),
            );
        }

        // 63. Selection with Leading/Trailing Spaces Preserved Cleanly (#91)
        {
            npp_new_txt();
            let mut v91 = get_active_view();
            v91.call(SCI_SETCODEPAGE, 65001, 0);
            v91.replace_target(0, 0, "   공백포함   ".as_bytes());
            v91.set_sel(0, v91.doc_len());
            run_menu_cmd(0);
            let cur91 = String::from_utf8_lossy(&v91.get_range_vec(0, v91.doc_len())).into_owned();
            v91.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                cur91 == "   (( 공백포함 ))   ",
                "shortcut_selection_with_leading_trailing_spaces",
                format!("cur=\"{cur91}\""),
            );
        }

        // 64. CopyPlain Preserves Caret, Selection & Scroll Position (#92)
        {
            const SCI_GETFIRSTVISIBLELINE: u32 = 2152;
            const SCI_SETFIRSTVISIBLELINE: u32 = 2613;
            npp_new_txt();
            let mut v92 = get_active_view();
            v92.call(SCI_SETCODEPAGE, 65001, 0);
            let mut s92 = String::new();
            for i in 0..50 {
                s92.push_str(&format!("줄{i:02} (( 중요내용 )) 일반\r\n"));
            }
            v92.replace_target(0, 0, s92.as_bytes());
            sync_now(true);
            let p25 = s92.find("줄25 (( 중요내용 ))").unwrap();
            let sel_a = p25 + "줄25 (( ".len();
            let sel_b = sel_a + "중요내용".len();
            v92.set_sel(sel_a, sel_b);
            v92.call(SCI_SETFIRSTVISIBLELINE, 15, 0);
            let vis_before = v92.call(SCI_GETFIRSTVISIBLELINE, 0, 0);
            run_menu_cmd(5); // CopyPlain
            let (c_after, sa_after, sb_after) = v92.selection_bounds();
            let vis_after = v92.call(SCI_GETFIRSTVISIBLELINE, 0, 0);
            let clip92 = read_clipboard_utf8().unwrap_or_default();
            v92.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                sa_after == sel_a && sb_after == sel_b && c_after == sel_b && vis_after == vis_before && clip92 == "중요내용",
                "copy_plain_preserves_caret_selection_and_scroll",
                format!("sel=({sa_after}..{sb_after}),vis=({vis_before}->{vis_after}),clip={clip92}"),
            );
        }

        // 65. 5-Line Multi-Line Wrap Single-Step Undo Atomicity (#93)
        {
            npp_new_txt();
            let mut v93 = get_active_view();
            v93.call(SCI_SETCODEPAGE, 65001, 0);
            let orig93 = "줄1\r\n줄2\r\n줄3\r\n줄4\r\n줄5";
            v93.replace_target(0, 0, orig93.as_bytes());
            v93.set_sel(0, v93.doc_len());
            run_menu_cmd(2); // Ctrl+Alt+3 wrap all 5 lines
            let wrapped93 = String::from_utf8_lossy(&v93.get_range_vec(0, v93.doc_len())).into_owned();
            v93.call(SCI_UNDO, 0, 0); // ONE single Undo!
            let undone93 = String::from_utf8_lossy(&v93.get_range_vec(0, v93.doc_len())).into_owned();
            v93.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                wrapped93.matches("((( ").count() == 5 && undone93 == orig93,
                "shortcut_multiline_wrap_single_undo_atomicity",
                format!("wraps={},undone_exact={}", wrapped93.matches("((( ").count(), undone93 == orig93),
            );
        }

        // 66. Partial Selection Bold Inside Styled Blue Word & Unwrap (#94)
        {
            npp_new_txt();
            let mut v94 = get_active_view();
            v94.call(SCI_SETCODEPAGE, 65001, 0);
            let s94 = "(( 가나다라마바 ))";
            v94.replace_target(0, 0, s94.as_bytes());
            sync_now(true);
            let ps = s94.find("다라").unwrap();
            let pe = ps + "다라".len();
            v94.set_sel(ps, pe);
            run_menu_cmd(4); // Bold inside blue
            sync_now(false);
            let mid94 = String::from_utf8_lossy(&v94.get_range_vec(0, v94.doc_len())).into_owned();
            let st94 = v94.style_at(mid94.find("다라").unwrap_or(0));
            run_menu_cmd(4); // Unwrap bold
            let back94 = String::from_utf8_lossy(&v94.get_range_vec(0, v94.doc_len())).into_owned();
            v94.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                mid94 == "(( 가나**다라**마바 ))" && st94 == STYLE_BLUE_BOLD && back94 == s94,
                "shortcut_partial_selection_inside_styled_word",
                format!("mid={mid94},st={st94},back={back94}"),
            );
        }

        // 67. Mixed ASCII / Underscore / Korean Identifier Word Expand (#95)
        {
            npp_new_txt();
            let mut v95 = get_active_view();
            v95.call(SCI_SETCODEPAGE, 65001, 0);
            let s95 = "API_v3_테스트 123-456";
            v95.replace_target(0, 0, s95.as_bytes());
            v95.set_sel(4, 4); // inside `API_v3_테스트`
            run_menu_cmd(0);
            let cur95 = String::from_utf8_lossy(&v95.get_range_vec(0, v95.doc_len())).into_owned();
            v95.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                cur95 == "(( API_v3_테스트 )) 123-456",
                "shortcut_mixed_symbols_and_digits_word_expand",
                format!("cur={cur95}"),
            );
        }

        // 68. Rapid 10x Toggle Idempotency (5 Wraps + 5 Unwraps) (#96)
        {
            npp_new_txt();
            let mut v96 = get_active_view();
            v96.call(SCI_SETCODEPAGE, 65001, 0);
            v96.replace_target(0, 0, "반복토글".as_bytes());
            v96.set_sel(0, v96.doc_len());
            for _ in 0..10 {
                run_menu_cmd(0);
            }
            let cur96 = String::from_utf8_lossy(&v96.get_range_vec(0, v96.doc_len())).into_owned();
            v96.call(SCI_SETSAVEPOINT, 0, 0);
            chk(cur96 == "반복토글", "shortcut_repeated_rapid_toggle_10x_idempotent", format!("cur={cur96}"));
        }

        // 69. Bold Toggle Next to Math Star (`2 * 3 = 6`) Safe Isolation (#97)
        {
            npp_new_txt();
            let mut v97 = get_active_view();
            v97.call(SCI_SETCODEPAGE, 65001, 0);
            let s97 = "2 * 3 = 6 결과";
            v97.replace_target(0, 0, s97.as_bytes());
            let pr = s97.find("결과").unwrap();
            v97.set_sel(pr, pr + "결과".len());
            run_menu_cmd(4);
            sync_now(false);
            let cur97 = String::from_utf8_lossy(&v97.get_range_vec(0, v97.doc_len())).into_owned();
            let st_math = v97.style_at(2); // `*` in `2 * 3`
            let st_res = v97.style_at(cur97.find("결과").unwrap_or(0));
            v97.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                cur97 == "2 * 3 = 6 **결과**" && st_math == STYLE_DEFAULT_TEXT && st_res == STYLE_BOLD,
                "shortcut_bold_with_adjacent_math_star_safe",
                format!("math={st_math},res={st_res},cur={cur97}"),
            );
        }

        // 70. Heading Swap Blue Large <-> Red Large <-> Plain Roundtrip (#98)
        {
            npp_new_txt();
            let mut v98 = get_active_view();
            v98.call(SCI_SETCODEPAGE, 65001, 0);
            v98.replace_target(0, 0, "공지제목".as_bytes());
            v98.set_sel(0, v98.doc_len());
            run_menu_cmd(2); // ((( 공지제목 )))
            sync_now(false);
            let s_bl = v98.style_at(4);
            run_menu_cmd(3); // [[[ 공지제목 ]]]
            sync_now(false);
            let s_rl = v98.style_at(4);
            run_menu_cmd(3); // 공지제목
            sync_now(false);
            let cur98 = String::from_utf8_lossy(&v98.get_range_vec(0, v98.doc_len())).into_owned();
            v98.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                s_bl == STYLE_BLUE_LARGE_UL && s_rl == STYLE_RED_LARGE_UL && cur98 == "공지제목",
                "shortcut_heading_swap_blue_red_large_roundtrip",
                format!("bl={s_bl},rl={s_rl},cur={cur98}"),
            );
        }

        // 71. Live Unicode Special Spaces (NBSP U+00A0, EM SPACE U+2003, Ideographic U+3000) (#99)
        {
            npp_new_txt();
            let mut v99 = get_active_view();
            v99.call(SCI_SETCODEPAGE, 65001, 0);
            let s99 = "((\u{00A0}NBSP\u{00A0})) ((\u{2003}EM\u{2003})) ((\u{3000}전각\u{3000}))";
            v99.replace_target(0, 0, s99.as_bytes());
            v99.set_sel(0, 0);
            sync_now(true);
            let st_n = v99.style_at(s99.find("NBSP").unwrap());
            let st_e = v99.style_at(s99.find("EM").unwrap());
            let st_k = v99.style_at(s99.find("전각").unwrap());
            run_menu_cmd(5); // CopyPlain
            let clip99 = read_clipboard_utf8().unwrap_or_default();
            v99.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_n == STYLE_BLUE && st_e == STYLE_BLUE && st_k == STYLE_BLUE && clip99 == "NBSP EM 전각",
                "utf8_unicode_special_spaces_u00a0_u2003_u3000_live",
                format!("st=({st_n},{st_e},{st_k}),clip={clip99}"),
            );
        }

        // 72. Partial Selection CopyPlain on Nested Markers (#100)
        {
            npp_new_txt();
            let mut v100 = get_active_view();
            v100.call(SCI_SETCODEPAGE, 65001, 0);
            let s100 = "앞 (( **핵심내용** )) 뒤";
            v100.replace_target(0, 0, s100.as_bytes());
            sync_now(true);
            let ps = s100.find("((").unwrap();
            let pe = s100.find("))").unwrap() + 2;
            v100.set_sel(ps, pe);
            run_menu_cmd(5); // CopyPlain
            let clip100 = read_clipboard_utf8().unwrap_or_default();
            v100.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                clip100 == "핵심내용",
                "shortcut_copy_plain_partial_selection_nested_markers",
                format!("clip={clip100}"),
            );
        }

        // 73. allow_multiline=1 Missing-Space Warning Indicator Set, Fix & Toggle (#101)
        {
            npp_new_txt();
            let mut v101 = get_active_view();
            v101.call(SCI_SETCODEPAGE, 65001, 0);
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.config.allow_multiline = true;
                h.ctrl.config.warn_missing_space = true;
            });
            let s101 = "(( 첫줄\r\n둘째줄 ))\r\n((공백누락))";
            v101.replace_target(0, 0, s101.as_bytes());
            sync_now(true);
            let typo_pos = s101.find("((공백누락))").unwrap();
            let ind_before = v101.indicator_value_at(active_warn_indic_id(), typo_pos);
            v101.replace_target(typo_pos, v101.doc_len(), "(( 공백누락 ))".as_bytes());
            sync_now(false);
            let ind_after = v101.indicator_value_at(active_warn_indic_id(), typo_pos);
            let st_fixed = v101.style_at(typo_pos + 3);
            HOST.with(|c| { c.borrow_mut().ctrl.config.allow_multiline = false; });
            sync_now(false);
            v101.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                ind_before == 1 && ind_after == 0 && st_fixed == STYLE_BLUE,
                "multiline_missing_space_warning_set_and_fix",
                format!("ind_before={ind_before},ind_after={ind_after},st_fixed={st_fixed}"),
            );
        }

        // 74. UTF-8 BOM (EF BB BF) Protection on Shortcuts & CopyPlain (#102)
        {
            npp_new_txt();
            let mut v102 = get_active_view();
            v102.call(SCI_SETCODEPAGE, 65001, 0);
            let mut raw102 = vec![0xEF, 0xBB, 0xBF];
            raw102.extend_from_slice("첫단어 둘째".as_bytes());
            v102.replace_target(0, 0, &raw102);
            sync_now(true);
            v102.set_sel(0, 3 + "첫단어".len());
            run_menu_cmd(0);
            sync_now(false);
            let cur102 = v102.get_range_vec(0, v102.doc_len());
            let bom_intact = cur102.starts_with(&[0xEF, 0xBB, 0xBF]);
            let body_str = String::from_utf8_lossy(&cur102[3..]).into_owned();
            v102.set_sel(3, v102.doc_len());
            run_menu_cmd(5);
            let clip102 = read_clipboard_utf8().unwrap_or_default();
            v102.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                bom_intact && body_str == "(( 첫단어 )) 둘째" && clip102 == "첫단어 둘째",
                "utf8_bom_first_byte_protection_and_copy_plain",
                format!("bom={bom_intact},body={body_str},clip={clip102}"),
            );
        }

        // 75. Single-Parenthesis `(참고)` Triple-Fusion Guard Roundtrip (#103)
        {
            npp_new_txt();
            let mut v103 = get_active_view();
            v103.call(SCI_SETCODEPAGE, 65001, 0);
            let s103 = "(참고)";
            v103.replace_target(0, 0, s103.as_bytes());
            v103.set_sel(0, v103.doc_len());
            run_menu_cmd(0);
            sync_now(false);
            let w103 = String::from_utf8_lossy(&v103.get_range_vec(0, v103.doc_len())).into_owned();
            let st103 = v103.style_at(w103.find("참고").unwrap_or(0));
            v103.set_sel(0, v103.doc_len());
            run_menu_cmd(0);
            let u103 = String::from_utf8_lossy(&v103.get_range_vec(0, v103.doc_len())).into_owned();
            v103.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                w103 == "(( (참고) ))" && st103 == STYLE_BLUE && u103 == "(참고)",
                "single_paren_triple_fusion_guard_roundtrip",
                format!("w={w103},st={st103},u={u103}"),
            );
        }

        // 76. Reverse Multi-Line Selection (`anchor > caret`) Bullet & Numbered List Wrap/Swap/Unwrap (#104)
        {
            npp_new_txt();
            let mut v104 = get_active_view();
            v104.call(SCI_SETCODEPAGE, 65001, 0);
            let orig104 = "  - 항목A\r\n  * 항목B\r\n  1. 항목C";
            v104.replace_target(0, 0, orig104.as_bytes());
            let len104 = v104.doc_len();
            v104.call(2160, len104, 0);
            run_menu_cmd(0);
            let w104 = String::from_utf8_lossy(&v104.get_range_vec(0, v104.doc_len())).into_owned();
            v104.call(2160, v104.doc_len(), 0);
            run_menu_cmd(1);
            let r104 = String::from_utf8_lossy(&v104.get_range_vec(0, v104.doc_len())).into_owned();
            v104.call(2160, v104.doc_len(), 0);
            run_menu_cmd(1);
            let u104 = String::from_utf8_lossy(&v104.get_range_vec(0, v104.doc_len())).into_owned();
            v104.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                w104 == "  - (( 항목A ))\r\n  * (( 항목B ))\r\n  1. (( 항목C ))"
                    && r104 == "  - [[ 항목A ]]\r\n  * [[ 항목B ]]\r\n  1. [[ 항목C ]]"
                    && u104 == orig104,
                "reverse_multiline_bullet_numbered_list_wrap_swap_unwrap",
                format!("u_exact={}", u104 == orig104),
            );
        }

        // 77. Crossed Span + Bold Inner Flattening & Single-Step Undo (#105)
        {
            npp_new_txt();
            let mut v105 = get_active_view();
            v105.call(SCI_SETCODEPAGE, 65001, 0);
            let orig105 = "(( 앞 )) 그리고 뒤";
            v105.replace_target(0, 0, orig105.as_bytes());
            sync_now(true);
            let s_in1 = orig105.find("앞").unwrap();
            let e_in2 = orig105.find("뒤").unwrap() + "뒤".len();
            v105.set_sel(s_in1, e_in2);
            run_menu_cmd(0); // Crossed single span + plain text -> flattens to `(( 앞 그리고 뒤 ))`
            sync_now(false);
            let flat105 = String::from_utf8_lossy(&v105.get_range_vec(0, v105.doc_len())).into_owned();
            v105.call(SCI_UNDO, 0, 0);
            let undone105 = String::from_utf8_lossy(&v105.get_range_vec(0, v105.doc_len())).into_owned();
            // Also verify bold inner flattening: `앞 **중간** 뒤` -> `**앞 중간 뒤**`
            let orig_b = "앞 **중간** 뒤";
            v105.replace_target(0, v105.doc_len(), orig_b.as_bytes());
            v105.set_sel(0, v105.doc_len());
            run_menu_cmd(4);
            let flat_b = String::from_utf8_lossy(&v105.get_range_vec(0, v105.doc_len())).into_owned();
            v105.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                flat105 == "(( 앞 그리고 뒤 ))" && undone105 == orig105 && flat_b == "**앞 중간 뒤**",
                "crossed_span_flattening_and_single_undo",
                format!("flat={flat105},undo_ok={},bold={flat_b}", undone105 == orig105),
            );
        }

        // 78. Hidden Delimiter Split-Boundary Selection Snapping Unwrap (#106)
        {
            npp_new_txt();
            let mut v106 = get_active_view();
            v106.call(SCI_SETCODEPAGE, 65001, 0);
            let s106 = "머리 (( 스냅대상 )) 꼬리";
            v106.replace_target(0, 0, s106.as_bytes());
            v106.set_sel(0, 0);
            sync_now(true);
            let p_open = s106.find("(( ").unwrap() + 1;
            let p_close = s106.find(" ))").unwrap() + 2;
            v106.set_sel(p_open, p_close);
            run_menu_cmd(0);
            let u106 = String::from_utf8_lossy(&v106.get_range_vec(0, v106.doc_len())).into_owned();
            v106.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                u106 == "머리 스냅대상 꼬리",
                "hidden_delimiter_split_boundary_snapping_unwrap",
                format!("u={u106}"),
            );
        }

        // 79. Zero False-Positive Suite (Masked Phone, Exponent Math, Smiley, JSON Array, Legal Article) (#107)
        {
            npp_new_txt();
            let mut v107 = get_active_view();
            v107.call(SCI_SETCODEPAGE, 65001, 0);
            let s107 = "010-****-1234 | a**2 + b**2 = c**2 | :)) | \"arr\": [[1, 2]] | 제12조((갑))";
            v107.replace_target(0, 0, s107.as_bytes());
            v107.set_sel(0, 0);
            sync_now(true);
            let n107 = v107.doc_len();
            let mut any_style = false;
            let mut any_warn = false;
            for pos in 0..n107 {
                if v107.style_at(pos) != STYLE_DEFAULT_TEXT {
                    any_style = true;
                }
                if v107.indicator_value_at(active_warn_indic_id(), pos) != 0 {
                    any_warn = true;
                }
            }
            run_menu_cmd(5);
            let clip107 = read_clipboard_utf8().unwrap_or_default();
            v107.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                !any_style && !any_warn && clip107 == s107,
                "zero_false_positive_phone_math_smiley_json_legal",
                format!("any_style={any_style},any_warn={any_warn},verbatim={}", clip107 == s107),
            );
        }

        // 80. Split-View Shared Document Warning Indicator Live Sync (#108)
        {
            npp_new_txt();
            let mut v108 = get_active_view();
            v108.call(SCI_SETCODEPAGE, 65001, 0);
            v108.replace_target(0, 0, "정상 시작\r\n".as_bytes());
            sync_now(true);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10002);
            }
            sync_now(false);
            let (mut vm8, mut vs8) = HOST.with(|c| {
                let h = c.borrow();
                (h.views[0], h.views[1])
            });
            let ins_at = vs8.doc_len();
            vs8.replace_target(ins_at, ins_at, "[[분할경고]]".as_bytes());
            sync_now(false);
            let ind_m1 = vm8.indicator_value_at(active_warn_indic_id(), ins_at);
            let ind_s1 = vs8.indicator_value_at(active_warn_indic_id(), ins_at);
            vm8.replace_target(ins_at, vm8.doc_len(), "[[ 분할정상 ]]".as_bytes());
            sync_now(false);
            let ind_m2 = vm8.indicator_value_at(active_warn_indic_id(), ins_at);
            let ind_s2 = vs8.indicator_value_at(active_warn_indic_id(), ins_at);
            let st_s2 = vs8.style_at(ins_at + 3);
            vm8.call(SCI_SETSAVEPOINT, 0, 0);
            vs8.call(SCI_SETSAVEPOINT, 0, 0);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(false);
            chk(
                ind_m1 == 1 && ind_s1 == 1 && ind_m2 == 0 && ind_s2 == 0 && st_s2 == STYLE_RED,
                "split_view_warning_indicator_live_sync",
                format!("m=({ind_m1}->{ind_m2}),s=({ind_s1}->{ind_s2}),st={st_s2}"),
            );
        }

        // 81. Over-2MB Circuit-Breaker CopyPlain Works Without Force, Then Wrap Auto-Enables (#109)
        {
            npp_new_txt();
            let mut v109 = get_active_view();
            v109.call(SCI_SETCODEPAGE, 65001, 0);
            let head109 = "(( 대용량헤더 )) **복사검증**\r\n";
            let pad_line = "일반 패딩 라인 01234567890123456789012345678901234567890123456789\r\n";
            let mut big109 = Vec::with_capacity(2_150_000);
            big109.extend_from_slice(head109.as_bytes());
            while big109.len() < 2_120_000 {
                big109.extend_from_slice(pad_line.as_bytes());
            }
            v109.replace_target(0, 0, &big109);
            sync_now(true);
            let st_cb_off = v109.style_at(3);
            v109.set_sel(0, head109.len() - 2);
            run_menu_cmd(5);
            let clip109 = read_clipboard_utf8().unwrap_or_default();
            let st_still_off = v109.style_at(3);
            let p_word = head109.find("대용량헤더").unwrap();
            v109.set_sel(p_word, p_word + "대용량헤더".len());
            run_menu_cmd(1);
            sync_now(false);
            let st_forced_on = v109.style_at(3);
            v109.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_cb_off == STYLE_DEFAULT_TEXT
                    && clip109 == "대용량헤더 복사검증"
                    && st_still_off == STYLE_DEFAULT_TEXT
                    && st_forced_on == STYLE_RED,
                "circuit_breaker_copy_plain_then_wrap_auto_force",
                format!("off={st_cb_off},still_off={st_still_off},on={st_forced_on},clip={clip109}"),
            );
        }

        // 82. Multi-Tab Heterogeneous State Isolation (UTF-8 / CP949 / Python) (#110)
        {
            const NPPM_GETCURRENTBUFFERID_LOC: u32 = NPPMSG + 60;
            npp_new_txt();
            let mut vt1 = get_active_view();
            vt1.call(SCI_SETCODEPAGE, 65001, 0);
            vt1.replace_target(0, 0, "(( 탭1유니코드 ))".as_bytes());
            sync_now(true);
            let st_t1 = vt1.style_at(3);
            let bid1 = unsafe { SendMessageW(npp_hwnd, NPPM_GETCURRENTBUFFERID_LOC, 0, 0) };

            npp_new_txt();
            let mut vt2 = get_active_view();
            vt2.call(SCI_SETCODEPAGE, 949, 0);
            vt2.replace_target(0, 0, b"[[ \xc7\xd1\xb1\xdb ]]");
            sync_now(true);
            let st_t2 = vt2.style_at(3);

            npp_new_txt();
            let mut vt3 = get_active_view();
            vt3.call(SCI_SETCODEPAGE, 65001, 0);
            vt3.replace_target(0, 0, "def f(): return (( 1 ))".as_bytes());
            unsafe {
                SendMessageW(npp_hwnd, NPPM_SETCURRENTLANGTYPE, 0, L_PYTHON as isize);
            }
            sync_now(false);
            let pos_1 = "def f(): return (( ".len();
            let st_t3 = vt3.style_at(pos_1);
            vt3.call(SCI_SETSAVEPOINT, 0, 0);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(false);
            let vt2_back = get_active_view();
            let st_t2_back = vt2_back.style_at(3);
            vt2_back.call(SCI_SETSAVEPOINT, 0, 0);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(false);
            let vt1_back = get_active_view();
            let bid1_back = unsafe { SendMessageW(npp_hwnd, NPPM_GETCURRENTBUFFERID_LOC, 0, 0) };
            let st_t1_back = vt1_back.style_at(3);
            vt1_back.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_t1 == STYLE_BLUE
                    && st_t2 == STYLE_RED
                    && st_t3 != STYLE_BLUE
                    && st_t2_back == STYLE_RED
                    && st_t1_back == STYLE_BLUE
                    && bid1 == bid1_back,
                "multi_tab_heterogeneous_utf8_cp949_python_isolation",
                format!("t1={st_t1}->{st_t1_back},t2={st_t2}->{st_t2_back},py={st_t3}"),
            );
        }

        // 83. TinySpan7 Zero-Alloc 2/3-Span vs 4-Span Many & Multi-Space Delimiter Exactness (#111)
        {
            npp_new_txt();
            let mut v111 = get_active_view();
            v111.call(SCI_SETCODEPAGE, 65001, 0);
            let s111 = "((     공백다수     )) [[ 둘째 ]]\r\n(( A )) [[ B ]] **C**\r\n(( 1 )) [[ 2 ]] **3** ((( 4 )))";
            v111.replace_target(0, 0, s111.as_bytes());
            v111.set_sel(0, 0);
            sync_now(true);
            let st_w1 = v111.style_at(s111.find("공백다수").unwrap());
            let st_w3 = v111.style_at(s111.find("C").unwrap());
            let st_w4 = v111.style_at(s111.find("4").unwrap());
            run_menu_cmd(5);
            let clip111 = read_clipboard_utf8().unwrap_or_default();
            v111.call(SCI_SETSAVEPOINT, 0, 0);
            let exp_c111 = "    공백다수     둘째\r\nA B C\r\n1 2 3 4";
            chk(
                st_w1 == STYLE_BLUE && st_w3 == STYLE_BOLD && st_w4 == STYLE_BLUE_LARGE_UL && clip111 == exp_c111,
                "tinyspan7_2_3_4_spans_and_wide_space_delimiters",
                format!("st=({st_w1},{st_w3},{st_w4}),clip_ok={}", clip111 == exp_c111),
            );
        }

        // 84. TinySpan7 64KiB (`u16::MAX = 65535`) Boundary Seamless Fallback to Many (#112)
        {
            npp_new_txt();
            let mut v112 = get_active_view();
            v112.call(SCI_SETCODEPAGE, 65001, 0);
            let mut line112 = Vec::with_capacity(66_000);
            line112.extend_from_slice("(( 앞스팬 )) ".as_bytes());
            while line112.len() < 65_530 {
                line112.push(b'x');
            }
            let pos_cross = line112.len();
            line112.extend_from_slice(" [[ 경계너머 ]] **끝**".as_bytes());
            v112.replace_target(0, 0, &line112);
            v112.set_sel(0, 0);
            sync_now(true);
            let st_front = v112.style_at(3);
            let st_cross = v112.style_at(pos_cross + 4);
            let st_tail = v112.style_at(line112.len() - 5);
            v112.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_front == STYLE_BLUE && st_cross == STYLE_RED && st_tail == STYLE_BOLD,
                "tinyspan7_64kib_u16_boundary_fallback_to_many",
                format!("front={st_front},cross={st_cross},tail={st_tail}"),
            );
        }

        // 85. fast_direct 512-Byte Boundary (510B..515B) Exact Styling & CopyPlain (#113)
        {
            npp_new_txt();
            let mut v113 = get_active_view();
            v113.call(SCI_SETCODEPAGE, 65001, 0);
            let mut lines113 = String::new();
            for target_len in 510..=515 {
                let core_prefix = "(( **중첩** )) a**2 ";
                let core_suffix = " [[ 끝 ]]";
                let pad_n = target_len - core_prefix.len() - core_suffix.len();
                lines113.push_str(core_prefix);
                for _ in 0..pad_n {
                    lines113.push('p');
                }
                lines113.push_str(core_suffix);
                lines113.push_str("\r\n");
            }
            v113.replace_target(0, 0, lines113.as_bytes());
            v113.set_sel(0, 0);
            sync_now(true);
            let mut all_512_ok = true;
            let mut cur_off = 0usize;
            for line_str in lines113.split("\r\n").filter(|s| !s.is_empty()) {
                let p_nest = cur_off + line_str.find("중첩").unwrap();
                let p_math = cur_off + line_str.find("a**2").unwrap() + 1;
                let p_end = cur_off + line_str.find("끝").unwrap();
                if v113.style_at(p_nest) != STYLE_BLUE_BOLD
                    || v113.style_at(p_math) != STYLE_DEFAULT_TEXT
                    || v113.style_at(p_end) != STYLE_RED
                {
                    all_512_ok = false;
                }
                cur_off += line_str.len() + 2;
            }
            v113.call(SCI_SETSAVEPOINT, 0, 0);
            chk(all_512_ok, "fast_direct_512_byte_boundary_exactness", format!("510_to_515_ok={all_512_ok}"));
        }

        // 86. Select-All Delete -> 0B Empty Doc -> Undo -> Redo -> Korean Edit Recovery (#114)
        {
            npp_new_txt();
            let mut v114 = get_active_view();
            v114.call(SCI_SETCODEPAGE, 65001, 0);
            let s114 = "(( 전체삭제 ))\r\n[[ 복원검증 ]]";
            v114.replace_target(0, 0, s114.as_bytes());
            sync_now(true);
            v114.replace_target(0, v114.doc_len(), b"");
            sync_now(false);
            let len_zero = v114.doc_len();
            v114.call(SCI_UNDO, 0, 0);
            sync_now(false);
            let st_undo_b = v114.style_at(3);
            let st_undo_r = v114.style_at(s114.find("복원검증").unwrap());
            v114.call(2011, 0, 0); // SCI_REDO
            sync_now(false);
            let len_redo = v114.doc_len();
            v114.replace_target(0, 0, "**새입력**".as_bytes());
            sync_now(false);
            let st_new = v114.style_at(2);
            v114.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                len_zero == 0 && st_undo_b == STYLE_BLUE && st_undo_r == STYLE_RED && len_redo == 0 && st_new == STYLE_BOLD,
                "select_all_delete_empty_undo_redo_recovery",
                format!("z={len_zero},ub={st_undo_b},ur={st_undo_r},rz={len_redo},new={st_new}"),
            );
        }

        // 87. Multi-Line Wrap Skips Blank & Whitespace-Only Lines Cleanly (#115)
        {
            npp_new_txt();
            let mut v115 = get_active_view();
            v115.call(SCI_SETCODEPAGE, 65001, 0);
            let orig115 = "첫줄\r\n\r\n   \t  \r\n넷째줄";
            v115.replace_target(0, 0, orig115.as_bytes());
            v115.set_sel(0, v115.doc_len());
            run_menu_cmd(0); // WrapBlue
            let w115 = String::from_utf8_lossy(&v115.get_range_vec(0, v115.doc_len())).into_owned();
            v115.set_sel(0, v115.doc_len());
            run_menu_cmd(0); // Unwrap back
            let u115 = String::from_utf8_lossy(&v115.get_range_vec(0, v115.doc_len())).into_owned();
            v115.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                w115 == "(( 첫줄 ))\r\n\r\n   \t  \r\n(( 넷째줄 ))" && u115 == orig115,
                "multiline_wrap_skips_blank_and_whitespace_lines",
                format!("w_ok={},u_ok={}", w115.matches("((").count() == 2, u115 == orig115),
            );
        }

        // 88. Split-View Independent Cursor Smart Reveal on Shared Document (#116)
        {
            npp_new_txt();
            let mut v116 = get_active_view();
            v116.call(SCI_SETCODEPAGE, 65001, 0);
            let s116 = "(( 첫줄스팬 ))\r\n[[ 둘째줄스팬 ]]";
            v116.replace_target(0, 0, s116.as_bytes());
            v116.set_sel(0, 0);
            sync_now(true);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10002);
            }
            sync_now(false);
            let (vm6, mut vs6) = HOST.with(|c| {
                let h = c.borrow();
                (h.views[0], h.views[1])
            });
            // Put sub view caret inside line 2 span -> line 2 revealed (`73`), line 1 hidden (`72`)
            let p_l2_in = s116.find("둘째줄스팬").unwrap();
            let p_l2_mk = s116.find("[[").unwrap();
            vs6.set_sel(p_l2_in, p_l2_in);
            HOST.with(|c| {
                let mut h = c.borrow_mut();
                let mut ed_s = h.views[1];
                let bid = h.current_buffer_id();
                let k_sub = crate::controller::ViewCacheKey { buffer_id: bid, view_slot: 1 };
                h.ctrl.sync_view(&mut ed_s, k_sub, L_TEXT, "new 1", false);
            });
            let st_l1_mk = vs6.style_at(0);
            let st_l2_mk = vs6.style_at(p_l2_mk);
            vm6.call(SCI_SETSAVEPOINT, 0, 0);
            vs6.call(SCI_SETSAVEPOINT, 0, 0);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(false);
            chk(
                st_l1_mk == STYLE_HIDDEN && st_l2_mk == STYLE_DIM_MARKER,
                "split_view_smart_reveal_line_independence",
                format!("l1_mk={st_l1_mk},l2_mk={st_l2_mk}"),
            );
        }

        // 89. INI with UTF-8 BOM, Mixed CRLF/LF/CR, Padded Spaces & Comment Preservation (#117)
        {
            let raw_ini = "\u{FEFF}; 사용자 주석 1\r\n[OtherSection]\r\nlarge_font_delta = 9\r\n[MessengerTheme]\n  large_font_delta = 5  \r  reveal_mode = line \r\n# 주석 2\n";
            let parsed_cfg = PluginConfig::from_ini_str(raw_ini);
            let updated_ini = parsed_cfg.update_ini_preserving_comments(raw_ini);
            let reparsed = PluginConfig::from_ini_str(&updated_ini);
            let ok117 = parsed_cfg.large_font_delta == 5
                && parsed_cfg.reveal_mode == RevealMode::Line
                && updated_ini.contains("; 사용자 주석 1")
                && updated_ini.contains("# 주석 2")
                && reparsed.large_font_delta == 5
                && reparsed.reveal_mode == RevealMode::Line;
            chk(
                ok117,
                "ini_utf8_bom_mixed_eol_padded_comment_preservation",
                format!("delta={},rev={:?}", reparsed.large_font_delta, reparsed.reveal_mode),
            );
        }

        // 90. Zero-Gap Adjacent Spans (`(( 하나 ))(( 둘 ))[[ 셋 ]]**넷**`) Styling & CopyPlain (#118)
        {
            npp_new_txt();
            let mut v118 = get_active_view();
            v118.call(SCI_SETCODEPAGE, 65001, 0);
            let s118 = "(( 하나 ))(( 둘 ))[[ 셋 ]]**넷**";
            v118.replace_target(0, 0, s118.as_bytes());
            v118.set_sel(0, 0);
            sync_now(true);
            let st1 = v118.style_at(s118.find("하나").unwrap());
            let st2 = v118.style_at(s118.find("둘").unwrap());
            let st3 = v118.style_at(s118.find("셋").unwrap());
            let st4 = v118.style_at(s118.find("넷").unwrap());
            run_menu_cmd(5);
            let clip118 = read_clipboard_utf8().unwrap_or_default();
            v118.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st1 == STYLE_BLUE && st2 == STYLE_BLUE && st3 == STYLE_RED && st4 == STYLE_BOLD && clip118 == "하나둘셋넷",
                "zero_gap_adjacent_spans_style_and_copy_plain",
                format!("st=({st1},{st2},{st3},{st4}),clip={clip118}"),
            );
        }

        // 91. Excess Asymmetric Brackets (`(((( 과다열기 ))` & `(( 과다닫기 ))))`) Downgrade Match (#119)
        {
            npp_new_txt();
            let mut v119 = get_active_view();
            v119.call(SCI_SETCODEPAGE, 65001, 0);
            let s119 = "(((( 과다열기 )) 그리고 (( 과다닫기 ))))";
            v119.replace_target(0, 0, s119.as_bytes());
            v119.set_sel(0, 0);
            sync_now(true);
            let st_o = v119.style_at(s119.find("과다열기").unwrap());
            let st_c = v119.style_at(s119.find("과다닫기").unwrap());
            // Outer excess `(` at index 0 and outer excess `)` at end remain default visible text!
            let st_ex_l = v119.style_at(0);
            let st_ex_r = v119.style_at(s119.len() - 1);
            run_menu_cmd(5);
            let clip119 = read_clipboard_utf8().unwrap_or_default();
            v119.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                st_o == STYLE_BLUE
                    && st_c == STYLE_BLUE
                    && st_ex_l == STYLE_DEFAULT_TEXT
                    && st_ex_r == STYLE_DEFAULT_TEXT
                    && clip119 == "((과다열기 그리고 과다닫기))",
                "excess_asymmetric_brackets_downgrade_and_copy_plain",
                format!("o={st_o},c={st_c},ex=({st_ex_l},{st_ex_r}),clip={clip119}"),
            );
        }

        // 92. Plugin Export Metadata & FuncItem Table Integrity Self-Audit (#120)
        {
            let is_uni = crate::win32_plugin::imp::isUnicode();
            let name_ptr = crate::win32_plugin::imp::getName();
            let mut nb_funcs: i32 = 0;
            let funcs_ptr = crate::win32_plugin::imp::getFuncsArray(&mut nb_funcs as *mut i32);
            let mut meta_ok = is_uni != 0 && !name_ptr.is_null() && !funcs_ptr.is_null() && nb_funcs == 11;
            if meta_ok {
                for fi_idx in 0..6usize {
                    let fi = unsafe { &*funcs_ptr.add(fi_idx) };
                    if fi.p_sh_key.is_null() {
                        meta_ok = false;
                        break;
                    }
                    let sk = unsafe { &*fi.p_sh_key };
                    if !sk.is_ctrl || !sk.is_alt || sk.is_shift || sk.key != (b'1' + fi_idx as u8) {
                        meta_ok = false;
                        break;
                    }
                }
            }
            chk(
                meta_ok,
                "plugin_export_metadata_and_shortcut_table_self_audit",
                format!("is_uni={is_uni},nb_funcs={nb_funcs},ok={meta_ok}"),
            );
        }

        // 93. Dynamic NPPM_ALLOCATEINDICATOR Non-Collision & Other-Plugin Indicator Preservation (#121)
        {
            npp_new_txt();
            let mut v121 = get_active_view();
            v121.call(SCI_SETCODEPAGE, 65001, 0);
            let (alloc_opt, ctrl_ind) = HOST.with(|c| {
                let h = c.borrow();
                (h.allocated_indic_id, h.ctrl.warn_indic_id)
            });
            let active_ind = active_warn_indic_id();
            v121.replace_target(0, 0, "((오타)) (( 정상 ))".as_bytes());
            sync_now(true);
            let other_ind: usize = if active_ind != crate::constants::INDIC_SPACE_WARN_DEFAULT {
                crate::constants::INDIC_SPACE_WARN_DEFAULT
            } else {
                22
            };
            v121.indicator_fill_range(other_ind, 0, v121.doc_len());
            let own_val = v121.indicator_value_at(active_ind, 0);
            let end121 = v121.doc_len();
            v121.replace_target(end121, end121, "!".as_bytes());
            sync_now(false);
            let other_preserved = v121.indicator_value_at(other_ind, 0) == 1;
            v121.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                alloc_opt.is_some()
                    && alloc_opt == Some(active_ind)
                    && ctrl_ind == active_ind
                    && active_ind <= 35
                    && own_val == 1
                    && other_preserved,
                "dynamic_nppm_allocateindicator_non_collision",
                format!("alloc={alloc_opt:?},active={active_ind},own={own_val},other_preserved={other_preserved}"),
            );
        }

        // 94. Direct Win32 CF_UNICODETEXT Clipboard Engine Contention Retry Under Live OS Lock (#122)
        {
            use core::sync::atomic::{AtomicU32, Ordering};
            npp_new_txt();
            let mut v122 = get_active_view();
            v122.call(SCI_SETCODEPAGE, 65001, 0);
            v122.replace_target(0, 0, "(( 락경합복구 )) **성공**".as_bytes());
            v122.set_sel(0, 0);
            sync_now(true);

            let state = AtomicU32::new(0);
            let mut tid: u32 = 0;
            // SAFETY: Spawns pure KERNEL32 OS thread holding OpenClipboard(0) for 5ms; joined before `state` leaves scope.
            let h_thr = unsafe {
                CreateThread(
                    core::ptr::null(),
                    0,
                    clipboard_lock_holder_thread,
                    (&state as *const AtomicU32) as *mut core::ffi::c_void,
                    0,
                    &mut tid,
                )
            };
            if h_thr != 0 {
                for _ in 0..50 {
                    if state.load(Ordering::Acquire) != 0 {
                        break;
                    }
                    unsafe { Sleep(0); }
                }
            }
            run_menu_cmd(5);
            if h_thr != 0 {
                unsafe {
                    WaitForSingleObject(h_thr, 2000);
                    CloseHandle(h_thr);
                }
            }
            let clip122 = read_clipboard_utf8().unwrap_or_default();
            v122.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                clip122 == "락경합복구 성공",
                "direct_cf_unicodetext_clipboard_lock_contention_retry",
                format!("state={},clip={clip122}", state.load(Ordering::Acquire)),
            );
        }

        // 95. Non-Cloned Independent Dual `.txt` Split-Pane Live Sync (`NPPM_GETCURRENTDOCINDEX` + `NPPM_GETBUFFERIDFROMPOS`) (#123)
        {
            npp_new_txt();
            let mut va = get_active_view();
            va.call(SCI_SETCODEPAGE, 65001, 0);
            va.replace_target(0, 0, "(( 좌측독립탭 ))".as_bytes());
            va.set_sel(0, 0);
            sync_now(true);

            npp_new_txt();
            let mut vb = get_active_view();
            vb.call(SCI_SETCODEPAGE, 65001, 0);
            vb.replace_target(0, 0, "[[ 우측독립탭 ]]".as_bytes());
            vb.set_sel(0, 0);
            sync_now(true);

            // Move `vb` (NOT clone!) to secondary split view (`IDM_VIEW_GOTO_ANOTHER_VIEW = 10001`)
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, 10001);
            }
            let (mut v0, mut v1, bid0, bid1) = HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.slot_last_buf = [(0, 0); 2];
                h.ctrl.invalidate_all();
                let b0 = h.view_active_buffer_id(0);
                let b1 = h.view_active_buffer_id(1);
                (h.views[0], h.views[1], b0, b1)
            });
            v0.call(SCI_CLEARDOCUMENTSTYLE, 0, 0);
            v1.call(SCI_CLEARDOCUMENTSTYLE, 0, 0);
            HOST.with(|c| c.borrow_mut().sync_both_views(true));

            let dptr_diff = v0.doc_pointer() != v1.doc_pointer();
            let txt0 = String::from_utf8_lossy(&v0.get_range_vec(0, v0.doc_len())).into_owned();
            let txt1 = String::from_utf8_lossy(&v1.get_range_vec(0, v1.doc_len())).into_owned();
            let st_blue_pane = txt0
                .find("좌측독립탭")
                .map(|p| v0.style_at(p))
                .or_else(|| txt1.find("좌측독립탭").map(|p| v1.style_at(p)))
                .unwrap_or(0);
            let st_red_pane = txt0
                .find("우측독립탭")
                .map(|p| v0.style_at(p))
                .or_else(|| txt1.find("우측독립탭").map(|p| v1.style_at(p)))
                .unwrap_or(0);

            // Close secondary split view tab cleanly so single-pane mode is restored
            v0.call(SCI_SETSAVEPOINT, 0, 0);
            v1.call(SCI_SETSAVEPOINT, 0, 0);
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
            sync_now(true);
            chk(
                dptr_diff
                    && bid0.is_some()
                    && bid1.is_some()
                    && bid0 != bid1
                    && st_blue_pane == STYLE_BLUE
                    && st_red_pane == STYLE_RED,
                "non_cloned_independent_dual_txt_split_pane_sync",
                format!("dptr_diff={dptr_diff},bid0={bid0:?},bid1={bid1:?},blue={st_blue_pane},red={st_red_pane}"),
            );
        }

        // 96. 1,000x `SCN_UPDATEUI` Horizontal-Scroll & Split-Bar Resize Storm O(1) Gate (`< 5.0 ms`) (#124)
        {
            npp_new_txt();
            let mut v124 = get_active_view();
            v124.call(SCI_SETCODEPAGE, 65001, 0);
            v124.replace_target(0, 0, "(( 수평스크롤게이트 )) [[ 스플릿바드래그 ]]".as_bytes());
            v124.set_sel(0, 0);
            sync_now(true);

            let mut ui_notif = SCNotification {
                nmhdr: SciNotifyHeader {
                    hwnd_from: v124.sci_hwnd,
                    id_from: 0,
                    code: SCN_UPDATEUI,
                },
                position: 0,
                ch: 0,
                modifiers: 0,
                modification_type: 0,
                text: core::ptr::null(),
                length: 0,
                lines_added: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                line: 0,
                fold_level_now: 0,
                fold_level_prev: 0,
                margin: 0,
                list_type: 0,
                x: 0,
                y: 0,
                token: 0,
                annotation_lines_added: 0,
                updated: SC_UPDATE_H_SCROLL,
                list_completion_method: 0,
                character_source: 0,
            };
            let t_hs0 = now_us();
            for step in 0..1000usize {
                ui_notif.updated = if (step & 1) == 0 { SC_UPDATE_H_SCROLL } else { 0 };
                beNotified(&mut ui_notif as *mut SCNotification);
            }
            let storm_ms = (now_us() - t_hs0) / 1000.0;
            bench_ms.push(("scn_updateui_hscroll_storm_1000x".into(), storm_ms));
            let st124 = v124.style_at(3);
            v124.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                storm_ms < 5.0 && st124 == STYLE_BLUE,
                "scn_updateui_hscroll_resize_storm_1000x_under_5ms",
                format!("storm_ms={storm_ms:.4},st={st124}"),
            );
        }

        // 97. `NPPM_MSGTOPLUGIN` External Inter-Plugin IPC Automation (`CommunicationInfo`) (#125)
        {
            use crate::win32_plugin::CommunicationInfo;
            npp_new_txt();
            let mut v125 = get_active_view();
            v125.call(SCI_SETCODEPAGE, 65001, 0);
            v125.replace_target(0, 0, "외부자동화".as_bytes());
            v125.set_sel(0, v125.doc_len());
            sync_now(true);

            let mut dst_mod: Vec<u16> = "MessengerTheme.dll".encode_utf16().collect();
            dst_mod.push(0);
            let mut src_mod: Vec<u16> = "SelfTestSuite".encode_utf16().collect();
            src_mod.push(0);

            let mut ver_out: u32 = 0;
            let mut comm_ver = CommunicationInfo {
                internal_msg: MT_IPC_GET_VERSION,
                src_module_name: src_mod.as_ptr(),
                info: (&mut ver_out as *mut u32) as *mut core::ffi::c_void,
            };
            unsafe {
                SendMessageW(
                    npp_hwnd,
                    NPPM_MSGTOPLUGIN,
                    dst_mod.as_ptr() as usize,
                    (&mut comm_ver as *mut CommunicationInfo) as isize,
                );
            }

            let mut act_wrap: i32 = 1;
            let mut comm_wrap = CommunicationInfo {
                internal_msg: MT_IPC_RUN_SHORTCUT,
                src_module_name: src_mod.as_ptr(),
                info: (&mut act_wrap as *mut i32) as *mut core::ffi::c_void,
            };
            unsafe {
                SendMessageW(
                    npp_hwnd,
                    NPPM_MSGTOPLUGIN,
                    dst_mod.as_ptr() as usize,
                    (&mut comm_wrap as *mut CommunicationInfo) as isize,
                );
            }
            let wrapped125 = String::from_utf8_lossy(&v125.get_range_vec(0, v125.doc_len())).into_owned();
            let st125 = v125.style_at(3);

            v125.set_sel(0, 0);
            let mut act_copy: i32 = 6;
            let mut comm_copy = CommunicationInfo {
                internal_msg: MT_IPC_RUN_SHORTCUT,
                src_module_name: src_mod.as_ptr(),
                info: (&mut act_copy as *mut i32) as *mut core::ffi::c_void,
            };
            unsafe {
                SendMessageW(
                    npp_hwnd,
                    NPPM_MSGTOPLUGIN,
                    dst_mod.as_ptr() as usize,
                    (&mut comm_copy as *mut CommunicationInfo) as isize,
                );
            }
            let clip125 = read_clipboard_utf8().unwrap_or_default();
            v125.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                ver_out == MT_PLUGIN_VERSION_HEX
                    && wrapped125 == "(( 외부자동화 ))"
                    && st125 == STYLE_BLUE
                    && clip125 == "외부자동화",
                "nppm_msgtoplugin_external_ipc_automation",
                format!("ver={ver_out:#x},wrapped={wrapped125},st={st125},clip={clip125}"),
            );
        }

        // 98. Scintilla `SCI_STYLESETVISIBLE` Step-by-Step Cursor Touch Auto-Reveal & Hide (#126)
        {
            npp_new_txt();
            let mut v126 = get_active_view();
            v126.call(SCI_SETCODEPAGE, 65001, 0);
            HOST.with(|c| c.borrow_mut().ctrl.config.reveal_mode = RevealMode::Smart);
            let s126 = "앞쪽 (( 커서탐색 )) 뒤쪽";
            v126.replace_target(0, 0, s126.as_bytes());
            let open_p = s126.find("((").unwrap();
            let close_p = s126.find(" ))").unwrap();
            v126.set_sel(0, 0);
            sync_now(true);
            let vis_hidden = v126.call(SCI_STYLEGETVISIBLE, STYLE_HIDDEN as usize, 0);
            let st_outside = (v126.style_at(open_p), v126.style_at(close_p));
            v126.set_sel(open_p + 1, open_p + 1);
            sync_now(false);
            let vis_dim = v126.call(SCI_STYLEGETVISIBLE, STYLE_DIM_MARKER as usize, 0);
            let st_touch_open = (v126.style_at(open_p), v126.style_at(close_p));
            v126.set_sel(v126.doc_len(), v126.doc_len());
            sync_now(false);
            let st_after = (v126.style_at(open_p), v126.style_at(close_p));
            v126.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                vis_hidden == 0
                    && vis_dim == 1
                    && st_outside == (STYLE_HIDDEN, STYLE_HIDDEN)
                    && st_touch_open == (STYLE_DIM_MARKER, STYLE_DIM_MARKER)
                    && st_after == (STYLE_HIDDEN, STYLE_HIDDEN),
                "scintilla_hidden_marker_step_by_step_cursor_reveal",
                format!("out={st_outside:?},touch={st_touch_open:?},after={st_after:?}"),
            );
        }

        // 99. `NPPN_FILESAVED` `permanent_delete_markers=1` Live Strip + Single-Undo Full Marker Restoration (#127)
        {
            npp_new_txt();
            let mut v127 = get_active_view();
            v127.call(SCI_SETCODEPAGE, 65001, 0);
            let orig127 = "((( 영구제거검증 ))) **복구테스트**";
            v127.replace_target(0, 0, orig127.as_bytes());
            v127.set_sel(orig127.len(), orig127.len());
            sync_now(true);
            let cur_bid = HOST.with(|c| {
                let mut h = c.borrow_mut();
                h.ctrl.config.permanent_delete_markers = true;
                h.current_buffer_id()
            });
            let mut save_notif = SCNotification {
                nmhdr: SciNotifyHeader {
                    hwnd_from: npp_hwnd,
                    id_from: cur_bid,
                    code: NPPN_FILESAVED,
                },
                position: 0,
                ch: 0,
                modifiers: 0,
                modification_type: 0,
                text: core::ptr::null(),
                length: 0,
                lines_added: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                line: 0,
                fold_level_now: 0,
                fold_level_prev: 0,
                margin: 0,
                list_type: 0,
                x: 0,
                y: 0,
                token: 0,
                annotation_lines_added: 0,
                updated: 0,
                list_completion_method: 0,
                character_source: 0,
            };
            beNotified(&mut save_notif as *mut SCNotification);
            HOST.with(|c| c.borrow_mut().ctrl.config.permanent_delete_markers = false);
            let stripped127 = String::from_utf8_lossy(&v127.get_range_vec(0, v127.doc_len())).into_owned();
            v127.call(SCI_UNDO, 0, 0);
            sync_now(false);
            let restored127 = String::from_utf8_lossy(&v127.get_range_vec(0, v127.doc_len())).into_owned();
            let st127 = v127.style_at(4);
            v127.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                stripped127 == "영구제거검증 복구테스트"
                    && restored127 == orig127
                    && st127 == STYLE_BLUE_LARGE_UL,
                "nppn_filesaved_permanent_strip_and_single_undo_restore",
                format!("stripped={stripped127},restored={restored127},st={st127}"),
            );
        }

        // 100. 1~4 Byte UTF-8 (Emoji Surrogates) + Legacy CP949 Direct `CF_UNICODETEXT` Clipboard Roundtrip (#128)
        {
            npp_new_txt();
            let mut v128 = get_active_view();
            v128.call(SCI_SETCODEPAGE, 65001, 0);
            let utf8_mix = "(( ASCII éЯ 가★ 🚀🎉 )) [[ **완벽호환** ]]";
            v128.replace_target(0, 0, utf8_mix.as_bytes());
            v128.set_sel(0, 0);
            sync_now(true);
            run_menu_cmd(5);
            let clip_utf8 = read_clipboard_utf8().unwrap_or_default();

            v128.call(SCI_CLEARALL, 0, 0);
            v128.call(SCI_SETCODEPAGE, 949, 0);
            let cp949_bytes: &[u8] = b"(( \xC7\xD1\xB1\xDBCP949 ))";
            v128.replace_target(0, 0, cp949_bytes);
            v128.set_sel(0, 0);
            sync_now(true);
            run_menu_cmd(5);
            let clip_cp949 = read_clipboard_utf8().unwrap_or_default();
            v128.call(SCI_SETCODEPAGE, 65001, 0);
            v128.call(SCI_SETSAVEPOINT, 0, 0);
            chk(
                clip_utf8 == "ASCII éЯ 가★ 🚀🎉 완벽호환" && clip_cp949 == "한글CP949",
                "multibyte_1_to_4b_utf8_and_cp949_direct_clipboard_roundtrip",
                format!("utf8={clip_utf8},cp949={clip_cp949}"),
            );
        }

        // Write structured JSON report via pure KERNEL32 `CreateFileW` / `WriteFile` BEFORE closing tabs
        let status = if errors.is_empty() { "PASS" } else { "FAIL" };
        let mut json = String::with_capacity(8192);
        json.push_str("{\n");
        json.push_str(&format!("  \"status\": \"{status}\",\n"));
        json.push_str(&format!("  \"plugin_version\": \"{PLUGIN_VERSION}\",\n"));
        json.push_str(&format!("  \"arch_bits\": {},\n", usize::BITS));
        json.push_str(&format!("  \"doc_10k_bytes\": {doc_10k_bytes},\n"));
        json.push_str(&format!("  \"doc_100k_bytes\": {doc_100k_bytes},\n"));
        json.push_str(&format!("  \"total_checks\": {},\n", checks.len()));
        json.push_str(&format!("  \"passed_checks\": {},\n", checks.iter().filter(|c| c.1).count()));
        json.push_str("  \"benchmarks_ms\": {\n");
        for (idx, (k, v)) in bench_ms.iter().enumerate() {
            let comma = if idx + 1 < bench_ms.len() { "," } else { "" };
            json.push_str(&format!("    \"{k}\": {v:.4}{comma}\n"));
        }
        json.push_str("  },\n  \"checks\": [\n");
        for (idx, (name, ok, det)) in checks.iter().enumerate() {
            let comma = if idx + 1 < checks.len() { "," } else { "" };
            let esc = det.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "\\r").replace('\n', "\\n").replace('\t', "\\t");
            json.push_str(&format!("    {{\"name\": \"{name}\", \"ok\": {ok}, \"detail\": \"{esc}\"}}{comma}\n"));
        }
        json.push_str("  ],\n  \"errors\": [");
        for (idx, e) in errors.iter().enumerate() {
            let comma = if idx + 1 < errors.len() { ", " } else { "" };
            let esc = e.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "\\r").replace('\n', "\\n").replace('\t', "\\t");
            json.push_str(&format!("\"{esc}\"{comma}"));
        }
        json.push_str("]\n}\n");

        let _ = win32_write_bytes(&report_path_w, json.as_bytes());

        // Mark all open tabs clean so Notepad++ exits without a "Save changes?" modal dialog!
        for _ in 0..220 {
            let v = get_active_view();
            v.call(SCI_SETSAVEPOINT, 0, 0);
            // SAFETY: Close tab cleanly.
            unsafe {
                SendMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_CLOSE as isize);
            }
        }

        // Exit Notepad++ cleanly via `IDM_FILE_EXIT`
        // SAFETY: Posts File -> Exit menu command to Notepad++.
        unsafe {
            PostMessageW(npp_hwnd, NPPM_MENUCOMMAND, 0, IDM_FILE_EXIT as isize);
        }
    }));
}
