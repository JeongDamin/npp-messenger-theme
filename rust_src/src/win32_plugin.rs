//! Notepad++ Unicode Plugin C ABI (`PluginInterface.h`) & Direct Scintilla 5 Win32 Host Bridge.
//!
//! Enforces:
//! - Exact x64 & x86 `#[repr(C)]` ABI layout verified at compile time against `PluginInterface.h`.
//! - Zero external runtime dependencies (pure `KERNEL32.dll` + `USER32.dll` + OS CRT; zero `bcryptprimitives.dll`,
//!   zero VC++ Redistributable, and zero MinGW DLLs so Windows 8/8.1/10/11, VDI, and Wine 8.0+ load cleanly).
//! - `std::panic::catch_unwind` at every `extern "C"` / `extern "system"` FFI entry point.
//! - Zero-panic re-entrancy via `thread_local!` `IN_DISPATCH` + `DEFERRED_QUEUE`.
//! - Borrow-safe `SCI_GETRANGEPOINTER` (`with_range`) via `SciFnDirect` (`extern "system"` / `__stdcall` on x86).
//! - Pre-registered default `ShortcutKey`s (`왼쪽 Ctrl + Alt + 1 ~ 6`) + live `MessengerTheme.ini` hot-reload.

use core::ffi::c_int;

pub const MENU_ITEM_SIZE: usize = 64;
pub const NUM_PLUGIN_FUNCS: usize = 11;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NppData {
    pub npp_handle: isize,
    pub scintilla_main_handle: isize,
    pub scintilla_second_handle: isize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ShortcutKey {
    pub is_ctrl: bool,
    pub is_alt: bool,
    pub is_shift: bool,
    pub key: u8,
}

pub type PFuncPluginCmd = Option<extern "C" fn()>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FuncItem {
    pub item_name: [u16; MENU_ITEM_SIZE],
    pub p_func: PFuncPluginCmd,
    pub cmd_id: c_int,
    pub init2_check: bool,
    pub p_sh_key: *mut ShortcutKey,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SciNotifyHeader {
    pub hwnd_from: isize,
    pub id_from: usize,
    pub code: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SCNotification {
    pub nmhdr: SciNotifyHeader,
    pub position: isize,
    pub ch: c_int,
    pub modifiers: c_int,
    pub modification_type: c_int,
    pub text: *const u8,
    pub length: isize,
    pub lines_added: isize,
    pub message: c_int,
    pub w_param: usize,
    pub l_param: isize,
    pub line: isize,
    pub fold_level_now: c_int,
    pub fold_level_prev: c_int,
    pub margin: c_int,
    pub list_type: c_int,
    pub x: c_int,
    pub y: c_int,
    pub token: c_int,
    pub annotation_lines_added: isize,
    pub updated: c_int,
    pub list_completion_method: c_int,
    pub character_source: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CommunicationInfo {
    pub internal_msg: i32,
    pub src_module_name: *const u16,
    pub info: *mut core::ffi::c_void,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(core::mem::size_of::<NppData>() == 24);
    assert!(core::mem::size_of::<ShortcutKey>() == 4);
    assert!(core::mem::size_of::<FuncItem>() == 152);
    assert!(core::mem::size_of::<SciNotifyHeader>() == 24);
    assert!(core::mem::size_of::<SCNotification>() == 160);
    assert!(core::mem::size_of::<CommunicationInfo>() == 24);
};

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(core::mem::size_of::<NppData>() == 12);
    assert!(core::mem::size_of::<ShortcutKey>() == 4);
    assert!(core::mem::size_of::<FuncItem>() == 144);
    assert!(core::mem::size_of::<SciNotifyHeader>() == 12);
    assert!(core::mem::size_of::<SCNotification>() == 100);
    assert!(core::mem::size_of::<CommunicationInfo>() == 12);
};

pub fn encode_utf16_fixed<const N: usize>(s: &str) -> [u16; N] {
    let mut arr = [0u16; N];
    for (idx, u) in s.encode_utf16().take(N.saturating_sub(1)).enumerate() {
        arr[idx] = u;
    }
    arr
}

/// Computes the immutable root/share prefix length in UTF-16 code units that `win32_create_dir_all`
/// must skip before creating intermediate subdirectories (`C:\`, `\\?\C:\`, `\\server\share\`, `\\?\UNC\server\share\`).
pub fn win32_dir_root_skip_len(dir_w: &[u16]) -> usize {
    let is_sep = |u: u16| u == (b'\\' as u16) || u == (b'/' as u16);
    let n = dir_w.len();
    if n >= 2 && dir_w[1] == (b':' as u16) {
        return if n >= 3 && is_sep(dir_w[2]) { 3 } else { 2 };
    }
    if n >= 2 && is_sep(dir_w[0]) && is_sep(dir_w[1]) {
        // Extended-length prefix `\\?\...`
        if n >= 4 && dir_w[2] == (b'?' as u16) && is_sep(dir_w[3]) {
            // `\\?\UNC\server\share\...`
            if n >= 8
                && matches!(dir_w[4], 85 | 117) // 'U' | 'u'
                && matches!(dir_w[5], 78 | 110) // 'N' | 'n'
                && matches!(dir_w[6], 67 | 99)  // 'C' | 'c'
                && is_sep(dir_w[7])
            {
                let mut p = 8;
                while p < n && !is_sep(dir_w[p]) {
                    p += 1;
                }
                while p < n && is_sep(dir_w[p]) {
                    p += 1;
                }
                while p < n && !is_sep(dir_w[p]) {
                    p += 1;
                }
                if p < n && is_sep(dir_w[p]) {
                    p += 1;
                }
                return p;
            }
            // `\\?\C:\...`
            if n >= 6 && dir_w[5] == (b':' as u16) {
                return if n >= 7 && is_sep(dir_w[6]) { 7 } else { 6 };
            }
        }
        // Standard UNC share `\\server\share\...`
        let mut p = 2;
        while p < n && is_sep(dir_w[p]) {
            p += 1;
        }
        while p < n && !is_sep(dir_w[p]) {
            p += 1;
        }
        while p < n && is_sep(dir_w[p]) {
            p += 1;
        }
        while p < n && !is_sep(dir_w[p]) {
            p += 1;
        }
        if p < n && is_sep(dir_w[p]) {
            p += 1;
        }
        return p;
    }
    if n >= 1 && is_sep(dir_w[0]) {
        return 1;
    }
    0
}

#[cfg(windows)]
pub mod imp {
    use super::*;
    use crate::constants::*;
    use crate::controller::{MessengerController, ModEditEvent, ViewCacheKey};
    use crate::editor::EditorOps;
    use crate::shortcuts::ShortcutAction;
    use crate::wcag::{colorref_to_rgb, ensure_wcag_contrast, is_dark_background, rgb_to_colorref};
    use core::ffi::c_void;
    use std::cell::{Cell, RefCell, UnsafeCell};
    use std::collections::VecDeque;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    pub type SciFnDirect = extern "system" fn(ptr: isize, msg: u32, w_param: usize, l_param: isize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        pub fn SendMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        pub fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        pub fn SetTimer(
            hwnd: isize,
            id_event: usize,
            elapse_ms: u32,
            timer_func: Option<extern "system" fn(isize, u32, usize, u32)>,
        ) -> usize;
        pub fn KillTimer(hwnd: isize, id_event: usize) -> i32;
        pub fn OpenClipboard(h_wnd_new_owner: isize) -> i32;
        pub fn EmptyClipboard() -> i32;
        pub fn SetClipboardData(u_format: u32, h_mem: isize) -> isize;
        pub fn CloseClipboard() -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetACP() -> u32;
        pub fn QueryPerformanceCounter(lp_performance_count: *mut i64) -> i32;
        pub fn QueryPerformanceFrequency(lp_frequency: *mut i64) -> i32;
        pub fn GetEnvironmentVariableW(lp_name: *const u16, lp_buffer: *mut u16, n_size: u32) -> u32;
        pub fn GetFileAttributesW(lp_file_name: *const u16) -> u32;
        pub fn SetFileAttributesW(lp_file_name: *const u16, dw_file_attributes: u32) -> i32;
        pub fn CreateDirectoryW(lp_path_name: *const u16, lp_security_attributes: *const c_void) -> i32;
        pub fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *const c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: isize,
        ) -> isize;
        pub fn GetFileSizeEx(h_file: isize, lp_file_size: *mut i64) -> i32;
        pub fn ReadFile(
            h_file: isize,
            lp_buffer: *mut u8,
            n_number_of_bytes_to_read: u32,
            lp_number_of_bytes_read: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
        pub fn WriteFile(
            h_file: isize,
            lp_buffer: *const u8,
            n_number_of_bytes_to_write: u32,
            lp_number_of_bytes_written: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
        pub fn CloseHandle(h_object: isize) -> i32;
        pub fn MoveFileExW(lp_existing_file_name: *const u16, lp_new_file_name: *const u16, dw_flags: u32) -> i32;
        pub fn DeleteFileW(lp_file_name: *const u16) -> i32;
        pub fn CompareStringOrdinal(
            lp_string1: *const u16,
            cch_count1: i32,
            lp_string2: *const u16,
            cch_count2: i32,
            b_ignore_case: i32,
        ) -> i32;
        pub fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> isize;
        pub fn GlobalLock(h_mem: isize) -> *mut u16;
        pub fn GlobalUnlock(h_mem: isize) -> i32;
        pub fn GlobalFree(h_mem: isize) -> isize;
        pub fn MultiByteToWideChar(
            code_page: u32,
            dw_flags: u32,
            lp_multi_byte_str: *const u8,
            cb_multi_byte: i32,
            lp_wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
        pub fn Sleep(dw_milliseconds: u32);
    }

    const INVALID_HANDLE_VALUE: isize = -1;
    const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const CREATE_ALWAYS: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;

    struct HandleGuard(isize);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if self.0 != 0 && self.0 != INVALID_HANDLE_VALUE {
                // SAFETY: Valid Win32 kernel handle owned exclusively by `HandleGuard`.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    #[inline]
    fn to_nul_wide(w: &[u16]) -> Vec<u16> {
        let mut z = Vec::with_capacity(w.len() + 1);
        z.extend_from_slice(w);
        z.push(0);
        z
    }

    pub fn win32_getenv_wide(name: &str) -> Option<Vec<u16>> {
        let mut name_z: Vec<u16> = name.encode_utf16().collect();
        name_z.push(0);
        // SAFETY: Two-step `GetEnvironmentVariableW` size query + copy into owned buffer.
        unsafe {
            let needed = GetEnvironmentVariableW(name_z.as_ptr(), core::ptr::null_mut(), 0);
            if needed == 0 || needed > 32_768 {
                return None;
            }
            let mut buf = vec![0u16; (needed as usize) + 1];
            let got = GetEnvironmentVariableW(name_z.as_ptr(), buf.as_mut_ptr(), buf.len() as u32);
            if got == 0 || (got as usize) >= buf.len() {
                return None;
            }
            buf.truncate(got as usize);
            Some(buf)
        }
    }

    pub fn win32_path_exists(path_w: &[u16]) -> bool {
        if path_w.is_empty() {
            return false;
        }
        let z = to_nul_wide(path_w);
        // SAFETY: NUL-terminated UTF-16 path passed to `GetFileAttributesW`.
        unsafe { GetFileAttributesW(z.as_ptr()) != INVALID_FILE_ATTRIBUTES }
    }

    pub fn win32_create_dir_all(dir_w: &[u16]) {
        if dir_w.is_empty() {
            return;
        }
        let skip = win32_dir_root_skip_len(dir_w);
        for i in skip..dir_w.len() {
            let ch = dir_w[i];
            if ch == (b'\\' as u16) || ch == (b'/' as u16) {
                let prefix = &dir_w[..i];
                if !prefix.is_empty() && !win32_path_exists(prefix) {
                    let z = to_nul_wide(prefix);
                    // SAFETY: NUL-terminated UTF-16 directory prefix after drive/UNC share root.
                    unsafe {
                        CreateDirectoryW(z.as_ptr(), core::ptr::null());
                    }
                }
            }
        }
        if dir_w.len() > skip && !win32_path_exists(dir_w) {
            let z = to_nul_wide(dir_w);
            // SAFETY: NUL-terminated UTF-16 target directory path.
            unsafe {
                CreateDirectoryW(z.as_ptr(), core::ptr::null());
            }
        }
    }

    pub fn win32_join_filename(dir_w: &[u16], filename: &str) -> Vec<u16> {
        let mut out = Vec::with_capacity(dir_w.len() + 1 + filename.len());
        out.extend_from_slice(dir_w);
        if let Some(&last) = out.last() {
            if last != (b'\\' as u16) && last != (b'/' as u16) {
                out.push(b'\\' as u16);
            }
        }
        out.extend(filename.encode_utf16());
        out
    }

    pub fn win32_read_bytes(path_w: &[u16], max_bytes: usize) -> Option<Vec<u8>> {
        if path_w.is_empty() {
            return None;
        }
        let z = to_nul_wide(path_w);
        // SAFETY: Opens existing file read-only with shared read/write access; RAII closes handle.
        unsafe {
            let h = CreateFileW(
                z.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                core::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                0,
            );
            if h == INVALID_HANDLE_VALUE || h == 0 {
                return None;
            }
            let _guard = HandleGuard(h);
            let mut fsize: i64 = 0;
            if GetFileSizeEx(h, &mut fsize) == 0 || fsize < 0 || (fsize as u64) > (max_bytes as u64) {
                return None;
            }
            let total = fsize as usize;
            let mut buf = vec![0u8; total];
            let mut offset = 0usize;
            while offset < total {
                let chunk = (total - offset).min(1_048_576) as u32;
                let mut got: u32 = 0;
                let ok = ReadFile(
                    h,
                    buf[offset..].as_mut_ptr(),
                    chunk,
                    &mut got,
                    core::ptr::null_mut(),
                );
                if ok == 0 {
                    return None;
                }
                if got == 0 {
                    buf.truncate(offset);
                    break;
                }
                offset += got as usize;
            }
            Some(buf)
        }
    }

    pub fn win32_write_bytes(path_w: &[u16], data: &[u8]) -> bool {
        if path_w.is_empty() {
            return false;
        }
        let z = to_nul_wide(path_w);
        // SAFETY: Creates/truncates target file via `CreateFileW` and writes all bytes via `WriteFile`.
        unsafe {
            let h = CreateFileW(
                z.as_ptr(),
                GENERIC_WRITE,
                0,
                core::ptr::null(),
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                0,
            );
            if h == INVALID_HANDLE_VALUE || h == 0 {
                return false;
            }
            let _guard = HandleGuard(h);
            let mut offset = 0usize;
            while offset < data.len() {
                let chunk = (data.len() - offset).min(1_048_576) as u32;
                let mut written: u32 = 0;
                let ok = WriteFile(
                    h,
                    data[offset..].as_ptr(),
                    chunk,
                    &mut written,
                    core::ptr::null_mut(),
                );
                if ok == 0 || written == 0 {
                    return false;
                }
                offset += written as usize;
            }
            true
        }
    }

    pub(crate) fn write_atomic_utf8(path_w: &[u16], content: &str) -> bool {
        let mut tmp_w = Vec::with_capacity(path_w.len() + 4);
        tmp_w.extend_from_slice(path_w);
        tmp_w.extend(".tmp".encode_utf16());
        if !win32_write_bytes(&tmp_w, content.as_bytes()) {
            return win32_write_bytes(path_w, content.as_bytes());
        }
        let tmp_z = to_nul_wide(&tmp_w);
        let dst_z = to_nul_wide(path_w);
        // SAFETY: Atomically replaces destination file with written temp file.
        let moved = unsafe {
            MoveFileExW(
                tmp_z.as_ptr(),
                dst_z.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if moved != 0 {
            true
        } else {
            // SAFETY: Cleanup temporary file on fallback direct overwrite.
            unsafe {
                DeleteFileW(tmp_z.as_ptr());
            }
            win32_write_bytes(path_w, content.as_bytes())
        }
    }

    pub(crate) fn read_text_utf8_or_utf16(path_w: &[u16]) -> Option<String> {
        let bytes = win32_read_bytes(path_w, 1_048_576)?;
        if bytes.starts_with(&[0xFF, 0xFE]) {
            let u16s: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u16s).ok()
        } else if bytes.starts_with(&[0xFE, 0xFF]) {
            let u16s: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u16s).ok()
        } else {
            let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            Some(String::from_utf8_lossy(body).into_owned())
        }
    }

    pub fn utf16_paths_equal_ci(a: &[u16], b: &[u16]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let norm_sep = |s: &[u16]| -> Vec<u16> {
            s.iter()
                .map(|&u| if u == (b'/' as u16) { b'\\' as u16 } else { u })
                .collect()
        };
        let na = norm_sep(a);
        let nb = norm_sep(b);
        const CSTR_EQUAL: i32 = 2;
        // SAFETY: `na` and `nb` are valid UTF-16 slices with explicit code-unit lengths; `CompareStringOrdinal`
        // performs authentic Windows NTFS ordinal case-insensitive comparison across all Unicode scripts.
        unsafe {
            CompareStringOrdinal(na.as_ptr(), na.len() as i32, nb.as_ptr(), nb.len() as i32, 1) == CSTR_EQUAL
        }
    }

    const GMEM_MOVEABLE: u32 = 0x0002;
    const CF_UNICODETEXT: u32 = 13;

    struct GlobalMemGuard(isize);
    impl Drop for GlobalMemGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: Owned HGLOBAL handle whose ownership was not transferred to SetClipboardData.
                unsafe {
                    GlobalFree(self.0);
                }
            }
        }
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with a successful OpenClipboard call on the current thread.
            unsafe {
                CloseClipboard();
            }
        }
    }

    /// Writes `bytes` (encoded in `eff_cp`) directly into a Win32 `CF_UNICODETEXT` global memory block
    /// without intermediate `Vec<u16>` buffering, retrying `OpenClipboard` up to 6 times (`Sleep(2)`)
    /// when another desktop/VDI clipboard watcher briefly holds the lock.
    pub fn win32_copy_bytes_to_clipboard(owner_hwnd: isize, bytes: &[u8], eff_cp: u32) -> bool {
        if bytes.is_empty() || bytes.len() > (i32::MAX as usize) {
            return false;
        }
        // SAFETY: Two-step MultiByteToWideChar into locked GMEM_MOVEABLE HGLOBAL + RAII-guarded SetClipboardData.
        unsafe {
            let wlen = MultiByteToWideChar(
                eff_cp,
                0,
                bytes.as_ptr(),
                bytes.len() as i32,
                core::ptr::null_mut(),
                0,
            );
            if wlen <= 0 {
                return false;
            }
            let Some(alloc_units) = (wlen as usize).checked_add(1) else {
                return false;
            };
            let Some(alloc_bytes) = alloc_units.checked_mul(2) else {
                return false;
            };
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, alloc_bytes);
            if h_mem == 0 {
                return false;
            }
            let mut mem_guard = GlobalMemGuard(h_mem);
            let dst_ptr = GlobalLock(h_mem);
            if dst_ptr.is_null() {
                return false;
            }
            let written = MultiByteToWideChar(
                eff_cp,
                0,
                bytes.as_ptr(),
                bytes.len() as i32,
                dst_ptr,
                wlen,
            );
            if written > 0 && (written as usize) <= (wlen as usize) {
                *dst_ptr.add(written as usize) = 0;
            }
            GlobalUnlock(h_mem);
            if written <= 0 {
                return false;
            }

            let mut opened = false;
            for attempt in 0..6u32 {
                let try_hwnd = if attempt < 5 { owner_hwnd } else { 0 };
                if OpenClipboard(try_hwnd) != 0 {
                    opened = true;
                    break;
                }
                if attempt < 5 {
                    Sleep(2);
                }
            }
            if !opened {
                return false;
            }
            let _clip_guard = ClipboardGuard;
            if EmptyClipboard() == 0 {
                return false;
            }
            if SetClipboardData(CF_UNICODETEXT, h_mem) == 0 {
                return false;
            }
            // Ownership transferred to the Windows clipboard; disarm GlobalFree!
            mem_guard.0 = 0;
            true
        }
    }

    pub const WM_COMMAND: u32 = 0x0111;
    pub const NPPM_SETCURRENTLANGTYPE: u32 = NPPMSG + 6;
    pub const NPPM_GETBUFFERLANGTYPE: u32 = NPPMSG + 64;

    struct SyncPluginTable {
        name_utf16: UnsafeCell<[u16; 48]>,
        shortcuts: UnsafeCell<[ShortcutKey; 6]>,
        funcs: UnsafeCell<[FuncItem; NUM_PLUGIN_FUNCS]>,
        initialized: Cell<bool>,
    }

    // SAFETY: Notepad++ loads and invokes plugin menu table setup exclusively on the main Win32 UI thread.
    unsafe impl Sync for SyncPluginTable {}

    static PLUGIN_TABLE: SyncPluginTable = SyncPluginTable {
        name_utf16: UnsafeCell::new([0u16; 48]),
        shortcuts: UnsafeCell::new([
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'1' },
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'2' },
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'3' },
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'4' },
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'5' },
            ShortcutKey { is_ctrl: true, is_alt: true, is_shift: false, key: b'6' },
        ]),
        funcs: UnsafeCell::new([
            FuncItem {
                item_name: [0u16; MENU_ITEM_SIZE],
                p_func: None,
                cmd_id: 0,
                init2_check: false,
                p_sh_key: core::ptr::null_mut(),
            };
            NUM_PLUGIN_FUNCS
        ]),
        initialized: Cell::new(false),
    };

    pub const MENU_IDX_ENABLE_TOGGLE: usize = 7;
    pub const MENU_IDX_REVEAL_CYCLE: usize = 8;
    pub const MENU_IDX_WARN_TOGGLE: usize = 9;
    pub const MENU_IDX_OPEN_CONFIG: usize = 10;

    fn ensure_plugin_table_init() {
        if PLUGIN_TABLE.initialized.get() {
            return;
        }
        // SAFETY: Runs on Notepad++ main UI thread before returning pointers to Notepad++.
        unsafe {
            *PLUGIN_TABLE.name_utf16.get() = encode_utf16_fixed("사내메신저 테마 (MessengerTheme)");
            let sh_ptr = (*PLUGIN_TABLE.shortcuts.get()).as_mut_ptr();
            let funcs = &mut *PLUGIN_TABLE.funcs.get();

            let specs: [(&str, PFuncPluginCmd, bool, Option<usize>); NUM_PLUGIN_FUNCS] = [
                ("(( 내용 )) 파란색 강조 토글", Some(cmd_wrap_blue), false, Some(0)),
                ("[[ 내용 ]] 빨간색 강조 토글", Some(cmd_wrap_red), false, Some(1)),
                ("((( 내용 ))) 큰 파랑+밑줄 토글", Some(cmd_wrap_blue_large), false, Some(2)),
                ("[[[ 내용 ]]] 큰 빨강+밑줄 토글", Some(cmd_wrap_red_large), false, Some(3)),
                ("**내용** 굵은 볼드체 토글", Some(cmd_wrap_bold), false, Some(4)),
                ("기호 제외 순수 텍스트 복사", Some(cmd_copy_plain), false, Some(5)),
                ("---", None, false, None),
                ("실시간 강조 테마 활성화 (켜기/끄기)", Some(cmd_toggle_enabled), true, None),
                ("기호 표시 모드 전환 (스마트/항상숨김/현재줄)", Some(cmd_cycle_reveal), false, None),
                ("공백 누락 오타 점선 힌트 켜기/끄기", Some(cmd_toggle_warn), true, None),
                ("설정 파일 열기 (MessengerTheme.ini)", Some(cmd_open_config), false, None),
            ];

            for (i, (title, p_fn, chk, sh_idx)) in specs.into_iter().enumerate() {
                funcs[i] = FuncItem {
                    item_name: encode_utf16_fixed(title),
                    p_func: p_fn,
                    cmd_id: 0,
                    init2_check: chk,
                    p_sh_key: match sh_idx {
                        Some(k) => sh_ptr.add(k),
                        None => core::ptr::null_mut(),
                    },
                };
            }
        }
        PLUGIN_TABLE.initialized.set(true);
    }

    pub fn get_menu_cmd_id(idx: usize) -> Option<i32> {
        if idx >= NUM_PLUGIN_FUNCS {
            return None;
        }
        // SAFETY: Written by Notepad++ during startup before any commands/notifications run.
        let id = unsafe { (*PLUGIN_TABLE.funcs.get())[idx].cmd_id };
        if id != 0 { Some(id) } else { None }
    }

    #[derive(Clone, Copy)]
    pub struct SciDirectView {
        pub npp_hwnd: isize,
        pub sci_hwnd: isize,
        pub fn_ptr: Option<SciFnDirect>,
        pub direct_ptr: isize,
        pub sys_acp: u32,
        pub suppress_status_bar: bool,
    }

    impl SciDirectView {
        pub fn from_hwnd(npp_hwnd: isize, sci_hwnd: isize, sys_acp: u32) -> Self {
            if sci_hwnd == 0 {
                return Self {
                    npp_hwnd,
                    sci_hwnd: 0,
                    fn_ptr: None,
                    direct_ptr: 0,
                    sys_acp,
                    suppress_status_bar: false,
                };
            }
            // SAFETY: Standard Scintilla direct function & pointer handshake via Win32 SendMessageW.
            let (raw_fn, d_ptr) = unsafe {
                let f = SendMessageW(sci_hwnd, SCI_GETDIRECTFUNCTION, 0, 0);
                let p = SendMessageW(sci_hwnd, SCI_GETDIRECTPOINTER, 0, 0);
                (f, p)
            };
            let fn_ptr = if raw_fn != 0 && d_ptr != 0 {
                // SAFETY: `SCI_GETDIRECTFUNCTION` returns `SciFnDirect` (`extern "system"` / `__stdcall` on x86).
                Some(unsafe { core::mem::transmute::<isize, SciFnDirect>(raw_fn) })
            } else {
                None
            };
            Self {
                npp_hwnd,
                sci_hwnd,
                fn_ptr,
                direct_ptr: d_ptr,
                sys_acp,
                suppress_status_bar: false,
            }
        }

        #[inline]
        pub fn call(&self, msg: u32, w_param: usize, l_param: isize) -> isize {
            if let Some(f) = self.fn_ptr {
                f(self.direct_ptr, msg, w_param, l_param)
            } else if self.sci_hwnd != 0 {
                // SAFETY: Fallback Win32 SendMessageW to Scintilla HWND.
                unsafe { SendMessageW(self.sci_hwnd, msg, w_param, l_param) }
            } else {
                0
            }
        }

        fn detect_base_font_and_size(&self) -> (Vec<u8>, i32) {
            let mut font_buf = Vec::new();
            for st in [32usize, 0usize] {
                let flen = self.call(SCI_STYLEGETFONT, st, 0);
                if flen > 0 && flen < 256 {
                    let mut tmp = vec![0u8; (flen as usize) + 2];
                    self.call(SCI_STYLEGETFONT, st, tmp.as_mut_ptr() as isize);
                    if let Some(nul) = tmp.iter().position(|&b| b == 0) {
                        tmp.truncate(nul);
                    }
                    if !tmp.is_empty() {
                        tmp.push(0); // NUL-terminated for SCI_STYLESETFONT
                        font_buf = tmp;
                        break;
                    }
                }
            }
            if font_buf.is_empty() {
                font_buf = b"Malgun Gothic\0".to_vec();
            }
            // Prefer hundredths-of-a-point fractional font size (`SCI_STYLEGETSIZEFRACTIONAL`)
            // so fractional fonts (e.g. 10.5pt = 1050) and high-DPI scaling match default text exactly!
            let mut base_sz_frac = self.call(SCI_STYLEGETSIZEFRACTIONAL, 32, 0) as i32;
            if base_sz_frac <= 0 {
                base_sz_frac = self.call(SCI_STYLEGETSIZEFRACTIONAL, 0, 0) as i32;
            }
            if base_sz_frac <= 0 {
                let mut base_sz = self.call(SCI_STYLEGETSIZE, 32, 0) as i32;
                if base_sz <= 0 {
                    base_sz = self.call(SCI_STYLEGETSIZE, 0, 0) as i32;
                }
                base_sz_frac = if base_sz > 0 { base_sz * 100 } else { 1000 };
            }
            (font_buf, base_sz_frac.clamp(100, 20_000))
        }
    }

    impl EditorOps for SciDirectView {
        #[inline]
        fn doc_len(&self) -> usize {
            self.call(SCI_GETLENGTH, 0, 0).max(0) as usize
        }

        #[inline]
        fn codepage(&self) -> u32 {
            self.call(SCI_GETCODEPAGE, 0, 0).max(0) as u32
        }

        #[inline]
        fn system_acp(&self) -> u32 {
            self.sys_acp
        }

        #[inline]
        fn doc_pointer(&self) -> usize {
            self.call(SCI_GETDOCPOINTER, 0, 0) as usize
        }

        #[inline]
        fn with_range<R>(&mut self, start: usize, end: usize, f: impl FnOnce(&[u8]) -> R) -> R {
            let n = self.doc_len();
            let s = start.min(n);
            let e = end.clamp(s, n);
            let len = e - s;
            if len == 0 || len > (isize::MAX as usize) {
                return f(&[]);
            }
            let ptr = self.call(SCI_GETRANGEPOINTER, s, len as isize) as *const u8;
            if ptr.is_null() {
                return f(&[]);
            }
            // SAFETY: `SCI_GETRANGEPOINTER` closes any gap inside `[s..s+len)` and returns a valid pointer
            // for `len` bytes. Closure `f(&[u8])` borrows `&mut self`, preventing mutating Scintilla calls while alive!
            let slice = unsafe { core::slice::from_raw_parts(ptr, len) };
            f(slice)
        }

        #[inline]
        fn current_pos(&self) -> usize {
            self.call(SCI_GETCURRENTPOS, 0, 0).max(0) as usize
        }

        #[inline]
        fn selection_bounds(&self) -> (usize, usize, usize) {
            let n = self.doc_len();
            let caret = (self.call(SCI_GETCURRENTPOS, 0, 0).max(0) as usize).min(n);
            let sel_s = (self.call(SCI_GETSELECTIONSTART, 0, 0).max(0) as usize).min(n);
            let sel_e = (self.call(SCI_GETSELECTIONEND, 0, 0).max(0) as usize).clamp(sel_s, n);
            (caret, sel_s, sel_e)
        }

        #[inline]
        fn is_read_only(&self) -> bool {
            self.call(SCI_GETREADONLY, 0, 0) != 0
        }

        #[inline]
        fn selections_count(&self) -> usize {
            self.call(SCI_GETSELECTIONS, 0, 0).max(1) as usize
        }

        fn selection_ranges(&self) -> Vec<(usize, usize)> {
            let n = self.doc_len();
            let count = self.selections_count();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let s = (self.call(SCI_GETSELECTIONNSTART, i, 0).max(0) as usize).min(n);
                let e = (self.call(SCI_GETSELECTIONNEND, i, 0).max(0) as usize).clamp(s, n);
                out.push((s, e));
            }
            out
        }

        #[inline]
        fn eol_bytes(&self) -> &'static [u8] {
            match self.call(SCI_GETEOLMODE, 0, 0) {
                1 => b"\r",
                2 => b"\n",
                _ => b"\r\n",
            }
        }

        #[inline]
        fn line_count(&self) -> usize {
            self.call(SCI_GETLINECOUNT, 0, 0).max(1) as usize
        }

        #[inline]
        fn line_from_position(&self, pos: usize) -> usize {
            self.call(SCI_LINEFROMPOSITION, pos, 0).max(0) as usize
        }

        #[inline]
        fn position_from_line(&self, line: usize) -> usize {
            self.call(SCI_POSITIONFROMLINE, line, 0).max(0) as usize
        }

        #[inline]
        fn line_end_position(&self, line: usize) -> usize {
            self.call(SCI_GETLINEENDPOSITION, line, 0).max(0) as usize
        }

        #[inline]
        fn first_visible_doc_line(&self) -> usize {
            let vis = self.call(SCI_GETFIRSTVISIBLELINE, 0, 0).max(0) as usize;
            self.call(SCI_DOCLINEFROMVISIBLE, vis, 0).max(0) as usize
        }

        #[inline]
        fn visible_doc_line_span(&self) -> usize {
            let first_vis = self.call(SCI_GETFIRSTVISIBLELINE, 0, 0).max(0) as usize;
            let on_screen = self.call(SCI_LINESONSCREEN, 0, 0).max(1) as usize;
            let top_doc = self.call(SCI_DOCLINEFROMVISIBLE, first_vis, 0).max(0) as usize;
            let bot_doc = self.call(SCI_DOCLINEFROMVISIBLE, first_vis + on_screen, 0).max(0) as usize;
            bot_doc.saturating_sub(top_doc).max(on_screen)
        }

        #[inline]
        fn end_styled(&self) -> usize {
            self.call(SCI_GETENDSTYLED, 0, 0).max(0) as usize
        }

        #[inline]
        fn style_at(&self, pos: usize) -> u8 {
            (self.call(SCI_GETSTYLEAT, pos, 0) & 0xFF) as u8
        }

        #[inline]
        fn apply_styling_ex(&mut self, start: usize, styles: &[u8]) {
            if styles.is_empty() {
                return;
            }
            self.call(SCI_STARTSTYLING, start, 0);
            self.call(SCI_SETSTYLINGEX, styles.len(), styles.as_ptr() as isize);
        }

        #[inline]
        fn seal_end_styled(&mut self, doc_len: usize) {
            if self.end_styled() != doc_len {
                self.call(SCI_STARTSTYLING, doc_len, 0);
            }
        }

        #[inline]
        fn clear_document_style(&mut self) {
            let len = self.doc_len();
            self.call(SCI_CLEARDOCUMENTSTYLE, 0, 0);
            if len > 0 {
                let active_ind = ACTIVE_WARN_INDIC_ID.get();
                self.indicator_clear_range(active_ind, 0, len);
                if active_ind != INDIC_SPACE_WARN_DEFAULT {
                    self.indicator_clear_range(INDIC_SPACE_WARN_DEFAULT, 0, len);
                }
            }
        }

        #[inline]
        fn replace_target(&mut self, start: usize, end: usize, replacement: &[u8]) {
            self.call(SCI_SETTARGETSTART, start, 0);
            self.call(SCI_SETTARGETEND, end, 0);
            self.call(SCI_REPLACETARGET, replacement.len(), replacement.as_ptr() as isize);
        }

        #[inline]
        fn insert_text(&mut self, pos: usize, text: &[u8]) {
            self.replace_target(pos, pos, text);
        }

        #[inline]
        fn set_sel(&mut self, anchor: usize, caret: usize) {
            if anchor == caret {
                self.call(SCI_SETEMPTYSELECTION, caret, 0);
            } else {
                self.call(SCI_SETSEL, anchor, caret as isize);
            }
        }

        #[inline]
        fn begin_undo_action(&mut self) {
            self.call(SCI_BEGINUNDOACTION, 0, 0);
        }

        #[inline]
        fn end_undo_action(&mut self) {
            self.call(SCI_ENDUNDOACTION, 0, 0);
        }

        #[inline]
        fn copy_text(&mut self, bytes: &[u8]) {
            if bytes.is_empty() || bytes.len() > (isize::MAX as usize) {
                return;
            }
            if bytes.len() <= (i32::MAX as usize) && !bytes.contains(&0) {
                let eff_cp = crate::encoding::resolve_effective_codepage(self.codepage(), self.sys_acp);
                let owner = if self.sci_hwnd != 0 { self.sci_hwnd } else { self.npp_hwnd };
                if win32_copy_bytes_to_clipboard(owner, bytes, eff_cp) {
                    return;
                }
            }
            self.call(SCI_COPYTEXT, bytes.len(), bytes.as_ptr() as isize);
        }

        #[inline]
        fn brace_highlight(&mut self, pos1: isize, pos2: isize) {
            self.call(SCI_BRACEHIGHLIGHT, pos1 as usize, pos2);
        }

        #[inline]
        fn brace_bad_light(&mut self, pos: isize) {
            self.call(SCI_BRACEBADLIGHT, pos as usize, 0);
        }

        #[inline]
        fn brace_match(&self, pos: usize) -> isize {
            self.call(SCI_BRACEMATCH, pos, 0)
        }

        #[inline]
        fn indicator_clear_range(&mut self, indic_id: usize, start: usize, len: usize) {
            if len == 0 {
                return;
            }
            self.call(SCI_SETINDICATORCURRENT, indic_id, 0);
            self.call(SCI_INDICATORCLEARRANGE, start, len as isize);
        }

        #[inline]
        fn indicator_fill_range(&mut self, indic_id: usize, start: usize, len: usize) {
            if len == 0 {
                return;
            }
            self.call(SCI_SETINDICATORCURRENT, indic_id, 0);
            self.call(SCI_SETINDICATORVALUE, 1, 0);
            self.call(SCI_INDICATORFILLRANGE, start, len as isize);
        }

        #[inline]
        fn indicator_fill_ranges(&mut self, indic_id: usize, ranges: &[(usize, usize)]) {
            if ranges.is_empty() {
                return;
            }
            self.call(SCI_SETINDICATORCURRENT, indic_id, 0);
            self.call(SCI_SETINDICATORVALUE, 1, 0);
            for &(start, len) in ranges {
                if len > 0 {
                    self.call(SCI_INDICATORFILLRANGE, start, len as isize);
                }
            }
        }

        #[inline]
        fn indicator_value_at(&self, indic_id: usize, pos: usize) -> i32 {
            self.call(SCI_INDICATORVALUEAT, indic_id, pos as isize) as i32
        }

        fn theme_bg_fg(&self) -> ((u8, u8, u8), (u8, u8, u8)) {
            if let Some(cached) = CACHED_THEME_COLORS.get() {
                return cached;
            }
            let mut bg_cref = if self.npp_hwnd != 0 {
                // SAFETY: Valid Notepad++ main window message.
                let c = unsafe { SendMessageW(self.npp_hwnd, NPPM_GETEDITORDEFAULTBACKGROUNDCOLOR, 0, 0) };
                if c >= 0 { c } else { self.call(SCI_STYLEGETBACK, 32, 0) }
            } else {
                self.call(SCI_STYLEGETBACK, 32, 0)
            };
            let mut fg_cref = if self.npp_hwnd != 0 {
                // SAFETY: Valid Notepad++ main window message.
                let c = unsafe { SendMessageW(self.npp_hwnd, NPPM_GETEDITORDEFAULTFOREGROUNDCOLOR, 0, 0) };
                if c >= 0 { c } else { self.call(SCI_STYLEGETFORE, 32, 0) }
            } else {
                self.call(SCI_STYLEGETFORE, 32, 0)
            };
            if bg_cref == fg_cref {
                bg_cref = self.call(SCI_STYLEGETBACK, 32, 0);
                fg_cref = self.call(SCI_STYLEGETFORE, 32, 0);
            }
            let pair = (colorref_to_rgb(bg_cref), colorref_to_rgb(fg_cref));
            if self.npp_hwnd != 0 {
                CACHED_THEME_COLORS.set(Some(pair));
            }
            pair
        }

        fn configure_styles(&mut self, cfg: &PluginConfig, indic_id: usize) {
            let (bg, fg) = self.theme_bg_fg();
            let (font_cstr, base_size_frac) = self.detect_base_font_and_size();
            let is_dark = is_dark_background(bg);

            let blue = ensure_wcag_contrast(
                if is_dark { cfg.dark_blue_rgb } else { cfg.light_blue_rgb },
                bg,
                4.5,
            );
            let red = ensure_wcag_contrast(
                if is_dark { cfg.dark_red_rgb } else { cfg.light_red_rgb },
                bg,
                4.5,
            );
            let dim = ensure_wcag_contrast(
                if is_dark { cfg.dark_dim_rgb } else { cfg.light_dim_rgb },
                bg,
                4.5,
            );
            let warn = ensure_wcag_contrast(cfg.warn_amber_rgb, bg, 4.5);
            let large_size_frac = base_size_frac + cfg.large_font_delta.max(1) * 100;

            let bg_cr = rgb_to_colorref(bg);
            let fg_cr = rgb_to_colorref(fg);
            let blue_cr = rgb_to_colorref(blue);
            let red_cr = rgb_to_colorref(red);
            let dim_cr = rgb_to_colorref(dim);
            let warn_cr = rgb_to_colorref(warn);

            for st in ALL_CUSTOM_STYLES {
                let s = st as usize;
                self.call(SCI_STYLESETFONT, s, font_cstr.as_ptr() as isize);
                self.call(SCI_STYLESETBACK, s, bg_cr);
                self.call(SCI_STYLESETFORE, s, fg_cr);
                self.call(SCI_STYLESETSIZEFRACTIONAL, s, base_size_frac as isize);
                self.call(SCI_STYLESETBOLD, s, 0);
                self.call(SCI_STYLESETUNDERLINE, s, 0);
                self.call(SCI_STYLESETVISIBLE, s, 1);
            }
            for st in [STYLE_BLUE, STYLE_BLUE_LARGE_UL, STYLE_BLUE_BOLD, STYLE_BLUE_LARGE_UL_BOLD] {
                self.call(SCI_STYLESETFORE, st as usize, blue_cr);
            }
            for st in [STYLE_RED, STYLE_RED_LARGE_UL, STYLE_RED_BOLD, STYLE_RED_LARGE_UL_BOLD] {
                self.call(SCI_STYLESETFORE, st as usize, red_cr);
            }
            for st in [
                STYLE_BLUE_LARGE_UL,
                STYLE_RED_LARGE_UL,
                STYLE_BLUE_LARGE_UL_BOLD,
                STYLE_RED_LARGE_UL_BOLD,
                STYLE_LARGE_UL,
                STYLE_LARGE_UL_BOLD,
            ] {
                self.call(SCI_STYLESETSIZEFRACTIONAL, st as usize, large_size_frac as isize);
                self.call(SCI_STYLESETUNDERLINE, st as usize, 1);
            }
            for st in [
                STYLE_BOLD,
                STYLE_BLUE_BOLD,
                STYLE_RED_BOLD,
                STYLE_BLUE_LARGE_UL_BOLD,
                STYLE_RED_LARGE_UL_BOLD,
                STYLE_LARGE_UL_BOLD,
            ] {
                self.call(SCI_STYLESETBOLD, st as usize, 1);
            }
            self.call(SCI_STYLESETVISIBLE, STYLE_HIDDEN as usize, 0);
            self.call(SCI_STYLESETFORE, STYLE_DIM_MARKER as usize, dim_cr);
            self.call(SCI_STYLESETVISIBLE, STYLE_DIM_MARKER as usize, 1);

            if self.call(SCI_GETEXTRADESCENT, 0, 0) < 2 {
                self.call(SCI_SETEXTRADESCENT, 2, 0);
            }
            if self.call(SCI_GETEXTRAASCENT, 0, 0) < 1 {
                self.call(SCI_SETEXTRAASCENT, 1, 0);
            }

            if cfg.warn_missing_space {
                self.call(SCI_INDICSETSTYLE, indic_id, INDIC_DOTS);
                self.call(SCI_INDICSETFORE, indic_id, warn_cr);
                self.call(SCI_INDICSETALPHA, indic_id, 210);
            }
        }

        fn set_status_bar(&mut self, text: &str) {
            if self.suppress_status_bar || self.npp_hwnd == 0 {
                return;
            }
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            wide.push(0);
            // SAFETY: `NPPM_SETSTATUSBAR` copies the NUL-terminated UTF-16 buffer synchronously.
            unsafe {
                SendMessageW(self.npp_hwnd, NPPM_SETSTATUSBAR, STATUSBAR_DOC_TYPE, wide.as_ptr() as isize);
            }
            LAST_STATUS_BAR_SENT.with(|cell| {
                let mut s = cell.borrow_mut();
                s.clear();
                s.push_str(text);
            });
        }
    }

    #[derive(Clone, Copy)]
    enum DeferredEvent {
        ScnModified {
            hwnd_from: isize,
            pos: usize,
            old_len: usize,
            new_len: usize,
        },
        ScnSync {
            hwnd_from: isize,
            force: bool,
        },
        NppBufferActivated,
    }

    pub struct RuntimeHost {
        pub npp: NppData,
        pub views: [SciDirectView; 2],
        pub ctrl: MessengerController,
        pub config_path_w: Option<Vec<u16>>,
        pub cached_fname: RefCell<Option<(usize, String)>>,
        /// Tracks `(buffer_id, doc_ptr)` last observed in each split-view pane (`0` = main, `1` = second)
        /// across `ctrl.invalidate_all()` so Dark Mode / INI hot-reload / Toggle-Off updates BOTH panes immediately!
        pub slot_last_buf: [(usize, usize); 2],
        pub last_menu_checks: Cell<Option<(bool, bool)>>,
        pub allocated_indic_id: Option<usize>,
        pub ready: bool,
    }

    impl RuntimeHost {
        fn new() -> Self {
            let empty_view = SciDirectView {
                npp_hwnd: 0,
                sci_hwnd: 0,
                fn_ptr: None,
                direct_ptr: 0,
                sys_acp: 65001,
                suppress_status_bar: false,
            };
            Self {
                npp: NppData {
                    npp_handle: 0,
                    scintilla_main_handle: 0,
                    scintilla_second_handle: 0,
                },
                views: [empty_view, empty_view],
                ctrl: MessengerController::default(),
                config_path_w: None,
                cached_fname: RefCell::new(None),
                slot_last_buf: [(0, 0); 2],
                last_menu_checks: Cell::new(None),
                allocated_indic_id: None,
                ready: false,
            }
        }

        pub fn invalidate_fname_cache(&self) {
            *self.cached_fname.borrow_mut() = None;
        }

        pub fn init_handles(&mut self, data: NppData) {
            self.npp = data;
            // SAFETY: Kernel32 `GetACP` takes no arguments and is thread-safe.
            let sys_acp = unsafe { GetACP() };
            let acp = if sys_acp > 0 { sys_acp } else { 65001 };
            self.views[0] = SciDirectView::from_hwnd(data.npp_handle, data.scintilla_main_handle, acp);
            self.views[1] = SciDirectView::from_hwnd(data.npp_handle, data.scintilla_second_handle, acp);
        }

        pub fn active_view_slot(&self) -> u8 {
            if self.npp.npp_handle == 0 {
                return 0;
            }
            let mut which: i32 = 0;
            // SAFETY: `NPPM_GETCURRENTSCINTILLA` writes `0` or `1` to `&mut which`.
            unsafe {
                SendMessageW(
                    self.npp.npp_handle,
                    NPPM_GETCURRENTSCINTILLA,
                    0,
                    (&mut which as *mut i32) as isize,
                );
            }
            if which == 1 { 1 } else { 0 }
        }

        pub fn slot_from_hwnd(&self, hwnd: isize) -> Option<u8> {
            if hwnd != 0 && hwnd == self.npp.scintilla_main_handle {
                Some(0)
            } else if hwnd != 0 && hwnd == self.npp.scintilla_second_handle {
                Some(1)
            } else {
                None
            }
        }

        pub fn current_buffer_id(&self) -> usize {
            if self.npp.npp_handle == 0 {
                return 0;
            }
            // SAFETY: Valid Notepad++ query returning active BufferID.
            unsafe { SendMessageW(self.npp.npp_handle, NPPM_GETCURRENTBUFFERID, 0, 0) as usize }
        }

        /// Queries Notepad++ directly for the active `BufferID` in `slot` (`0 = MAIN_VIEW`, `1 = SUB_VIEW`)
        /// via `NPPM_GETCURRENTDOCINDEX` + `NPPM_GETBUFFERIDFROMPOS`, enabling non-cloned dual-pane sync!
        pub fn view_active_buffer_id(&self, slot: u8) -> Option<usize> {
            if self.npp.npp_handle == 0 {
                return None;
            }
            let iview = if slot == 1 { 1isize } else { 0isize };
            // SAFETY: `NPPM_GETCURRENTDOCINDEX(0, iView)` returns active tab index or `-1` if that pane is empty/closed.
            let doc_idx = unsafe { SendMessageW(self.npp.npp_handle, NPPM_GETCURRENTDOCINDEX, 0, iview) };
            if doc_idx < 0 {
                return None;
            }
            // SAFETY: `NPPM_GETBUFFERIDFROMPOS(docIndex, iView)` returns `BufferID` or `0`.
            let bid = unsafe {
                SendMessageW(self.npp.npp_handle, NPPM_GETBUFFERIDFROMPOS, doc_idx as usize, iview) as usize
            };
            if bid != 0 { Some(bid) } else { None }
        }

        /// Dynamically allocates a dedicated Scintilla indicator ID via `NPPM_ALLOCATEINDICATOR` (`2137`)
        /// on `NPPN_READY` so our space-typo hint never collides with other Notepad++ plugins.
        pub fn allocate_warning_indicator(&mut self) {
            if let Some(id) = self.allocated_indic_id {
                self.ctrl.warn_indic_id = id;
                ACTIVE_WARN_INDIC_ID.set(id);
                return;
            }
            if self.npp.npp_handle != 0 {
                // SAFETY: `NPPM_GETNPPVERSION(0, 0)` returns `HIWORD = major`, `LOWORD = minor` (safe since N++ v4.x).
                // Only invoke `NPPM_ALLOCATEINDICATOR` (`NPPMSG + 113`) on Notepad++ v8+ to stay 100% safe on v7.3.2+.
                let npp_ver = unsafe { SendMessageW(self.npp.npp_handle, NPPM_GETNPPVERSION, 0, 0) } as u32;
                let npp_major = (npp_ver >> 16) & 0xFFFF;
                if npp_major >= 8 {
                    let mut alloc_id: i32 = -1;
                    // SAFETY: Official Notepad++ `NPPM_ALLOCATEINDICATOR(1, &mut alloc_id)` protocol.
                    let ok = unsafe {
                        SendMessageW(
                            self.npp.npp_handle,
                            NPPM_ALLOCATEINDICATOR,
                            1,
                            (&mut alloc_id as *mut i32) as isize,
                        )
                    };
                    if ok != 0 && (0..=35).contains(&alloc_id) {
                        let id = alloc_id as usize;
                        self.allocated_indic_id = Some(id);
                        self.ctrl.warn_indic_id = id;
                        ACTIVE_WARN_INDIC_ID.set(id);
                        return;
                    }
                }
            }
            self.ctrl.warn_indic_id = INDIC_SPACE_WARN_DEFAULT;
            ACTIVE_WARN_INDIC_ID.set(INDIC_SPACE_WARN_DEFAULT);
        }

        pub fn current_lang_type(&self) -> i32 {
            if self.npp.npp_handle == 0 {
                return L_TEXT;
            }
            let mut lang: i32 = L_TEXT;
            // SAFETY: `NPPM_GETCURRENTLANGTYPE` writes `LangType` to `&mut lang`.
            unsafe {
                SendMessageW(
                    self.npp.npp_handle,
                    NPPM_GETCURRENTLANGTYPE,
                    0,
                    (&mut lang as *mut i32) as isize,
                );
            }
            lang
        }

        pub fn buffer_lang_type(&self, buf_id: usize) -> i32 {
            if self.npp.npp_handle == 0 || buf_id == 0 {
                return L_TEXT;
            }
            // SAFETY: `NPPM_GETBUFFERLANGTYPE` returns `LangType` for any valid `BufferID` (or `-1` on error).
            let ret = unsafe { SendMessageW(self.npp.npp_handle, NPPM_GETBUFFERLANGTYPE, buf_id, 0) as i32 };
            if ret >= 0 { ret } else { self.current_lang_type() }
        }

        pub fn full_path_wide_from_buffer_id(&self, buf_id: usize) -> Option<Vec<u16>> {
            if self.npp.npp_handle == 0 || buf_id == 0 {
                return None;
            }
            // SAFETY: Two-step `NPPM_GETFULLPATHFROMBUFFERID` UTF-16 length + copy protocol.
            unsafe {
                let len = SendMessageW(self.npp.npp_handle, NPPM_GETFULLPATHFROMBUFFERID, buf_id, 0);
                if len <= 0 || len > 32_768 {
                    return None;
                }
                let mut buf = vec![0u16; (len as usize) + 1];
                let copied = SendMessageW(
                    self.npp.npp_handle,
                    NPPM_GETFULLPATHFROMBUFFERID,
                    buf_id,
                    buf.as_mut_ptr() as isize,
                );
                if copied <= 0 {
                    return None;
                }
                let max_n = (copied as usize).min(buf.len());
                let end = buf[..max_n].iter().position(|&c| c == 0).unwrap_or(max_n);
                buf.truncate(end);
                Some(buf)
            }
        }

        pub fn query_plugins_config_dir_wide(&self) -> Option<Vec<u16>> {
            if self.npp.npp_handle == 0 {
                return None;
            }
            // SAFETY: Always pass a valid non-NULL UTF-16 buffer to `NPPM_GETPLUGINSCONFIGDIR`.
            // Legacy Notepad++ (e.g. v7.3.2) executes `lstrcpy((wchar_t*)lParam, ...)` without checking
            // `lParam != 0` when `wParam == 0`, which triggers a NULL-write Access Violation (`Unknown exception`)
            // if queried with `(0, 0)`. A 4096-unit buffer (with 32768-unit retry) works across v4.x..v8.x+.
            for &cap in &[4096usize, 32_768usize] {
                let mut buf = vec![0u16; cap];
                let ok = unsafe {
                    SendMessageW(
                        self.npp.npp_handle,
                        NPPM_GETPLUGINSCONFIGDIR,
                        buf.len(),
                        buf.as_mut_ptr() as isize,
                    )
                };
                if ok != 0 {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    if end > 0 {
                        buf.truncate(end);
                        return Some(buf);
                    }
                }
            }
            None
        }

        pub fn load_or_create_ini(&mut self) {
            let Some(cfg_dir_w) = self.query_plugins_config_dir_wide() else {
                return;
            };
            win32_create_dir_all(&cfg_dir_w);
            let ini_path_w = win32_join_filename(&cfg_dir_w, "MessengerTheme.ini");
            if win32_path_exists(&ini_path_w) {
                if let Some(txt) = read_text_utf8_or_utf16(&ini_path_w) {
                    self.ctrl.config = PluginConfig::from_ini_str(&txt);
                }
            } else {
                let _ = write_atomic_utf8(&ini_path_w, &self.ctrl.config.to_ini_string());
            }
            self.config_path_w = Some(ini_path_w);
            self.sync_menu_checks();
        }

        pub fn save_ini(&self) {
            if let Some(ref p) = self.config_path_w {
                let content = if win32_path_exists(p) {
                    if let Some(existing) = read_text_utf8_or_utf16(p) {
                        self.ctrl.config.update_ini_preserving_comments(&existing)
                    } else {
                        self.ctrl.config.to_ini_string()
                    }
                } else {
                    self.ctrl.config.to_ini_string()
                };
                let _ = write_atomic_utf8(p, &content);
            }
        }

        pub fn sync_menu_checks(&self) {
            if self.npp.npp_handle == 0 {
                return;
            }
            let cur = (self.ctrl.config.enabled, self.ctrl.config.warn_missing_space);
            if self.last_menu_checks.get() == Some(cur) {
                return;
            }
            self.last_menu_checks.set(Some(cur));
            if let Some(id_en) = get_menu_cmd_id(MENU_IDX_ENABLE_TOGGLE) {
                // SAFETY: Valid Notepad++ menu checkmark update.
                unsafe {
                    SendMessageW(
                        self.npp.npp_handle,
                        NPPM_SETMENUITEMCHECK,
                        id_en as usize,
                        isize::from(self.ctrl.config.enabled),
                    );
                }
            }
            if let Some(id_warn) = get_menu_cmd_id(MENU_IDX_WARN_TOGGLE) {
                // SAFETY: Valid Notepad++ menu checkmark update.
                unsafe {
                    SendMessageW(
                        self.npp.npp_handle,
                        NPPM_SETMENUITEMCHECK,
                        id_warn as usize,
                        isize::from(self.ctrl.config.warn_missing_space),
                    );
                }
            }
        }

        pub fn active_context(&self) -> (u8, ViewCacheKey, i32, String) {
            let slot = self.active_view_slot();
            let buf_id = self.current_buffer_id();
            let lang = self.current_lang_type();
            let fname_lower = {
                let cached = self.cached_fname.borrow();
                if let Some((cbid, ref s)) = *cached {
                    if cbid == buf_id && buf_id != 0 {
                        Some(s.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            .unwrap_or_else(|| {
                let s = self
                    .full_path_wide_from_buffer_id(buf_id)
                    .map(|w| String::from_utf16_lossy(&w).to_lowercase())
                    .unwrap_or_default();
                if buf_id != 0 {
                    *self.cached_fname.borrow_mut() = Some((buf_id, s.clone()));
                }
                s
            });
            (
                slot,
                ViewCacheKey {
                    buffer_id: buf_id,
                    view_slot: slot,
                },
                lang,
                fname_lower,
            )
        }

        pub fn resolve_key_for_slot(&self, slot: u8, doc_ptr: usize) -> ViewCacheKey {
            if slot == self.active_view_slot() {
                return ViewCacheKey {
                    buffer_id: self.current_buffer_id(),
                    view_slot: slot,
                };
            }
            if let Some(bid) = self.view_active_buffer_id(slot) {
                return ViewCacheKey {
                    buffer_id: bid,
                    view_slot: slot,
                };
            }
            if doc_ptr != 0 {
                if let Some((k, _)) = self.ctrl.find_cached_key_by_doc_ptr(slot, doc_ptr) {
                    return k;
                }
                let (saved_bid, saved_dptr) = self.slot_last_buf[slot as usize];
                if saved_bid != 0 && saved_dptr == doc_ptr {
                    return ViewCacheKey {
                        buffer_id: saved_bid,
                        view_slot: slot,
                    };
                }
            }
            ViewCacheKey {
                buffer_id: self.current_buffer_id(),
                view_slot: slot,
            }
        }

        pub fn sync_active(&mut self, force_full: bool) {
            if !self.ready {
                return;
            }
            let (slot, key, lang, fname_lower) = self.active_context();
            let mut view = self.views[slot as usize];
            let dptr = view.doc_pointer();
            if key.buffer_id != 0 && dptr != 0 {
                self.slot_last_buf[slot as usize] = (key.buffer_id, dptr);
            }
            self.ctrl.sync_view(&mut view, key, lang, &fname_lower, force_full);
        }

        pub fn sync_inactive_split_pane(&mut self, active_slot: u8, force_full: bool) {
            let other_slot = if active_slot == 0 { 1u8 } else { 0u8 };
            let mut view = self.views[other_slot as usize];
            if view.sci_hwnd == 0 {
                return;
            }
            let dptr = view.doc_pointer();
            if dptr == 0 {
                return;
            }
            let buf_id_opt = self
                .view_active_buffer_id(other_slot)
                .or_else(|| {
                    self.ctrl
                        .find_cached_key_by_doc_ptr(other_slot, dptr)
                        .map(|(k, _)| k.buffer_id)
                })
                .or_else(|| {
                    let (s_bid, s_dptr) = self.slot_last_buf[other_slot as usize];
                    if s_bid != 0 && s_dptr == dptr {
                        Some(s_bid)
                    } else {
                        let active_dptr = self.views[active_slot as usize].doc_pointer();
                        if active_dptr == dptr {
                            Some(self.current_buffer_id())
                        } else {
                            None
                        }
                    }
                });
            if let Some(bid) = buf_id_opt {
                if bid != 0 {
                    self.slot_last_buf[other_slot as usize] = (bid, dptr);
                    let lang = self.buffer_lang_type(bid);
                    let fname_lower = self
                        .full_path_wide_from_buffer_id(bid)
                        .map(|w| String::from_utf16_lossy(&w).to_lowercase())
                        .unwrap_or_default();
                    let key = ViewCacheKey {
                        buffer_id: bid,
                        view_slot: other_slot,
                    };
                    view.suppress_status_bar = true;
                    let saved_status = self.ctrl.status_cache_str().to_owned();
                    if !self.ctrl.config.enabled && MessengerController::is_target_plain_text_buffer(lang, &fname_lower) {
                        view.clear_document_style();
                    }
                    self.ctrl.sync_view(&mut view, key, lang, &fname_lower, force_full);
                    self.ctrl.restore_status_cache(saved_status);
                }
            }
        }

        pub fn sync_both_views(&mut self, force_full: bool) {
            if !self.ready {
                return;
            }
            let active_slot = self.active_view_slot();
            self.sync_active(force_full);
            self.sync_inactive_split_pane(active_slot, force_full);
        }

        pub fn sync_for_hwnd(&mut self, hwnd_from: isize, force_full: bool) {
            if !self.ready {
                return;
            }
            let active_slot = self.active_view_slot();
            let slot = self.slot_from_hwnd(hwnd_from).unwrap_or(active_slot);
            if slot != active_slot {
                self.sync_inactive_split_pane(active_slot, force_full);
                return;
            }
            self.sync_active(force_full);
        }
    }

    const MAX_DEFERRED_MOD_EVENTS: usize = 4096;

    thread_local! {
        static IN_DISPATCH: Cell<bool> = const { Cell::new(false) };
        static ACTIVE_WARN_INDIC_ID: Cell<usize> = const { Cell::new(INDIC_SPACE_WARN_DEFAULT) };
        static DEFERRED_MOD_OVERFLOW: Cell<bool> = const { Cell::new(false) };
        static CACHED_THEME_COLORS: Cell<Option<((u8, u8, u8), (u8, u8, u8))>> = const { Cell::new(None) };
        static DEFERRED_QUEUE: RefCell<VecDeque<DeferredEvent>> = RefCell::new(VecDeque::with_capacity(32));
        static LAST_STATUS_BAR_SENT: RefCell<String> = const { RefCell::new(String::new()) };
        pub static HOST: RefCell<RuntimeHost> = RefCell::new(RuntimeHost::new());
    }

    #[inline]
    pub fn active_warn_indic_id() -> usize {
        ACTIVE_WARN_INDIC_ID.get()
    }

    pub fn last_status_bar_sent_for_test() -> String {
        LAST_STATUS_BAR_SENT.with(|c| c.borrow().clone())
    }

    pub fn push_reentrant_scn_modified_for_test(hwnd_from: isize, pos: usize, old_len: usize, new_len: usize) {
        DEFERRED_QUEUE.with(|q| {
            let mut qb = q.borrow_mut();
            if qb.len() < MAX_DEFERRED_MOD_EVENTS {
                qb.push_back(DeferredEvent::ScnModified {
                    hwnd_from,
                    pos,
                    old_len,
                    new_len,
                });
            } else {
                DEFERRED_MOD_OVERFLOW.set(true);
            }
        });
    }

    fn drain_deferred_scn_modified_for_host(
        views: &[SciDirectView; 2],
        active_slot: u8,
        active_bid: usize,
        ctrl: &mut MessengerController,
    ) {
        let overflowed = DEFERRED_MOD_OVERFLOW.replace(false);
        DEFERRED_QUEUE.with(|q| {
            let mut qb = q.borrow_mut();
            let mut kept = VecDeque::with_capacity(qb.len().min(32));
            while let Some(ev) = qb.pop_front() {
                match ev {
                    DeferredEvent::ScnModified {
                        hwnd_from,
                        pos,
                        old_len,
                        new_len,
                    } => {
                        if !overflowed {
                            let slot = if hwnd_from != 0 && hwnd_from == views[1].sci_hwnd {
                                1
                            } else if hwnd_from != 0 && hwnd_from == views[0].sci_hwnd {
                                0
                            } else {
                                active_slot
                            };
                            let dptr = views[slot as usize].doc_pointer();
                            let key = if slot == active_slot {
                                ViewCacheKey {
                                    buffer_id: active_bid,
                                    view_slot: slot,
                                }
                            } else if let Some((k, _)) = ctrl.find_cached_key_by_doc_ptr(slot, dptr) {
                                k
                            } else {
                                ViewCacheKey {
                                    buffer_id: active_bid,
                                    view_slot: slot,
                                }
                            };
                            ctrl.on_scn_modified(key, dptr, ModEditEvent { pos, old_len, new_len });
                        }
                    }
                    other => kept.push_back(other),
                }
            }
            *qb = kept;
        });
        if overflowed {
            ctrl.invalidate_all();
        }
    }

    pub fn with_host_reentrant_safe(f: impl FnOnce(&mut RuntimeHost)) {
        if IN_DISPATCH.get() {
            return;
        }
        IN_DISPATCH.set(true);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            HOST.with(|cell| {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    f(&mut host);
                }
            });
            // Drain all notifications queued synchronously during Win32 SendMessageW / Scintilla mutations!
            let mut drained = 0usize;
            loop {
                if DEFERRED_MOD_OVERFLOW.replace(false) {
                    DEFERRED_QUEUE.with(|q| q.borrow_mut().clear());
                    HOST.with(|cell| {
                        if let Ok(mut host) = cell.try_borrow_mut() {
                            host.ctrl.invalidate_all();
                            host.sync_both_views(true);
                        }
                    });
                    break;
                }
                let next_ev = DEFERRED_QUEUE.with(|q| q.borrow_mut().pop_front());
                let Some(ev) = next_ev else {
                    break;
                };
                drained += 1;
                if drained > 16_384 {
                    DEFERRED_QUEUE.with(|q| q.borrow_mut().clear());
                    HOST.with(|cell| {
                        if let Ok(mut host) = cell.try_borrow_mut() {
                            host.ctrl.invalidate_all();
                            host.sync_both_views(true);
                        }
                    });
                    break;
                }
                HOST.with(|cell| {
                    if let Ok(mut host) = cell.try_borrow_mut() {
                        match ev {
                            DeferredEvent::ScnModified {
                                hwnd_from,
                                pos,
                                old_len,
                                new_len,
                            } => {
                                let slot = host.slot_from_hwnd(hwnd_from).unwrap_or_else(|| host.active_view_slot());
                                let dptr = host.views[slot as usize].doc_pointer();
                                let key = host.resolve_key_for_slot(slot, dptr);
                                host.ctrl.on_scn_modified(key, dptr, ModEditEvent { pos, old_len, new_len });
                            }
                            DeferredEvent::ScnSync { hwnd_from, force } => {
                                host.sync_for_hwnd(hwnd_from, force);
                            }
                            DeferredEvent::NppBufferActivated => {
                                host.invalidate_fname_cache();
                                host.ctrl.clear_status_cache();
                                host.sync_active(false);
                            }
                        }
                    }
                });
            }
        }));
        IN_DISPATCH.set(false);
    }

    fn dispatch_shortcut(action: ShortcutAction) {
        with_host_reentrant_safe(|host| {
            let (slot, key, lang, fname_lower) = host.active_context();
            let views_snap = host.views;
            let mut view = host.views[slot as usize];
            host.ctrl.run_shortcut_with_drain(
                &mut view,
                key,
                lang,
                &fname_lower,
                action,
                |ctrl| drain_deferred_scn_modified_for_host(&views_snap, slot, key.buffer_id, ctrl),
            );
            host.sync_menu_checks();
        });
    }

    extern "C" fn cmd_wrap_blue() {
        dispatch_shortcut(ShortcutAction::WrapBlue);
    }
    extern "C" fn cmd_wrap_red() {
        dispatch_shortcut(ShortcutAction::WrapRed);
    }
    extern "C" fn cmd_wrap_blue_large() {
        dispatch_shortcut(ShortcutAction::WrapBlueLarge);
    }
    extern "C" fn cmd_wrap_red_large() {
        dispatch_shortcut(ShortcutAction::WrapRedLarge);
    }
    extern "C" fn cmd_wrap_bold() {
        dispatch_shortcut(ShortcutAction::WrapBold);
    }
    extern "C" fn cmd_copy_plain() {
        dispatch_shortcut(ShortcutAction::CopyPlain);
    }

    extern "C" fn cmd_toggle_enabled() {
        with_host_reentrant_safe(|host| {
            let (slot, key, lang, fname_lower) = host.active_context();
            let mut view = host.views[slot as usize];
            host.ctrl.toggle_enabled(&mut view, key, lang, &fname_lower);
            host.sync_inactive_split_pane(slot, true);
            host.sync_menu_checks();
            host.save_ini();
        });
    }

    extern "C" fn cmd_cycle_reveal() {
        with_host_reentrant_safe(|host| {
            let (slot, key, lang, fname_lower) = host.active_context();
            let mut view = host.views[slot as usize];
            host.ctrl.cycle_reveal_mode(&mut view, key, lang, &fname_lower);
            host.sync_inactive_split_pane(slot, false);
            host.save_ini();
        });
    }

    extern "C" fn cmd_toggle_warn() {
        with_host_reentrant_safe(|host| {
            let (slot, key, lang, fname_lower) = host.active_context();
            let mut view = host.views[slot as usize];
            host.ctrl.toggle_warn_missing_space(&mut view, key, lang, &fname_lower);
            host.sync_inactive_split_pane(slot, true);
            host.sync_menu_checks();
            host.save_ini();
        });
    }

    extern "C" fn cmd_open_config() {
        with_host_reentrant_safe(|host| {
            if host.config_path_w.is_none() {
                host.load_or_create_ini();
            }
            if let Some(ref p) = host.config_path_w {
                if !win32_path_exists(p) {
                    let _ = write_atomic_utf8(p, &host.ctrl.config.to_ini_string());
                }
                let wide = to_nul_wide(p);
                // SAFETY: `NPPM_DOOPEN` opens the NUL-terminated UTF-16 file path in a Notepad++ tab.
                unsafe {
                    SendMessageW(host.npp.npp_handle, NPPM_DOOPEN, 0, wide.as_ptr() as isize);
                }
            }
        });
    }

    // =======================================================================
    // 6 Exported Notepad++ Unicode Plugin C ABI Entry Points (`__cdecl`)
    // =======================================================================

    #[no_mangle]
    pub extern "C" fn isUnicode() -> c_int {
        1
    }

    #[no_mangle]
    pub extern "C" fn setInfo(notpad_plus_data: NppData) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            ensure_plugin_table_init();
            with_host_reentrant_safe(|host| {
                host.init_handles(notpad_plus_data);
            });
        }));
    }

    #[no_mangle]
    pub extern "C" fn getName() -> *const u16 {
        let _ = catch_unwind(|| {
            ensure_plugin_table_init();
        });
        // SAFETY: Initialized immutable UTF-16 static array.
        unsafe { (*PLUGIN_TABLE.name_utf16.get()).as_ptr() }
    }

    #[no_mangle]
    pub extern "C" fn getFuncsArray(nb_f: *mut c_int) -> *mut FuncItem {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            ensure_plugin_table_init();
            if !nb_f.is_null() {
                // SAFETY: Notepad++ passes a valid `int*` to receive the function count.
                unsafe {
                    *nb_f = NUM_PLUGIN_FUNCS as c_int;
                }
            }
        }));
        // SAFETY: Static `FuncItem` table lives for the entire DLL lifetime.
        unsafe { (*PLUGIN_TABLE.funcs.get()).as_mut_ptr() }
    }

    #[no_mangle]
    pub extern "C" fn messageProc(message: u32, _w_param: usize, l_param: isize) -> isize {
        if message != NPPM_MSGTOPLUGIN {
            return 1;
        }
        if l_param == 0 {
            return 0;
        }
        catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Notepad++ `NPPM_MSGTOPLUGIN` passes a valid `CommunicationInfo*` in `l_param`.
            let comm = unsafe { *(l_param as *const CommunicationInfo) };
            match comm.internal_msg {
                MT_IPC_GET_VERSION => {
                    if !comm.info.is_null() {
                        // SAFETY: Caller supplies a writable `u32*` output buffer for `MT_IPC_GET_VERSION`.
                        unsafe {
                            *(comm.info as *mut u32) = MT_PLUGIN_VERSION_HEX;
                        }
                    }
                    1
                }
                MT_IPC_RELOAD_CONFIG => {
                    with_host_reentrant_safe(|host| {
                        host.load_or_create_ini();
                        host.ctrl.invalidate_all();
                        host.sync_menu_checks();
                        host.sync_both_views(true);
                    });
                    1
                }
                MT_IPC_SET_ENABLED => {
                    let desired = if !comm.info.is_null() {
                        // SAFETY: Caller supplies a readable `i32*` (`0` = disable, non-zero = enable).
                        Some(unsafe { *(comm.info as *const i32) != 0 })
                    } else {
                        None
                    };
                    with_host_reentrant_safe(|host| {
                        let target_en = desired.unwrap_or(!host.ctrl.config.enabled);
                        if host.ctrl.config.enabled != target_en {
                            let (slot, key, lang, fname_lower) = host.active_context();
                            let mut view = host.views[slot as usize];
                            host.ctrl.toggle_enabled(&mut view, key, lang, &fname_lower);
                            host.sync_inactive_split_pane(slot, true);
                            host.sync_menu_checks();
                            host.save_ini();
                        }
                    });
                    1
                }
                MT_IPC_RUN_SHORTCUT => {
                    if comm.info.is_null() {
                        return 0;
                    }
                    // SAFETY: Caller supplies a readable `i32*` action code `1..=6` (`Ctrl+Alt+1..=6`).
                    let code = unsafe { *(comm.info as *const i32) };
                    let action = match code {
                        1 => Some(ShortcutAction::WrapBlue),
                        2 => Some(ShortcutAction::WrapRed),
                        3 => Some(ShortcutAction::WrapBlueLarge),
                        4 => Some(ShortcutAction::WrapRedLarge),
                        5 => Some(ShortcutAction::WrapBold),
                        6 => Some(ShortcutAction::CopyPlain),
                        _ => None,
                    };
                    if let Some(act) = action {
                        dispatch_shortcut(act);
                        1
                    } else {
                        0
                    }
                }
                MT_IPC_GET_WARN_INDICATOR_ID => {
                    if !comm.info.is_null() {
                        let id = active_warn_indic_id() as i32;
                        // SAFETY: Caller supplies a writable `i32*` output buffer.
                        unsafe {
                            *(comm.info as *mut i32) = id;
                        }
                    }
                    1
                }
                _ => 0,
            }
        }))
        .unwrap_or(0)
    }

    #[no_mangle]
    pub extern "C" fn beNotified(notify_code: *mut SCNotification) {
        if notify_code.is_null() {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Read only the leading `SciNotifyHeader` (`nmhdr`) first so legacy Notepad++ / Scintilla 3.x
            // builds with smaller `SCNotification` structs never read past the caller's struct boundary.
            let nmhdr = unsafe { core::ptr::addr_of!((*notify_code).nmhdr).read() };
            let code = nmhdr.code;

            // Always capture `SCN_MODIFIED` text insertions/deletions even during re-entrant `SCI_REPLACETARGET`!
            if code == SCN_MODIFIED {
                // SAFETY: `SCN_MODIFIED` originates from Scintilla with valid `modification_type`/`position`/`length`.
                let (mt, raw_pos, raw_len) = unsafe {
                    (
                        core::ptr::addr_of!((*notify_code).modification_type).read(),
                        core::ptr::addr_of!((*notify_code).position).read(),
                        core::ptr::addr_of!((*notify_code).length).read(),
                    )
                };
                let is_ins = (mt & SC_MOD_INSERTTEXT) != 0;
                let is_del = (mt & SC_MOD_DELETETEXT) != 0;
                if (is_ins || is_del) && raw_pos >= 0 && raw_len >= 0 {
                    let pos = raw_pos as usize;
                    let len = raw_len as usize;
                    let (old_len, new_len) = if is_ins { (0, len) } else { (len, 0) };
                    if IN_DISPATCH.get() {
                        DEFERRED_QUEUE.with(|q| {
                            let mut qb = q.borrow_mut();
                            if qb.len() < MAX_DEFERRED_MOD_EVENTS {
                                qb.push_back(DeferredEvent::ScnModified {
                                    hwnd_from: nmhdr.hwnd_from,
                                    pos,
                                    old_len,
                                    new_len,
                                });
                            } else {
                                DEFERRED_MOD_OVERFLOW.set(true);
                            }
                        });
                        return;
                    }
                    with_host_reentrant_safe(|host| {
                        let slot = host
                            .slot_from_hwnd(nmhdr.hwnd_from)
                            .unwrap_or_else(|| host.active_view_slot());
                        let dptr = host.views[slot as usize].doc_pointer();
                        let key = host.resolve_key_for_slot(slot, dptr);
                        host.ctrl.on_scn_modified(key, dptr, ModEditEvent { pos, old_len, new_len });
                    });
                }
                return;
            }

            if IN_DISPATCH.get() {
                if code == SCN_UPDATEUI || code == SCN_STYLENEEDED {
                    DEFERRED_QUEUE.with(|q| {
                        let mut qb = q.borrow_mut();
                        if qb.len() < 32 {
                            qb.push_back(DeferredEvent::ScnSync {
                                hwnd_from: nmhdr.hwnd_from,
                                force: false,
                            });
                        }
                    });
                } else if code == NPPN_BUFFERACTIVATED {
                    DEFERRED_QUEUE.with(|q| {
                        let mut qb = q.borrow_mut();
                        if qb.len() < 32 {
                            qb.push_back(DeferredEvent::NppBufferActivated);
                        }
                    });
                }
                return;
            }

            with_host_reentrant_safe(|host| match code {
                NPPN_READY => {
                    CACHED_THEME_COLORS.set(None);
                    host.invalidate_fname_cache();
                    host.ready = true;
                    host.allocate_warning_indicator();
                    host.load_or_create_ini();
                    host.sync_both_views(true);
                    #[cfg(feature = "e2e-selftest")]
                    crate::e2e_selftest::schedule_if_requested(host.npp.npp_handle);
                }
                NPPN_BUFFERACTIVATED | NPPN_LANGCHANGED => {
                    host.invalidate_fname_cache();
                    host.ctrl.clear_status_cache();
                    host.sync_active(false);
                }
                NPPN_WORDSTYLESUPDATED | NPPN_DARKMODECHANGED | NPPN_GLOBALMODIFIED => {
                    CACHED_THEME_COLORS.set(None);
                    host.ctrl.invalidate_all();
                    host.sync_both_views(true);
                }
                NPPN_FILECLOSED => {
                    host.invalidate_fname_cache();
                    let closed_bid = nmhdr.id_from;
                    for sb in &mut host.slot_last_buf {
                        if sb.0 == closed_bid {
                            *sb = (0, 0);
                        }
                    }
                    host.ctrl.invalidate_buffer(closed_bid);
                }
                NPPN_FILESAVED => {
                    host.invalidate_fname_cache();
                    let saved_bid = nmhdr.id_from;
                    // Live hot-reload when `MessengerTheme.ini` itself is saved in Notepad++!
                    if let (Some(saved_w), Some(cfg_w)) =
                        (host.full_path_wide_from_buffer_id(saved_bid), host.config_path_w.clone())
                    {
                        if utf16_paths_equal_ci(&saved_w, &cfg_w) {
                            if let Some(txt) = read_text_utf8_or_utf16(&cfg_w) {
                                host.ctrl.config = PluginConfig::from_ini_str(&txt);
                                host.ctrl.invalidate_all();
                                host.sync_menu_checks();
                                host.sync_both_views(true);
                                host.ctrl.clear_status_cache();
                                let slot = host.active_view_slot();
                                let mut view = host.views[slot as usize];
                                view.set_status_bar(
                                    "[사내메신저 테마] 설정 파일(MessengerTheme.ini) 변경사항이 실시간 반영되었습니다.",
                                );
                            }
                            return;
                        }
                    }
                    if host.ctrl.config.permanent_delete_markers && saved_bid == host.current_buffer_id() {
                        let (slot, key, lang, fname_lower) = host.active_context();
                        let views_snap = host.views;
                        let mut view = host.views[slot as usize];
                        host.ctrl.on_file_saved_permanent_strip_with_drain(
                            &mut view,
                            key,
                            lang,
                            &fname_lower,
                            |ctrl| drain_deferred_scn_modified_for_host(&views_snap, slot, key.buffer_id, ctrl),
                        );
                    }
                    // Always re-sync views on save (e.g. SaveAs `.txt` <-> `.log`/`.md` updates target eligibility immediately)
                    host.sync_both_views(false);
                }
                NPPN_SHUTDOWN => {
                    host.ready = false;
                    host.invalidate_fname_cache();
                    host.slot_last_buf = [(0, 0); 2];
                    host.allocated_indic_id = None;
                    host.ctrl.warn_indic_id = INDIC_SPACE_WARN_DEFAULT;
                    ACTIVE_WARN_INDIC_ID.set(INDIC_SPACE_WARN_DEFAULT);
                    host.ctrl.shutdown_cleanup();
                    CACHED_THEME_COLORS.set(None);
                    LAST_STATUS_BAR_SENT.with(|s| s.borrow_mut().clear());
                    DEFERRED_QUEUE.with(|q| q.borrow_mut().clear());
                    DEFERRED_MOD_OVERFLOW.set(false);
                }
                SCN_UPDATEUI => {
                    const RELEVANT_UI_MASK: i32 = SC_UPDATE_CONTENT | SC_UPDATE_SELECTION | SC_UPDATE_V_SCROLL;
                    // SAFETY: `SCN_UPDATEUI` originates from Scintilla with a valid `updated` bitmask.
                    let updated = unsafe { core::ptr::addr_of!((*notify_code).updated).read() };
                    if (updated & RELEVANT_UI_MASK) == 0 {
                        if let Some(slot) = host.slot_from_hwnd(nmhdr.hwnd_from) {
                            let view = host.views[slot as usize];
                            let dptr = view.doc_pointer();
                            let dlen = view.doc_len();
                            let estyled = view.end_styled();
                            if host.ctrl.can_skip_non_content_updateui_by_slot(slot, dptr, dlen, estyled) {
                                return;
                            }
                        }
                    }
                    host.sync_for_hwnd(nmhdr.hwnd_from, false);
                }
                SCN_STYLENEEDED => {
                    host.sync_for_hwnd(nmhdr.hwnd_from, false);
                }
                _ => {}
            });
        }));
    }
}
