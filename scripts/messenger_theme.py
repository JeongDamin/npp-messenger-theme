# -*- coding: utf-8 -*-
"""
Notepad++ 사내메신저 강조 양식 실시간 테마 스크립트 v2.4.2 (진단 로거·ABI 가드 통합판)
=================================================================================
지원 문법 및 단축키 함수 (충돌 없는 권장 단축키: 왼쪽 Ctrl + Alt + 1 ~ 6):
  1. (( 내용 ))   : 파란색 글씨 (앞뒤 공백 필수)             -> wrap_blue()          [Ctrl+Alt+1]
  2. [[ 내용 ]]   : 빨간색 글씨 (앞뒤 공백 필수)             -> wrap_red()           [Ctrl+Alt+2]
  3. ((( 내용 ))) : 파란색 글씨 + 글자 커짐 + 밑줄 (공백 필수) -> wrap_blue_large()    [Ctrl+Alt+3]
  4. [[[ 내용 ]]] : 빨간색 글씨 + 글자 커짐 + 밑줄 (공백 필수) -> wrap_red_large()     [Ctrl+Alt+4]
  5. **내용**     : 볼드체 (띄어쓰기 없어도 작동)             -> wrap_bold()          [Ctrl+Alt+5]
  6. 기호 제외 복사 : 기호를 뺀 순수 텍스트만 클립보드 복사    -> copy_plain_without_markers(npp_mod=None) [Ctrl+Alt+6]

[UX 설계 명세 - REVEAL_MODE]:
  - 사용자 UX 평가 요구사항에 따라 기본값은 REVEAL_MODE = 'smart' 입니다.
    평소 및 입력 완료 직후(caret == c_end)에는 (( , [[ , ** 기호가 화면에서 완전히 숨겨지며,
    마우스 클릭이나 방향키로 강조 단어 '내부'에 진입해 수정할 때만 기호를 회색으로 임시 노출합니다.
  - 커서가 단어 내부에 들어가도 기호를 절대 노출하지 않으려면 REVEAL_MODE = 'never' 로 설정하세요.

[보조 유틸리티 및 사내 디버그 로거]:
  - install_shortcut_scripts(target_dir=None, npp_mod=None): 단축키 연결용 미니 스크립트 6종(msg_1_blue.py ~ msg_6_copy_plain.py)을
    사용자 PythonScript scripts 폴더에 일괄 생성(또는 복구)할 때 수동 호출할 수 있는 보조 함수입니다.
  - uninstall_auto_startup(npp_mod=None, restore_lazy=False): startup.py에 추가된 자동 실행 블록과 거절 플래그를 원본 인코딩 그대로 깔끔하게 제거합니다.
  - open_debug_log() / dump_diagnostics(): 실시간 기록되는 UTF-8 진단 로그 파일(messenger_theme_debug.log)을 Notepad++ 새 탭으로 열거나 환경·상태 스냅샷을 덤프합니다.
  - set_debug_log(enabled=True, verbose=False, echo_console=None) / clear_debug_log(): 런타임 중 로그 상세도·콘솔 출력을 즉시 전환하거나 로그를 초기화합니다.
"""

import bisect
import codecs
import gc
import io
import os
import re
import sys
import tempfile
import time
import traceback

# ===========================================================================
# [사용자 맞춤 설정] 필요에 따라 아래 값을 변경하세요.
# ===========================================================================
REVEAL_MODE = 'smart'          # 'smart' (권장 UX 기본값) | 'never' (항상 완전 숨김) | 'line' (현재 줄 표시)
LARGE_FONT_DELTA = 3           # ((( 내용 ))), [[[ 내용 ]]] 글자 확대 크기 (pt)
WARN_MISSING_SPACE = True      # ((공백누락)) 오타에 주황색 점선 힌트 표시
AUTO_PROMPT_STARTUP = True     # 최초 수동 실행 시 자동 실행 등록 안내창 표시
ALLOW_MULTILINE = False        # 여러 줄 걸침 허용 여부 (기본 False: 줄 단위 안전 격리)
PERMANENT_DELETE_MARKERS = False  # True 시 원본 기호를 문서에서 영구 삭제 (기본 False: 복사 시 기호 유지)
MAX_AUTO_STYLE_BYTES = 2097152    # 대용량 로그(.txt > 2MB) 자동 열기 시 멈춤 방지 임계값 (수동 실행 탭은 제한 없음)

DEBUG_LOG = True                  # True 시 오류·주요 이벤트를 messenger_theme_debug.log 에 자동 기록
DEBUG_LOG_VERBOSE = False         # True 시 매 UPDATEUI·줄 캐시·선택 영역 상세 좌표까지 고빈도 추적
DEBUG_LOG_CONSOLE = False         # True 시 일반 INFO/DEBUG 로그도 PythonScript 콘솔에 실시간 출력 (ERROR/WARN은 항상 출력)
DEBUG_LOG_MAX_BYTES = 1048576     # 로그 파일 최대 크기 (기본 1MB 초과 시 .log.1 로 자동 롤오버)
DEBUG_LOG_INCLUDE_TEXT = False    # 민감 사내 문서 보호를 위해 기본값은 길이·해시만 기록 (True 시 텍스트 샘플 일부 포함)

LIGHT_BLUE_RGB = (0, 74, 173)    # WCAG 8.13:1 (#FFF), 색약 명도차(Delta L* 12.9 / 녹색약 18.4 / 청황색약 10.9) 네이비 블루
LIGHT_RED_RGB = (212, 42, 32)    # WCAG 5.06:1 (#FFF), 파랑과 뚜렷한 명도·색조 분리 레드
LIGHT_DIM_RGB = (115, 115, 115)

DARK_BLUE_RGB = (102, 184, 255)  # WCAG 7.83:1 (#1E1E1E), 다크 배경 고휘도 스카이 블루
DARK_RED_RGB = (255, 92, 92)     # WCAG 5.51:1 (#1E1E1E), 파랑과 명도차(Delta L* 11.1 / 적색약 22.8 / 청황색약 17.0) 코랄 레드
DARK_DIM_RGB = (142, 150, 160)

WARN_AMBER_RGB = (180, 83, 9)
# ===========================================================================

PY2 = (sys.version_info[0] == 2)

FLAG_NONE = 0
FLAG_BLUE = 1 << 0
FLAG_RED = 1 << 1
FLAG_LARGE_UL = 1 << 2
FLAG_BOLD = 1 << 3
FLAG_HIDDEN = 1 << 4
FLAG_DIM_REVEAL = 1 << 5

STYLE_DEFAULT_TEXT = 0
STYLE_BLUE = 61
STYLE_RED = 62
STYLE_BLUE_LARGE_UL = 63
STYLE_RED_LARGE_UL = 64
STYLE_BOLD = 65
STYLE_BLUE_BOLD = 66
STYLE_RED_BOLD = 67
STYLE_BLUE_LARGE_UL_BOLD = 68
STYLE_RED_LARGE_UL_BOLD = 69
STYLE_LARGE_UL = 70
STYLE_LARGE_UL_BOLD = 71
STYLE_HIDDEN = 72
STYLE_DIM_MARKER = 73

INDIC_SPACE_WARN_FALLBACK = 11
INDIC_SPACE_WARN = INDIC_SPACE_WARN_FALLBACK

ALL_CUSTOM_STYLES = (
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
)

BITMASK_TO_STYLE = {
    FLAG_NONE: STYLE_DEFAULT_TEXT,
    FLAG_BLUE: STYLE_BLUE,
    FLAG_RED: STYLE_RED,
    FLAG_BLUE | FLAG_LARGE_UL: STYLE_BLUE_LARGE_UL,
    FLAG_RED | FLAG_LARGE_UL: STYLE_RED_LARGE_UL,
    FLAG_BOLD: STYLE_BOLD,
    FLAG_BLUE | FLAG_BOLD: STYLE_BLUE_BOLD,
    FLAG_RED | FLAG_BOLD: STYLE_RED_BOLD,
    FLAG_BLUE | FLAG_LARGE_UL | FLAG_BOLD: STYLE_BLUE_LARGE_UL_BOLD,
    FLAG_RED | FLAG_LARGE_UL | FLAG_BOLD: STYLE_RED_LARGE_UL_BOLD,
    FLAG_LARGE_UL: STYLE_LARGE_UL,
    FLAG_LARGE_UL | FLAG_BOLD: STYLE_LARGE_UL_BOLD,
    FLAG_HIDDEN: STYLE_HIDDEN,
    FLAG_DIM_REVEAL: STYLE_DIM_MARKER,
}

B_SPACE = b' '
B_TAB = b'\t'
B_CR = b'\r'
B_LF = b'\n'
B_NBSP_UTF8 = b'\xc2\xa0'
B_IDEO_SPACE_UTF8 = b'\xe3\x80\x80'
B_IDEO_SPACE_CP949 = b'\xa1\xa1'
_CTRL_SCHEMA_VERSION = (2, 4, 2)
B_STAR2 = b'**'
B_LP2 = b'(('
B_RP2 = b'))'
B_RP3 = b')))'
B_LB2 = b'[['
B_RB2 = b']]'
B_RB3 = b']]]'

_BRACKET_STYLES = (
    ('((( ', ' )))', FLAG_BLUE | FLAG_LARGE_UL),
    ('[[[ ', ' ]]]', FLAG_RED | FLAG_LARGE_UL),
    ('(( ', ' ))', FLAG_BLUE),
    ('[[ ', ' ]]', FLAG_RED),
)
_BRACKET_PAIR_SET = set((o, c) for (o, c, _) in _BRACKET_STYLES)
_FLAG_TO_TOKENS = {
    FLAG_BLUE: ('(( ', ' ))'),
    FLAG_RED: ('[[ ', ' ]]'),
    FLAG_BLUE | FLAG_LARGE_UL: ('((( ', ' )))'),
    FLAG_RED | FLAG_LARGE_UL: ('[[[ ', ' ]]]'),
    FLAG_BOLD: ('**', '**'),
}

_MISSING_SPACE_PAREN_RE = re.compile(
    br'(?<![A-Za-z0-9_(="\'`.,{])(\({2,})((?:\([^()\r\n]*\)|[^\r\n()])+?)(\){2,})(?![\)=."\'])'
)
_MISSING_SPACE_BRACK_RE = re.compile(
    br'(?<![A-Za-z0-9_\[="\'`.,{])(\[{2,})((?:\[[^\[\]\r\n]*\]|[^\r\n\[\]])+?)(\]{2,})(?![\]=."\'])'
)
_CODE_LITERAL_ARRAY_RE = re.compile(
    br'^(?:[+\-]?\d+(?:\.\d+)?|"[^"]*"|\'[^\']*\'|true|false|null)(?:\s*,\s*(?:[+\-]?\d+(?:\.\d+)?|"[^"]*"|\'[^\']*\'|true|false|null))*$'
)
_PURE_ASCII_MATH_EXPR_RE = re.compile(
    br'^[0-9A-Za-z_()\[\].+\-*/%<>=!&|^~\s,\'"]+$'
)
_CODE_EXPR_OP_RE = re.compile(
    br'(?:[A-Za-z0-9_)\]\'"]\s*(?:[+=<>]+|(?<!\*)\*(?!\*))\s*[A-Za-z0-9_(\[\'"]'
    br'|(?<![A-Za-z])[0-9)\]]\s*[\-/]\s*[0-9(\[](?![A-Za-z])'
    br'|^[A-Za-z_][A-Za-z0-9_]*\s*[\-/]\s*[A-Za-z_][A-Za-z0-9_]*$)'
)
_NATURAL_PROSE_WORD_GAP_RE = re.compile(
    br'\b(?!(?:AND|OR|NOT|IN|IS|NULL|LIKE|AS)\b)[A-Za-z]{2,}\s+(?!(?:AND|OR|NOT|IN|IS|NULL|LIKE|AS)\b)[A-Za-z0-9]'
    br'|[0-9]\s+(?!(?:AND|OR|NOT|IN|IS|NULL|LIKE|AS)\b)[A-Za-z]{2,}',
    re.IGNORECASE
)
_SQL_BOOL_EXPR_RE = re.compile(br'\)\s+(?:AND|OR)\s+\(', re.IGNORECASE)
_CPP_ATTR_IDENT_RE = re.compile(br'^[A-Za-z_][A-Za-z0-9_:-]*$')
_CPP_DECL_AFTER_RE = re.compile(
    br'^\s+(?:void|int|auto|bool|char|long|short|float|double|unsigned|signed|struct|class|enum|static|inline|constexpr|const|virtual)\b'
)
_LIST_BULLET_PREFIX_RE = re.compile(
    u'^(?:[-+]|\\*(?!\\*)|[\u2022\u00b7\u203b]|[0-9]{1,3}[.)])[ \t]+'
)
_STARTUP_IMPORT_RE = re.compile(
    r'(?m)^\s*(?:from\s+messenger_theme\b|import\s+(?:[A-Za-z_][A-Za-z0-9_]*(?:\s+as\s+[A-Za-z_][A-Za-z0-9_]*)?\s*,\s*)*messenger_theme\b)'
)


def _to_utf8_arg(val):
    """Python 2/3 문자열 인자를 Boost.Python C++ API 전달용 UTF-8 바이트열 또는 네이티브 문자열로 변환합니다."""
    if PY2:
        if type(val).__name__ == 'unicode':
            return val.encode('utf-8')
        return val
    if isinstance(val, bytes):
        return val.decode('utf-8', 'replace')
    return val


_INT_TYPES = (int, type(1 << 64))


def _to_unicode_text(val):
    """Python 2/3 문자열·바이트 인자를 유니코드 텍스트(Py2 unicode / Py3 str)로 정규화합니다."""
    if val is None:
        return u''
    if PY2:
        if type(val).__name__ == 'unicode':
            return val
        if isinstance(val, bytes):
            try:
                return val.decode('utf-8')
            except UnicodeDecodeError:
                return _decode_ps_path(val)
        return u'%s' % (val,)
    if isinstance(val, bytes):
        return val.decode('utf-8', 'replace')
    return val if isinstance(val, str) else str(val)


def _parse_ps_version(npp_mod):
    """PythonScript 플러그인 버전 문자열(예: '2.0.0.0', '2.1.0.0')을 정수 튜플로 파싱합니다."""
    try:
        np = getattr(npp_mod, 'notepad', None)
        fn = getattr(np, 'getPluginVersion', None)
        if fn is None:
            return None
        raw = fn()
        if isinstance(raw, bytes):
            raw = raw.decode('ascii', 'ignore')
        parts = []
        for tok in str(raw).strip().split('.'):
            m = re.match(r'^(\d+)', tok.strip())
            if not m:
                break
            parts.append(int(m.group(1)))
        return tuple(parts) if parts else None
    except Exception:
        return None


def _ps_messagebox_uses_ansi(npp_mod):
    """PythonScript의 notepad.messageBox가 ::MessageBoxA(ANSI/CP949)를 사용하는 구버전인지 판별합니다.

    bruderstein/PythonScript는 v2.1.0.0 및 v3.0.15(이슈 #262)부터만 UTF-8 -> UTF-16
    변환(::MessageBoxW)을 지원하며, v2.0.0.0 이하 및 v3.0.0~v3.0.14는 UTF-8 바이트를
    시스템 ANSI 코드페이지(한국어 Windows CP949)로 해석하여 한글이 깨집니다.
    """
    ver = _parse_ps_version(npp_mod)
    if ver is None:
        return False
    padded = ver + (0,) * max(0, 3 - len(ver))
    major, minor, patch = padded[0], padded[1], padded[2]
    if major < 2:
        return True
    if major == 2 and minor < 1:
        return True
    if major == 3 and minor == 0 and patch < 15:
        return True
    return False


def _is_real_npp_module(npp_mod):
    """단위 테스트용 목(mock) 객체가 아닌 실제 PythonScript Npp 런타임인지 판별합니다."""
    if npp_mod is None:
        return False
    np = getattr(npp_mod, 'notepad', None)
    if np is None:
        return False
    mod_name = getattr(type(np), '__module__', '')
    if mod_name == 'Npp':
        return True
    return getattr(npp_mod, '__name__', '') == 'Npp' and hasattr(np, 'getPluginVersion')


def _get_win32_owner_hwnd(npp_mod, user32=None, kernel32=None):
    """Win32 MessageBoxW의 부모 창 핸들(Notepad++ HWND)을 안전하게 조회합니다."""
    try:
        np = getattr(npp_mod, 'notepad', None)
        hwnd = getattr(np, 'hwnd', 0)
        if not isinstance(hwnd, bool) and isinstance(hwnd, _INT_TYPES) and hwnd != 0:
            return hwnd
    except Exception:
        pass
    try:
        import ctypes
        if user32 is None:
            win_dll = getattr(ctypes, 'WinDLL', None)
            user32 = win_dll('user32') if win_dll is not None else getattr(getattr(ctypes, 'windll', None), 'user32', None)
        if kernel32 is None:
            win_dll = getattr(ctypes, 'WinDLL', None)
            kernel32 = win_dll('kernel32') if win_dll is not None else getattr(getattr(ctypes, 'windll', None), 'kernel32', None)
        if user32 is None or kernel32 is None:
            return 0
        get_fg = user32.GetForegroundWindow
        get_fg.argtypes = []
        get_fg.restype = ctypes.c_void_p
        fg = get_fg()
        if not fg:
            return 0
        pid = ctypes.c_ulong(0)
        get_tid = user32.GetWindowThreadProcessId
        get_tid.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong)]
        get_tid.restype = ctypes.c_ulong
        get_tid(fg, ctypes.byref(pid))
        get_cur_pid = kernel32.GetCurrentProcessId
        get_cur_pid.argtypes = []
        get_cur_pid.restype = ctypes.c_ulong
        if pid.value == get_cur_pid():
            return fg
    except Exception:
        pass
    return 0


def _win32_messagebox_w(npp_mod, msg_u, title_u, flags=0):
    """Windows에서 Win32 user32.MessageBoxW(UTF-16)를 직접 호출하여 로캘·플러그인 버전과 무관하게 한글을 표시합니다."""
    try:
        import ctypes
        win_dll = getattr(ctypes, 'WinDLL', None)
        user32 = win_dll('user32') if win_dll is not None else getattr(getattr(ctypes, 'windll', None), 'user32', None)
        if user32 is None:
            return None
        kernel32 = win_dll('kernel32') if win_dll is not None else getattr(getattr(ctypes, 'windll', None), 'kernel32', None)
        mb_w = user32.MessageBoxW
        mb_w.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_uint]
        mb_w.restype = ctypes.c_int
        owner_hwnd = _get_win32_owner_hwnd(npp_mod, user32=user32, kernel32=kernel32)
        u_flags = int(flags or 0)
        res = int(mb_w(owner_hwnd, msg_u, title_u, u_flags))
        if res == 0 and owner_hwnd:
            res = int(mb_w(0, msg_u, title_u, u_flags))
        if res == 0:
            return None
        return res
    except Exception:
        return None


def _encode_ansi_arg(text_u):
    """MessageBoxA 구버전 폴백용 시스템 ANSI(Windows mbcs / CP949) 바이트열로 변환합니다."""
    if not PY2:
        return text_u
    enc = 'mbcs' if sys.platform.startswith('win') else 'cp949'
    try:
        codecs.lookup(enc)
    except LookupError:
        enc = 'cp949'
    return text_u.encode(enc, 'replace')


def _show_message_box(npp_mod, message, title, flags=0):
    """PythonScript 전 버전(1.5/2.0/2.1/3.0)과 Windows 로캘에서 한글 깨짐 없이 안내창을 띄웁니다.

    1순위: 실제 Windows Notepad++ 런타임에서는 Win32 user32.MessageBoxW(UTF-16)를 직접 호출합니다.
           (ctypes.WinDLL 호출 시 GIL이 자동 해제되며, PythonScript 2.0.0.0의 MessageBoxA 버그(#262)와
            영문 Windows 로캘 문제를 모두 원천 차단합니다.)
    2순위: ctypes 미지원/실패 또는 테스트 목(mock) 환경에서는 notepad.messageBox로 폴백하되,
           MessageBoxA 구버전(< 2.1.0 또는 3.0.0~3.0.14)이면 ANSI(mbcs/cp949)로,
           신버전(2.1.0+ / 3.0.15+)이면 UTF-8로 인코딩해 전달합니다.
    """
    msg_u = _to_unicode_text(message)
    title_u = _to_unicode_text(title)
    if sys.platform.startswith('win') and _is_real_npp_module(npp_mod):
        res = _win32_messagebox_w(npp_mod, msg_u, title_u, flags)
        if res is not None:
            _debug_log('INFO', 'dialog.MessageBoxW', title=title_u, flags=flags, result=res)
            return res
    if PY2 and _ps_messagebox_uses_ansi(npp_mod):
        _debug_log('INFO', 'dialog.MessageBoxA_fallback', title=title_u, flags=flags)
        return npp_mod.notepad.messageBox(
            _encode_ansi_arg(msg_u),
            _encode_ansi_arg(title_u),
            flags,
        )
    _debug_log('INFO', 'dialog.messageBox_utf8', title=title_u, flags=flags)
    return npp_mod.notepad.messageBox(
        _to_utf8_arg(msg_u),
        _to_utf8_arg(title_u),
        flags,
    )


# ===========================================================================
# 사내 디버깅용 UTF-8 롤링 파일 · 콘솔 진단 로거 (재진입 방지 · 중복 예외 억제)
# ===========================================================================
_LOG_STATE = {
    'path': None,
    'npp_mod': None,
    'in_log': False,
    'boot_logged': False,
    'abi_warned': False,
    'err_dedup': {},
    'seq': 0,
}


def _resolve_npp_mod_optional(npp_mod=None):
    """명시적 npp_mod, 캐시된 모듈 또는 sys.modules['Npp']를 부작용 없이 조회합니다."""
    if npp_mod is not None:
        _LOG_STATE['npp_mod'] = npp_mod
        return npp_mod
    cached = _LOG_STATE.get('npp_mod')
    if cached is not None:
        return cached
    mod = sys.modules.get('Npp')
    if mod is not None:
        _LOG_STATE['npp_mod'] = mod
    return mod


def _is_writable_dir_candidate(dir_u):
    """지정 디렉터리가 생성 가능하고 쓰기 가능한지 예외 없이 점검합니다."""
    if not dir_u:
        return False
    try:
        if not os.path.isdir(dir_u):
            os.makedirs(dir_u)
        return os.access(dir_u, os.W_OK)
    except Exception:
        return False


def get_debug_log_path(npp_mod=None):
    """진단 로그 파일(messenger_theme_debug.log)의 절대 경로를 결정하고 반환합니다."""
    npp_ref = _resolve_npp_mod_optional(npp_mod)
    cached_path = _LOG_STATE.get('path')
    if cached_path:
        return cached_path

    candidates = []
    env_override = os.environ.get('MESSENGER_THEME_LOG_PATH')
    if env_override:
        env_u = _to_unicode_text(env_override).strip()
        if env_u:
            parent_u = os.path.dirname(os.path.abspath(env_u))
            if _is_writable_dir_candidate(parent_u):
                _LOG_STATE['path'] = os.path.abspath(env_u)
                return _LOG_STATE['path']

    if npp_ref is not None and hasattr(npp_ref, 'notepad'):
        try:
            fn = getattr(npp_ref.notepad, 'getPluginConfigDir', None)
            if fn is not None:
                raw_cfg = fn()
                if raw_cfg:
                    cfg_u = _to_unicode_text(raw_cfg)
                    candidates.append(os.path.join(cfg_u, u'PythonScript'))
        except Exception:
            pass

    if '__file__' in globals():
        try:
            here_u = _to_unicode_text(os.path.dirname(os.path.abspath(__file__)))
            if here_u:
                candidates.append(here_u)
        except Exception:
            pass

    try:
        tmp_u = _to_unicode_text(tempfile.gettempdir())
        if tmp_u:
            candidates.append(tmp_u)
    except Exception:
        pass

    for cand_dir in candidates:
        if _is_writable_dir_candidate(cand_dir):
            resolved = os.path.join(cand_dir, u'messenger_theme_debug.log')
            # npp_ref가 아직 없을 때 임시 경로로 고정되지 않도록, 실제 Npp 경로일 때만 영구 캐시
            if npp_ref is not None:
                _LOG_STATE['path'] = resolved
            return resolved

    return u'messenger_theme_debug.log'


def _format_log_kv(val):
    """로그 키-값 쌍을 한 줄 안전 유니코드 표현으로 직렬화합니다."""
    try:
        if isinstance(val, bytes):
            if DEBUG_LOG_INCLUDE_TEXT:
                sample = val[:64]
                return u'bytes(len=%d,sample=%r)' % (len(val), sample)
            return u'bytes(len=%d)' % len(val)
        if PY2 and type(val).__name__ == 'unicode':
            if (not DEBUG_LOG_INCLUDE_TEXT) and len(val) > 120:
                return val[:120].replace(u'\r', u'\\r').replace(u'\n', u'\\n') + u'...(len=%d)' % len(val)
            return val.replace(u'\r', u'\\r').replace(u'\n', u'\\n')
        if (not PY2) and isinstance(val, str):
            if (not DEBUG_LOG_INCLUDE_TEXT) and len(val) > 120:
                return val[:120].replace('\r', '\\r').replace('\n', '\\n') + '...(len=%d)' % len(val)
            return val.replace('\r', '\\r').replace('\n', '\\n')
        return _to_unicode_text(repr(val))
    except Exception:
        return u'<unprintable>'


def _rotate_log_if_needed(log_path):
    """로그 파일이 DEBUG_LOG_MAX_BYTES를 초과하면 .1 백업으로 롤오버합니다."""
    max_b = int(DEBUG_LOG_MAX_BYTES or 0)
    if max_b <= 0 or (not os.path.exists(log_path)):
        return
    try:
        if os.path.getsize(log_path) < max_b:
            return
        bak_path = log_path + u'.1'
        if not _win32_replace_file(log_path, bak_path):
            if os.path.exists(bak_path):
                try:
                    os.remove(bak_path)
                except Exception:
                    pass
            os.rename(log_path, bak_path)
    except Exception:
        pass


def _debug_log(level, event, msg=u'', npp_mod=None, **fields):
    """UTF-8 롤링 파일과(필요 시) PythonScript 콘솔에 구조화된 진단 로그를 기록합니다."""
    if not DEBUG_LOG:
        return
    if level == 'DEBUG' and (not DEBUG_LOG_VERBOSE):
        return
    if _LOG_STATE.get('in_log'):
        return

    _LOG_STATE['in_log'] = True
    try:
        npp_ref = _resolve_npp_mod_optional(npp_mod)
        now = time.time()
        lt = time.localtime(now)
        ms = int((now - int(now)) * 1000.0)
        ts_u = u'%04d-%02d-%02d %02d:%02d:%02d.%03d' % (
            lt.tm_year, lt.tm_mon, lt.tm_mday, lt.tm_hour, lt.tm_min, lt.tm_sec, ms
        )
        _LOG_STATE['seq'] = int(_LOG_STATE.get('seq', 0)) + 1
        parts = [
            u'[%s]' % ts_u,
            u'[#%05d]' % _LOG_STATE['seq'],
            u'[%s]' % _to_unicode_text(level),
            _to_unicode_text(event),
        ]
        if msg:
            parts.append(u'- ' + _to_unicode_text(msg).replace(u'\r', u'\\r').replace(u'\n', u' | '))
        if fields:
            kv_items = []
            for k in sorted(fields.keys()):
                kv_items.append(u'%s=%s' % (_to_unicode_text(k), _format_log_kv(fields[k])))
            parts.append(u'(' + u', '.join(kv_items) + u')')
        line_u = u' '.join(parts)

        log_path = get_debug_log_path(npp_ref)
        _rotate_log_if_needed(log_path)
        eol_u = u'\r\n' if sys.platform.startswith('win') else u'\n'
        raw_line = (line_u + eol_u).encode('utf-8', 'replace')
        with open(log_path, 'ab') as fp:
            fp.write(raw_line)

        echo_con = bool(DEBUG_LOG_CONSOLE) or (level in ('ERROR', 'WARN'))
        if echo_con and npp_ref is not None and hasattr(npp_ref, 'console'):
            con = getattr(npp_ref, 'console', None)
            write_fn = getattr(con, 'writeError', None) if level == 'ERROR' else getattr(con, 'write', None)
            if write_fn is None:
                write_fn = getattr(con, 'write', None)
            if write_fn is not None:
                try:
                    write_fn(_to_utf8_arg(u'[messenger_theme] ' + line_u + u'\n'))
                except Exception:
                    pass
    except Exception:
        pass
    finally:
        _LOG_STATE['in_log'] = False


def _log_exception(where, exc=None, npp_mod=None, throttle_sec=5.0, **fields):
    """예외 타입·메시지·트레이스백을 중복 폭주 억제(throttle)와 함께 로그에 남깁니다."""
    if not DEBUG_LOG:
        return
    try:
        if exc is None:
            exc = sys.exc_info()[1]
        exc_type = type(exc).__name__ if exc is not None else 'UnknownError'
        exc_msg = _safe_exc_unicode(exc) if exc is not None else u''
        dedup_key = (where, exc_type, exc_msg)
        now = time.time()
        dedup_map = _LOG_STATE['err_dedup']
        prev = dedup_map.get(dedup_key)
        if prev is not None and throttle_sec > 0.0 and (now - prev[0]) < throttle_sec:
            dedup_map[dedup_key] = (prev[0], prev[1] + 1)
            return
        suppressed = 0
        if prev is not None and prev[1] > 0:
            suppressed = prev[1]
        dedup_map[dedup_key] = (now, 0)
        if len(dedup_map) > 256:
            dedup_map.clear()

        tb_lines = traceback.format_exc()
        tb_u = _to_unicode_text(tb_lines).strip()
        if suppressed:
            fields['suppressed_repeats'] = suppressed
        _debug_log(
            'ERROR',
            where,
            msg=u'%s: %s' % (_to_unicode_text(exc_type), exc_msg),
            npp_mod=npp_mod,
            traceback=tb_u,
            **fields
        )
    except Exception:
        pass


def _parse_npp_version(npp_mod):
    """Notepad++ 본체 버전(notepad.getVersion())을 정수 튜플(예: (8, 6, 5))로 반환합니다."""
    try:
        np = getattr(npp_mod, 'notepad', None)
        fn = getattr(np, 'getVersion', None)
        if fn is None:
            return None
        ver = fn()
        if isinstance(ver, (tuple, list)):
            return tuple(int(x) for x in ver if isinstance(x, _INT_TYPES))
    except Exception:
        pass
    return None


def _is_64bit_process():
    """현재 Notepad++/Python 프로세스가 64비트(x64/ARM64)인지 판별합니다."""
    try:
        return sys.maxsize > (1 << 32)
    except Exception:
        return False


def _has_unsafe_x64_gettextrange_abi(npp_mod, ed=None):
    """PythonScript < 2.0(32비트 long Sci_PositionCR) + 64비트 Notepad++ >= 8.3(64비트 intptr_t) 조합의 크래시 위험을 감지합니다."""
    if not _is_64bit_process():
        return False
    if ed is not None and getattr(ed, 'getTextRangeFull', None) is not None:
        return False
    ps_ver = _parse_ps_version(npp_mod)
    if ps_ver is None or ps_ver[0] >= 2:
        return False
    npp_ver = _parse_npp_version(npp_mod)
    if npp_ver is not None and len(npp_ver) >= 2 and (npp_ver[0], npp_ver[1]) < (8, 3):
        return False
    return True


def _collect_env_diagnostics(npp_mod=None):
    """사내 환경 디버깅을 위해 Notepad++·PythonScript·에디터·설정 상태를 딕셔너리로 수집합니다."""
    npp_ref = _resolve_npp_mod_optional(npp_mod)
    info = {
        'script_version': '2.4.2',
        'schema_version': _CTRL_SCHEMA_VERSION,
        'python_version': sys.version.replace('\r', ' ').replace('\n', ' '),
        'platform': sys.platform,
        'arch_bits': 64 if _is_64bit_process() else 32,
        'log_path': get_debug_log_path(npp_ref),
        'reveal_mode': REVEAL_MODE,
        'warn_missing_space': bool(WARN_MISSING_SPACE),
        'allow_multiline': bool(ALLOW_MULTILINE),
        'permanent_delete_markers': bool(PERMANENT_DELETE_MARKERS),
        'debug_log_verbose': bool(DEBUG_LOG_VERBOSE),
        'debug_log_console': bool(DEBUG_LOG_CONSOLE),
    }
    if npp_ref is not None and hasattr(npp_ref, 'notepad'):
        np = npp_ref.notepad
        info['ps_version'] = _parse_ps_version(npp_ref)
        info['npp_version'] = _parse_npp_version(npp_ref)
        info['ps_messagebox_ansi'] = _ps_messagebox_uses_ansi(npp_ref)
        try:
            info['buf_id'] = np.getCurrentBufferID()
        except Exception:
            pass
        try:
            info['lang_type'] = int(np.getLangType())
        except Exception:
            pass
        try:
            if hasattr(np, 'getCurrentView'):
                info['current_view'] = int(np.getCurrentView())
        except Exception:
            pass
        try:
            cur_fn = getattr(np, 'getCurrentFilename', None)
            if cur_fn is not None:
                raw_fn = _to_unicode_text(cur_fn())
                info['file_ext'] = os.path.splitext(raw_fn)[1]
        except Exception:
            pass
        ed = getattr(npp_ref, 'editor', None)
        if ed is not None:
            info['has_getTextRangeFull'] = hasattr(ed, 'getTextRangeFull')
            info['has_getTextRange'] = hasattr(ed, 'getTextRange')
            info['unsafe_x64_gettextrange'] = _has_unsafe_x64_gettextrange_abi(npp_ref, ed)
            for k, m_nm in (
                ('codepage', 'getCodePage'),
                ('doc_len', 'getLength'),
                ('line_count', 'getLineCount'),
                ('caret_pos', 'getCurrentPos'),
                ('sel_start', 'getSelectionStart'),
                ('sel_end', 'getSelectionEnd'),
                ('lexer', 'getLexer'),
                ('read_only', 'getReadOnly'),
            ):
                fn = getattr(ed, m_nm, None)
                if fn is not None:
                    try:
                        info[k] = fn()
                    except Exception as exc:
                        info[k + '_err'] = _safe_exc_unicode(exc)
            try:
                info['theme_colors'] = _detect_theme_colors(ed, npp_notepad=np)
            except Exception as exc:
                info['theme_colors_err'] = _safe_exc_unicode(exc)
        ctrl = getattr(np, '_messenger_theme_ctrl', None)
        if ctrl is not None:
            info['ctrl_enabled'] = getattr(ctrl, 'enabled', None)
            info['ctrl_update_cb'] = getattr(ctrl, '_update_cb_registered', None)
            info['ctrl_buffer_cb'] = getattr(ctrl, '_buffer_cb_registered', None)
            info['ctrl_styled_bufs'] = len(getattr(ctrl, '_styled_buffers', ()))
            info['ctrl_opted_in_bufs'] = len(getattr(ctrl, '_opted_in_buffers', ()))
            info['ctrl_line_cache_views'] = len(getattr(ctrl, '_line_cache', {}))
            info['ctrl_warn_indic_id'] = getattr(ctrl, '_warn_indic_id', None)
    return info


def _log_boot_diagnostics_once(npp_mod=None):
    """세션 최초 활성화 시 Notepad++/PythonScript 환경 진단 정보를 1회 자동 기록합니다."""
    if _LOG_STATE.get('boot_logged'):
        return
    _LOG_STATE['boot_logged'] = True
    snap = _collect_env_diagnostics(npp_mod=npp_mod)
    _debug_log('INFO', 'session.boot_diagnostics', npp_mod=npp_mod, **snap)


def set_debug_log(enabled=True, verbose=False, echo_console=None, include_text=None):
    """런타임 중 파일·콘솔 디버그 로깅 옵션(상세 추적·콘솔 출력 여부)을 즉시 변경합니다."""
    global DEBUG_LOG, DEBUG_LOG_VERBOSE, DEBUG_LOG_CONSOLE, DEBUG_LOG_INCLUDE_TEXT
    DEBUG_LOG = bool(enabled)
    DEBUG_LOG_VERBOSE = bool(verbose)
    if echo_console is not None:
        DEBUG_LOG_CONSOLE = bool(echo_console)
    if include_text is not None:
        DEBUG_LOG_INCLUDE_TEXT = bool(include_text)
    path = get_debug_log_path()
    if DEBUG_LOG:
        _debug_log(
            'INFO',
            'debug.config_updated',
            enabled=DEBUG_LOG,
            verbose=DEBUG_LOG_VERBOSE,
            console=DEBUG_LOG_CONSOLE,
            include_text=DEBUG_LOG_INCLUDE_TEXT,
            path=path,
        )
    return path


def clear_debug_log(npp_mod=None):
    """현재 진단 로그 파일(.log 및 .log.1)을 비우고 새 헤더를 기록합니다."""
    npp_ref = _resolve_npp_mod_optional(npp_mod)
    log_path = get_debug_log_path(npp_ref)
    _LOG_STATE['err_dedup'].clear()
    for target in (log_path, log_path + u'.1'):
        if os.path.exists(target):
            try:
                os.remove(target)
            except Exception:
                try:
                    with open(target, 'wb') as fp:
                        fp.write(b'')
                except Exception:
                    pass
    _debug_log('INFO', 'debug.log_cleared', npp_mod=npp_ref, path=log_path)
    return log_path


def dump_diagnostics(npp_mod=None):
    """현재 Notepad++ 탭·뷰·버전·컨트롤러 상태 전체를 로그 파일과 콘솔에 즉시 덤프합니다."""
    npp_ref = _resolve_npp_mod_optional(npp_mod)
    if npp_ref is None:
        try:
            import Npp as npp_ref
            _LOG_STATE['npp_mod'] = npp_ref
        except ImportError:
            npp_ref = None
    snap = _collect_env_diagnostics(npp_mod=npp_ref)
    prev_enabled = DEBUG_LOG
    prev_console = DEBUG_LOG_CONSOLE
    try:
        globals()['DEBUG_LOG'] = True
        globals()['DEBUG_LOG_CONSOLE'] = True
        _debug_log('INFO', 'debug.dump_diagnostics', npp_mod=npp_ref, **snap)
    finally:
        globals()['DEBUG_LOG'] = prev_enabled
        globals()['DEBUG_LOG_CONSOLE'] = prev_console
    return snap


def open_debug_log(npp_mod=None):
    """진단 스냅샷을 1회 추가 기록한 뒤 Notepad++ 편집창의 새 탭으로 로그 파일을 바로 엽니다."""
    npp_ref = _resolve_npp_mod_optional(npp_mod)
    if npp_ref is None:
        try:
            import Npp as npp_ref
            _LOG_STATE['npp_mod'] = npp_ref
        except ImportError:
            npp_ref = None
    dump_diagnostics(npp_mod=npp_ref)
    log_path = get_debug_log_path(npp_ref)
    if npp_ref is not None and hasattr(npp_ref, 'notepad'):
        try:
            open_fn = getattr(npp_ref.notepad, 'open', None)
            if open_fn is not None:
                open_fn(_to_utf8_arg(log_path))
        except Exception as exc:
            _log_exception('debug.open_debug_log', exc, npp_mod=npp_ref, path=log_path)
    return log_path


def _codepage_to_encoding(codepage):
    """Scintilla 코드페이지 정수 ID(65001, 949, 932, 936, 950 등)를 Python 코덱 이름으로 매핑합니다."""
    if codepage == 65001:
        return 'utf-8'
    if codepage == 949:
        return 'cp949'
    if codepage == 0:
        return 'mbcs' if sys.platform.startswith('win') else 'utf-8'
    if isinstance(codepage, int) and codepage > 0:
        cand = 'cp%d' % codepage
        try:
            codecs.lookup(cand)
            return cand
        except LookupError:
            return 'utf-8'
    return 'utf-8'


def _get_text_range_fn(ed, npp_mod=None):
    """PythonScript 2.x/3.x 호환 바이트 범위 추출 콜러블(getTextRangeFull 우선·x64 ABI 보호 포함)을 반환합니다."""
    raw_full = getattr(ed, 'getTextRangeFull', None)
    if raw_full is not None:
        raw_fn = raw_full
    else:
        npp_ref = _resolve_npp_mod_optional(npp_mod)
        if _has_unsafe_x64_gettextrange_abi(npp_ref, ed):
            if not _LOG_STATE.get('abi_warned'):
                _LOG_STATE['abi_warned'] = True
                _debug_log(
                    'WARN',
                    'abi.gettextrange_x64_fallback',
                    u'PythonScript < 2.0 on 64-bit Notepad++ >= 8.3 detected; bypassing editor.getTextRange to prevent Sci_TextRange ABI crash',
                    npp_mod=npp_ref,
                )
            if not hasattr(ed, 'getText'):
                return None

            def _slice_via_gettext(start, end):
                """구버전 PythonScript 1.5.x x64 환경에서 getText() 바이트 슬라이스로 안전 폴백합니다."""
                try:
                    s_i = max(0, int(start))
                    e_i = max(s_i, int(end))
                    cp_now = ed.getCodePage() if hasattr(ed, 'getCodePage') else 65001
                    raw_all = to_buffer_bytes(ed.getText(), codepage=cp_now)
                    sliced = raw_all[s_i:e_i]
                    return sliced if PY2 else from_buffer_bytes(sliced, codepage=cp_now)
                except Exception as exc:
                    _log_exception('editor.slice_via_gettext', exc, start=start, end=end)
                    return b'' if PY2 else ''

            return _slice_via_gettext
        raw_fn = getattr(ed, 'getTextRange', None)

    if raw_fn is None:
        return None

    def _safe_text_range(start, end):
        """멀티바이트 경계 절단 UnicodeError를 빈 문자열로 흡수하여 안전하게 범위를 반환합니다."""
        # PythonScript 3.x의 GetTextRangeFull은 boost::python::str(char*) = 엄격 UTF-8 디코딩으로 문자열을 만들므로
        # 기호 탐색용 임의 바이트 범위가 한글(3바이트)·이모지(4바이트) 중간을 자르면 UnicodeDecodeError가 발생합니다.
        # 이런 범위는 ASCII 기호 토큰과 절대 일치할 수 없으므로 빈 문자열로 취급합니다 (Py2는 원시 bytes라 영향 없음).
        try:
            return raw_fn(start, end)
        except UnicodeError:
            return ''
        except Exception as exc:
            _log_exception('editor.getTextRange', exc, start=start, end=end)
            return b'' if PY2 else ''

    return _safe_text_range


def _select_range(ed, start_pos, end_pos):
    """앵커와 캐럿 오프셋을 지정해 Scintilla 단일 선택 영역을 설정합니다."""
    if start_pos == end_pos and hasattr(ed, 'setEmptySelection'):
        ed.setEmptySelection(start_pos)
        return
    if hasattr(ed, 'setSel'):
        ed.setSel(start_pos, end_pos)
    elif hasattr(ed, 'setSelection'):
        ed.setSelection(end_pos, start_pos)


def _allocate_warn_indicator(npp_mod, fallback=INDIC_SPACE_WARN_FALLBACK):
    """Notepad++ 예약 인디케이터와 충돌하지 않는 공백 누락 경고용 인디케이터 슬롯을 할당합니다."""
    if npp_mod is not None and hasattr(npp_mod, 'notepad'):
        try:
            alloc = getattr(npp_mod.notepad, 'allocateIndicator', None)
            if alloc is not None:
                res = alloc(1)
                if isinstance(res, int) and res >= 0:
                    return res
                if isinstance(res, (tuple, list)) and res and isinstance(res[0], int):
                    return res[0]
        except Exception:
            pass
    return fallback


# ===========================================================================
# WCAG 2.1 상대 휘도(Relative Luminance) 및 동적 명도 대비(>= 4.5:1) 보정 엔진
# ===========================================================================
def _srgb_channel_to_linear(channel_8bit):
    """0~255 sRGB 단일 채널 값을 WCAG 상대 휘도 계산용 선형 광도로 변환합니다."""
    x = max(0.0, min(255.0, float(channel_8bit))) / 255.0
    if x <= 0.04045:
        return x / 12.92
    return ((x + 0.055) / 1.055) ** 2.4


def wcag_relative_luminance(rgb):
    """WCAG 2.1 표준에 따라 sRGB (R, G, B) 튜플의 상대 휘도(0.0 ~ 1.0)를 계산합니다."""
    return (
        0.2126 * _srgb_channel_to_linear(rgb[0])
        + 0.7152 * _srgb_channel_to_linear(rgb[1])
        + 0.0722 * _srgb_channel_to_linear(rgb[2])
    )


def wcag_contrast_ratio(rgb1, rgb2):
    """두 sRGB (R, G, B) 색상 간의 WCAG 2.1 명도 대비율(1.0 ~ 21.0)을 반환합니다."""
    l1 = wcag_relative_luminance(rgb1)
    l2 = wcag_relative_luminance(rgb2)
    hi = l1 if l1 >= l2 else l2
    lo = l2 if l1 >= l2 else l1
    return (hi + 0.05) / (lo + 0.05)


def ensure_wcag_contrast(fg_rgb, bg_rgb, min_ratio=4.5):
    """
    Solarized Light, Zenburn, Obsidian, 중간 회색(#808080) 등 어떤 배경 테마에서도
    WCAG 2.1 AA 명도 대비(기본 4.5:1) 이상을 수학적으로 보장하도록 색상을 미세 보정합니다.
    """
    if wcag_contrast_ratio(fg_rgb, bg_rgb) >= min_ratio:
        return fg_rgb

    bg_lum = wcag_relative_luminance(bg_rgb)
    # (L_white + 0.05)/(L_bg + 0.05) == (L_bg + 0.05)/(L_black + 0.05) 교차점: sqrt(1.05*0.05) - 0.05 = 0.17912878
    prefer_white = (bg_lum < 0.1791287847)
    anchors = ((255, 255, 255), (0, 0, 0)) if prefer_white else ((0, 0, 0), (255, 255, 255))

    # 어두운 방향 보정 시 부채꼴(비주류 채널)을 먼저 0으로 낮춰 중간 회색(#808080)에서도 파랑/빨강 순수 채도 차이를 극대화
    saturated_start = fg_rgb
    if anchors[0] == (0, 0, 0):
        max_c = max(fg_rgb[0], fg_rgb[1], fg_rgb[2])
        if max_c > 0:
            pure_hue = (
                fg_rgb[0] if fg_rgb[0] == max_c else int(round(fg_rgb[0] * 0.35)),
                fg_rgb[1] if fg_rgb[1] == max_c else int(round(fg_rgb[1] * 0.35)),
                fg_rgb[2] if fg_rgb[2] == max_c else int(round(fg_rgb[2] * 0.35)),
            )
            if wcag_contrast_ratio(pure_hue, bg_rgb) >= min_ratio:
                lo_s, hi_s, best_s = 0.0, 1.0, pure_hue
                for _ in range(18):
                    mid_s = 0.5 * (lo_s + hi_s)
                    cand_s = (
                        int(round(fg_rgb[0] + (pure_hue[0] - fg_rgb[0]) * mid_s)),
                        int(round(fg_rgb[1] + (pure_hue[1] - fg_rgb[1]) * mid_s)),
                        int(round(fg_rgb[2] + (pure_hue[2] - fg_rgb[2]) * mid_s)),
                    )
                    if wcag_contrast_ratio(cand_s, bg_rgb) >= min_ratio:
                        best_s, hi_s = cand_s, mid_s
                    else:
                        lo_s = mid_s
                return best_s
            saturated_start = pure_hue

    for anchor in anchors:
        if wcag_contrast_ratio(anchor, bg_rgb) < min_ratio:
            continue
        start_rgb = saturated_start if anchor == (0, 0, 0) else fg_rgb
        lo_t = 0.0
        hi_t = 1.0
        best = anchor
        for _ in range(18):
            mid_t = 0.5 * (lo_t + hi_t)
            cand = (
                int(round(start_rgb[0] + (anchor[0] - start_rgb[0]) * mid_t)),
                int(round(start_rgb[1] + (anchor[1] - start_rgb[1]) * mid_t)),
                int(round(start_rgb[2] + (anchor[2] - start_rgb[2]) * mid_t)),
            )
            if wcag_contrast_ratio(cand, bg_rgb) >= min_ratio:
                best = cand
                hi_t = mid_t
            else:
                lo_t = mid_t
        return best

    return anchors[0]


# ===========================================================================
# 바이트 단위 공백 · 토큰 · 중첩 파서
# ===========================================================================
_DBCS_CODEPAGES = (949, 932, 936, 950)


def _dbcs_char_len_at(raw, pos, seg_end, codepage):
    """CJK 2바이트 코드페이지(CP949, Shift-JIS 932, GBK 936, Big5 950)의 선행·후행 바이트 쌍 길이를 반환합니다."""
    if pos + 1 >= seg_end:
        return 1
    b0 = ord(raw[pos:pos + 1])
    if b0 < 0x81:
        return 1
    b1 = ord(raw[pos + 1:pos + 2])
    if codepage == 949:
        is_trail_949 = (0x41 <= b1 <= 0x5A) or (0x61 <= b1 <= 0x7A) or (0x81 <= b1 <= 0xFE)
        if (0x81 <= b0 <= 0xFE) and is_trail_949:
            return 2
    elif codepage == 932:
        is_lead_932 = (0x81 <= b0 <= 0x9F) or (0xE0 <= b0 <= 0xFC)
        is_trail_932 = (0x40 <= b1 <= 0x7E) or (0x80 <= b1 <= 0xFC)
        if is_lead_932 and is_trail_932:
            return 2
    elif codepage == 936:
        is_trail_936 = (0x40 <= b1 <= 0x7E) or (0x80 <= b1 <= 0xFE)
        if (0x81 <= b0 <= 0xFE) and is_trail_936:
            return 2
    elif codepage == 950:
        is_trail_950 = (0x40 <= b1 <= 0x7E) or (0xA1 <= b1 <= 0xFE)
        if (0x81 <= b0 <= 0xFE) and is_trail_950:
            return 2
    return 1


def _char_len_at(raw, pos, seg_end, codepage=65001):
    """현재 버퍼 코드페이지 기준으로 pos 위치의 단일 문자 바이트 길이(1~4)를 반환합니다."""
    if pos >= seg_end:
        return 0
    if codepage in _DBCS_CODEPAGES:
        return _dbcs_char_len_at(raw, pos, seg_end, codepage)
    b0 = ord(raw[pos:pos + 1])
    if b0 < 0x80:
        return 1
    if codepage in (65001, 0, None):
        if 0xC2 <= b0 <= 0xDF and pos + 2 <= seg_end:
            if 0x80 <= ord(raw[pos + 1:pos + 2]) <= 0xBF:
                return 2
        elif 0xE0 <= b0 <= 0xEF and pos + 3 <= seg_end:
            b1 = ord(raw[pos + 1:pos + 2])
            b2 = ord(raw[pos + 2:pos + 3])
            if (0x80 <= b1 <= 0xBF) and (0x80 <= b2 <= 0xBF):
                return 3
        elif 0xF0 <= b0 <= 0xF4 and pos + 4 <= seg_end:
            b1 = ord(raw[pos + 1:pos + 2])
            b2 = ord(raw[pos + 2:pos + 3])
            b3 = ord(raw[pos + 3:pos + 4])
            if (0x80 <= b1 <= 0xBF) and (0x80 <= b2 <= 0xBF) and (0x80 <= b3 <= 0xBF):
                return 4
    return 1


def _hspace_len_at(raw, pos, seg_end, codepage=65001):
    """지정 바이트 오프셋에서 시작하는 수평 공백(ASCII·NBSP·UTF-8/CP949 전각 공백)의 바이트 길이를 반환합니다."""
    if pos >= seg_end:
        return 0
    ch = raw[pos:pos + 1]
    if ch == B_SPACE or ch == B_TAB:
        return 1
    if codepage == 65001:
        if ch == b'\xc2' and pos + 2 <= seg_end and raw[pos:pos + 2] == B_NBSP_UTF8:
            return 2
        if ch == b'\xe3' and pos + 3 <= seg_end and raw[pos:pos + 3] == B_IDEO_SPACE_UTF8:
            return 3
    elif codepage == 949:
        if ch == b'\xa1' and pos + 2 <= seg_end and raw[pos:pos + 2] == B_IDEO_SPACE_CP949:
            return 2
    return 0


def _hspace_len_ending_at(raw, end_pos, seg_start, codepage=65001):
    """지정 바이트 오프셋 직전에 끝나는 수평 공백의 바이트 길이를 역방향으로 계산합니다."""
    if end_pos <= seg_start:
        return 0
    prev1 = raw[end_pos - 1:end_pos]
    if prev1 == B_SPACE or prev1 == B_TAB:
        return 1
    if codepage == 65001:
        if end_pos - 2 >= seg_start and raw[end_pos - 2:end_pos] == B_NBSP_UTF8:
            return 2
        if end_pos - 3 >= seg_start and raw[end_pos - 3:end_pos] == B_IDEO_SPACE_UTF8:
            return 3
    elif codepage == 949:
        if end_pos - 2 >= seg_start and raw[end_pos - 2:end_pos] == B_IDEO_SPACE_CP949:
            return 2
    return 0


def _trim_hspace_bounds(raw, start, end, codepage=65001):
    """바이트 구간의 양끝 수평 공백을 제외한 내부 유효 시작·종료 오프셋 쌍을 반환합니다."""
    s = start
    while s < end:
        wl = _hspace_len_at(raw, s, end, codepage=codepage)
        if wl <= 0:
            break
        s += wl
    e = end
    while e > s:
        wl = _hspace_len_ending_at(raw, e, s, codepage=codepage)
        if wl <= 0:
            break
        e -= wl
    return s, e


def _is_whitespace_only(raw, start, end, codepage=65001):
    """지정 바이트 구간이 개행·수평 공백만으로 이루어져 있는지 판별합니다."""
    if start >= end:
        return True
    i = start
    while i < end:
        ws_len = _hspace_len_at(raw, i, end, codepage=codepage)
        if ws_len > 0:
            i += ws_len
            continue
        c = raw[i:i + 1]
        if c == B_CR or c == B_LF:
            i += 1
            continue
        return False
    return True


def to_buffer_bytes(text, codepage=65001):
    """유니코드 문자열 또는 바이트열을 Scintilla 버퍼 코드페이지에 맞는 원시 bytes로 변환합니다."""
    if PY2:
        if isinstance(text, bytes):
            return text
        return text.encode(_codepage_to_encoding(codepage), 'replace')
    if isinstance(text, bytes):
        return text
    return text.encode(_codepage_to_encoding(codepage), 'replace')


def from_buffer_bytes(raw_bytes, codepage=65001):
    """Scintilla 원시 bytes를 Python 런타임(Py2 bytes / Py3 str) 텍스트 타입으로 복원합니다."""
    if PY2:
        return raw_bytes
    if not isinstance(raw_bytes, bytes):
        return raw_bytes
    return raw_bytes.decode(_codepage_to_encoding(codepage), 'replace')


def _is_protected_inner_star_literal(raw, star_pos, run_end, seg_end, codepage, open_stack):
    """괄호 스팬 내부의 단독 별표 리터럴('**(( ** ))**')이 바깥 볼드를 조기 닫지 않도록 판별합니다."""
    top_kind, _, top_oe = open_stack[-1][:3]
    if top_kind not in ('PAREN2', 'PAREN3', 'BRACK2', 'BRACK3'):
        return False
    if not _is_whitespace_only(raw, top_oe, star_pos, codepage=codepage):
        return False
    ws_after_star = _hspace_len_at(raw, run_end, seg_end, codepage=codepage)
    if ws_after_star <= 0:
        return False
    p_af = run_end + ws_after_star
    while p_af < seg_end:
        step_ws = _hspace_len_at(raw, p_af, seg_end, codepage=codepage)
        if step_ws <= 0:
            break
        p_af += step_ws
    need_close = B_RP2 if top_kind in ('PAREN2', 'PAREN3') else B_RB2
    return raw[p_af:p_af + 2] == need_close


def _consume_star_token(raw, i, seg_start, seg_end, codepage, open_stack, matched_spans):
    """연속 별표('**' 이상) 토큰을 소비하여 볼드 스팬을 매칭하거나 열림 스택에 기록합니다."""
    run_end = i
    while run_end < seg_end and raw[run_end:run_end + 1] == b'*':
        run_end += 1
    run_len = run_end - i

    found_idx = -1
    for idx in range(len(open_stack) - 1, -1, -1):
        if open_stack[idx][0] == 'STAR2':
            found_idx = idx
            break

    if found_idx != -1 and found_idx < len(open_stack) - 1:
        if _is_protected_inner_star_literal(raw, i, run_end, seg_end, codepage, open_stack):
            return run_end

    if found_idx != -1:
        tok_tuple = open_stack[found_idx]
        o_start, o_end = tok_tuple[1], tok_tuple[2]
        open_run_len = tok_tuple[3] if len(tok_tuple) > 3 else 2
        consume_extra = min(run_len - 2, max(0, open_run_len - 2))
        del open_stack[found_idx:]
        if not _is_whitespace_only(raw, o_end, i, codepage=codepage):
            matched_spans.append((o_start, o_end, i, i + 2, FLAG_BOLD))
        return i + 2 + consume_extra

    if run_len >= 4:
        prev_ws = (i == seg_start) or (
            _hspace_len_ending_at(raw, i, seg_start, codepage=codepage) > 0
        ) or (raw[i - 1:i] in (B_CR, B_LF))
        next_ws = (run_end == seg_end) or (
            _hspace_len_at(raw, run_end, seg_end, codepage=codepage) > 0
        ) or (raw[run_end:run_end + 1] in (B_CR, B_LF))
        if prev_ws and next_ws:
            return run_end

    open_stack.append(('STAR2', run_end - 2, run_end, run_len))
    return run_end


def _push_bracket_open_token(raw, i, seg_end, codepage, open_byte, kind2, kind3, open_stack):
    """여는 괄호 클러스터('((', '(((', '[[', '[[[')와 직후 필수 공백을 검사해 스택에 추가합니다."""
    run_end = i
    while run_end < seg_end and raw[run_end:run_end + 1] == open_byte:
        run_end += 1
    run_len = run_end - i
    ws_len = _hspace_len_at(raw, run_end, seg_end, codepage=codepage)
    if ws_len > 0:
        if run_len >= 3:
            open_stack.append((kind3, run_end - 3, run_end + ws_len))
        else:
            open_stack.append((kind2, run_end - 2, run_end + ws_len))
        return run_end + ws_len
    return run_end


def _try_close_bracket_token(raw, ws_bounds, codepage, close_spec, open_stack, matched_spans):
    """공백 직후 닫는 괄호 클러스터('))', ')))', ']]', ']]]')를 스택과 매칭하고 다음 오프셋(실패 시 -1)을 반환합니다."""
    ws_start, after_ws, seg_end = ws_bounds
    close2, close3, kind2, kind3, color_flag = close_spec
    if after_ws + 2 > seg_end or raw[after_ws:after_ws + 2] != close2:
        return -1
    has_close3 = (after_ws + 3 <= seg_end and raw[after_ws:after_ws + 3] == close3)
    found_idx = -1
    close_cnt = 0
    downgrade_open = False

    if has_close3:
        for idx in range(len(open_stack) - 1, -1, -1):
            kind = open_stack[idx][0]
            if kind == kind3:
                found_idx, close_cnt = idx, 3
                break
            if kind == kind2:
                found_idx, close_cnt = idx, 2
                break
    else:
        for idx in range(len(open_stack) - 1, -1, -1):
            kind = open_stack[idx][0]
            if kind == kind2:
                found_idx, close_cnt = idx, 2
                break
            if kind == kind3:
                found_idx, close_cnt, downgrade_open = idx, 2, True
                break

    if found_idx == -1:
        return -1
    kind, o_start, o_end = open_stack[found_idx][:3]
    if downgrade_open:
        o_start = o_start + 1
        flag = color_flag
    else:
        flag = (color_flag | FLAG_LARGE_UL) if (kind == kind3 and close_cnt == 3) else color_flag

    c_end = after_ws + close_cnt
    del open_stack[found_idx:]
    if not _is_whitespace_only(raw, o_end, ws_start, codepage=codepage):
        matched_spans.append((o_start, o_end, ws_start, c_end, flag))
    return c_end


def _parse_segment(raw, seg_start, seg_end, codepage=65001):
    """단일 줄 또는 세그먼트 바이트열을 스택 기반으로 파싱해 유효 강조 스팬 목록을 반환합니다."""
    seg_slice = raw[seg_start:seg_end]
    if (B_LP2 not in seg_slice) and (B_LB2 not in seg_slice) and (B_STAR2 not in seg_slice):
        return []

    open_stack = []
    matched_spans = []
    is_dbcs = (codepage in _DBCS_CODEPAGES)
    i = seg_start

    while i < seg_end:
        ch = raw[i:i + 1]
        if ch == b'*' and raw[i:i + 2] == B_STAR2:
            i = _consume_star_token(raw, i, seg_start, seg_end, codepage, open_stack, matched_spans)
            continue
        if ch == b'(' and raw[i:i + 2] == B_LP2:
            i = _push_bracket_open_token(raw, i, seg_end, codepage, b'(', 'PAREN2', 'PAREN3', open_stack)
            continue
        if ch == b'[' and raw[i:i + 2] == B_LB2:
            i = _push_bracket_open_token(raw, i, seg_end, codepage, b'[', 'BRACK2', 'BRACK3', open_stack)
            continue

        ws_len = _hspace_len_at(raw, i, seg_end, codepage=codepage)
        if ws_len > 0:
            ws_bounds = (i, i + ws_len, seg_end)
            next_p = _try_close_bracket_token(
                raw, ws_bounds, codepage, (B_RP2, B_RP3, 'PAREN2', 'PAREN3', FLAG_BLUE), open_stack, matched_spans
            )
            if next_p != -1:
                i = next_p
                continue
            next_b = _try_close_bracket_token(
                raw, ws_bounds, codepage, (B_RB2, B_RB3, 'BRACK2', 'BRACK3', FLAG_RED), open_stack, matched_spans
            )
            if next_b != -1:
                i = next_b
                continue

        if is_dbcs and ch >= b'\x81' and _dbcs_char_len_at(raw, i, seg_end, codepage) == 2:
            i += 2
            continue
        i += 1

    return matched_spans


def find_missing_space_warnings(raw, seg_start, seg_end, matched_spans, codepage=65001):
    """
    ((공백누락)), ((**볼드**)) 처럼 괄호 안쪽 필수 공백이 빠져 강조되지 않은 오타를 탐지합니다.
    (내부에 FLAG_BOLD만 성립한 ((**볼드**)) 케이스도 놓치지 않도록 괄호 스팬만 제외 필터링)
    """
    seg_slice = raw[seg_start:seg_end]
    if (B_LP2 not in seg_slice) and (B_LB2 not in seg_slice):
        return []

    scan_slice = seg_slice
    if codepage in _DBCS_CODEPAGES:
        # CJK 2바이트 문자 내부 트레일 바이트(0x5B, 0x5D)가 정규식 매치를 중간 절단하지 않도록 동일 길이(2바이트) 0xFEFE로 마스킹해 오탐 0건·정탐 100% 보장
        masked_parts = []
        p_dbcs = 0
        n_seg = len(seg_slice)
        while p_dbcs < n_seg:
            clen = _dbcs_char_len_at(seg_slice, p_dbcs, n_seg, codepage)
            if clen == 2:
                pair_b = seg_slice[p_dbcs:p_dbcs + 2]
                if codepage == 949 and pair_b == B_IDEO_SPACE_CP949:
                    masked_parts.append(pair_b)
                else:
                    masked_parts.append(b'\xfe\xfe')
                p_dbcs += 2
            else:
                masked_parts.append(seg_slice[p_dbcs:p_dbcs + 1])
                p_dbcs += 1
        scan_slice = b''.join(masked_parts)
        if (B_LP2 not in scan_slice) and (B_LB2 not in scan_slice):
            return []

    blue_ranges = [(s[0], s[3]) for s in matched_spans if (s[4] & FLAG_BLUE)]
    red_ranges = [(s[0], s[3]) for s in matched_spans if (s[4] & FLAG_RED)]
    warnings = []

    for regex, same_type_ranges in (
        (_MISSING_SPACE_PAREN_RE, blue_ranges),
        (_MISSING_SPACE_BRACK_RE, red_ranges),
    ):
        for m in regex.finditer(scan_slice):
            real_inner = seg_slice[m.start(2):m.end(2)]
            if _is_whitespace_only(real_inner, 0, len(real_inner), codepage=codepage):
                continue
            lead_ws = _hspace_len_at(real_inner, 0, len(real_inner), codepage=codepage)
            trail_ws = _hspace_len_ending_at(real_inner, len(real_inner), 0, codepage=codepage)
            if lead_ws > 0 and trail_ws > 0:
                continue

            # 실무 공지 내 JSON 배열([[1, 2]], [["A", "B"]]), 회계/TSV 숫자(((100))), SQL/수식(((a+b)), (((1+2)*3))),
            # C++11 어트리뷰트([[attribute]] void ...), 법령 조항(제12조((특례))) 및 계약 당사자([[갑]]과 [[을]]) 오탐 배제
            inner_trim = real_inner.strip()
            if _CODE_LITERAL_ARRAY_RE.match(inner_trim):
                continue
            if _SQL_BOOL_EXPR_RE.search(real_inner):
                continue
            if (
                _PURE_ASCII_MATH_EXPR_RE.match(inner_trim)
                and not _NATURAL_PROSE_WORD_GAP_RE.search(inner_trim)
                and _CODE_EXPR_OP_RE.search(inner_trim)
            ):
                continue
            prefix_b = seg_slice[:m.start()]
            suffix_b = seg_slice[m.end():]
            if regex is _MISSING_SPACE_BRACK_RE:
                if re.search(br'"[^"\r\n]*"\s*:\s*$', prefix_b):
                    continue
                if _CPP_ATTR_IDENT_RE.match(inner_trim) and _CPP_DECL_AFTER_RE.match(suffix_b):
                    continue
                if inner_trim in (
                    b'\xea\xb0\x91', b'\xec\x9d\x84', b'\xeb\xb3\x91', b'\xec\xa0\x95',
                    b'\xb0\xa9', b'\xc0\xbb', b'\xba\xb4', b'\xc1\xa4',
                ):
                    continue
            else:
                if re.search(br'(?:\xec\xa0\x9c|\xc1\xa6)\d+(?:\xec\xa1\xb0|\xed\x95\xad|\xed\x98\xb8|\xc1\xb6|\xc7\xd7|\xc8\xa3)$', prefix_b):
                    continue

            abs_s = seg_start + m.start()
            abs_e = seg_start + m.end()
            overlaps = False
            for st_s, st_e in same_type_ranges:
                if abs_s <= st_s and abs_e >= st_e:
                    overlaps = True
                    break
            if not overlaps and abs_e > abs_s:
                warnings.append((abs_s, abs_e - abs_s))

    return warnings


def _iter_lines(raw):
    """CRLF, LF, 단독 CR 개행을 모두 보존하며 줄 번호와 바이트 경계 튜플을 순차 생성합니다."""
    n = len(raw)
    pos = 0
    line_no = 0
    while pos < n:
        lf = raw.find(B_LF, pos)
        cr = raw.find(B_CR, pos)
        if cr != -1 and (lf == -1 or cr < lf):
            l_next = cr + 2 if (cr + 1 < n and raw[cr + 1:cr + 2] == B_LF) else cr + 1
            yield (line_no, pos, cr, l_next)
            pos = l_next
            line_no += 1
        elif lf != -1:
            yield (line_no, pos, lf, lf + 1)
            pos = lf + 1
            line_no += 1
        else:
            yield (line_no, pos, n, n)
            break


def _should_reveal_span(o_start, c_end, span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode):
    """REVEAL_MODE('smart'/'line'/'always'/'never')와 커서·선택 위치에 따라 기호 노출 여부를 판정합니다."""
    if reveal_mode == 'never':
        return False
    if reveal_mode == 'line':
        return (active_line >= 0) and (span_line == active_line)
    if caret_pos >= 0 and (o_start < caret_pos < c_end):
        return True
    if sel_start != sel_end:
        s_lo, s_hi = (sel_start, sel_end) if sel_start < sel_end else (sel_end, sel_start)
        if s_lo < c_end and s_hi > o_start:
            return True
    return False


def _fill_interval_flags_small(spans, pt_index, interval_flags, reveal_ctx):
    """32개 이하 소규모 스팬 구간에 대해 직접 순회로 인터벌 스타일 비트마스크를 채웁니다."""
    span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode = reveal_ctx
    for o_start, o_end, c_start, c_end, flag in spans:
        i_o_start, i_o_end = pt_index[o_start], pt_index[o_end]
        i_c_start, i_c_end = pt_index[c_start], pt_index[c_end]
        marker_flag = (
            FLAG_DIM_REVEAL
            if _should_reveal_span(o_start, c_end, span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode)
            else FLAG_HIDDEN
        )
        for k in range(i_o_start, i_o_end):
            interval_flags[k] = marker_flag
        for k in range(i_c_start, i_c_end):
            interval_flags[k] = marker_flag

        color_bits = flag & (FLAG_BLUE | FLAG_RED)
        addon_bits = flag & (FLAG_LARGE_UL | FLAG_BOLD)
        for k in range(i_o_end, i_c_start):
            cur = interval_flags[k]
            if cur == FLAG_HIDDEN or cur == FLAG_DIM_REVEAL:
                continue
            if color_bits:
                cur = (cur & ~(FLAG_BLUE | FLAG_RED)) | color_bits
            interval_flags[k] = cur | addon_bits


def _fill_interval_flags_sweep(spans, pt_index, num_intervals, interval_flags, reveal_ctx):
    """33개 이상 다중/심층 중첩 스팬에 대해 O(S + M) 차분 스윕으로 인터벌 스타일 비트마스크를 채웁니다."""
    span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode = reveal_ctx
    marker_at = [0] * num_intervals
    large_diff = [0] * (num_intervals + 1)
    bold_diff = [0] * (num_intervals + 1)
    color_push = [[] for _ in range(num_intervals + 1)]
    color_pop = [[] for _ in range(num_intervals + 1)]

    for sp_idx, (o_start, o_end, c_start, c_end, flag) in enumerate(spans):
        i_o_start, i_o_end = pt_index[o_start], pt_index[o_end]
        i_c_start, i_c_end = pt_index[c_start], pt_index[c_end]
        m_fl = (
            FLAG_DIM_REVEAL
            if _should_reveal_span(o_start, c_end, span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode)
            else FLAG_HIDDEN
        )
        for k in range(i_o_start, i_o_end):
            marker_at[k] = m_fl
        for k in range(i_c_start, i_c_end):
            marker_at[k] = m_fl
        if i_o_end < i_c_start:
            if flag & FLAG_LARGE_UL:
                large_diff[i_o_end] += 1
                large_diff[i_c_start] -= 1
            if flag & FLAG_BOLD:
                bold_diff[i_o_end] += 1
                bold_diff[i_c_start] -= 1
            c_bits = flag & (FLAG_BLUE | FLAG_RED)
            if c_bits:
                color_push[i_o_end].append((sp_idx, c_bits))
                color_pop[i_c_start].append(sp_idx)

    cur_large, cur_bold = 0, 0
    active_colors, color_order = {}, []
    for k in range(num_intervals):
        cur_large += large_diff[k]
        cur_bold += bold_diff[k]
        for dead_id in color_pop[k]:
            active_colors.pop(dead_id, None)
        for new_id, cb in color_push[k]:
            active_colors[new_id] = cb
            color_order.append(new_id)
        if marker_at[k]:
            interval_flags[k] = marker_at[k]
            continue
        while color_order and (color_order[-1] not in active_colors):
            color_order.pop()
        fl_k = active_colors[color_order[-1]] if color_order else FLAG_NONE
        if cur_large > 0:
            fl_k |= FLAG_LARGE_UL
        if cur_bold > 0:
            fl_k |= FLAG_BOLD
        interval_flags[k] = fl_k


def _spans_to_runs(seg_start, seg_end, spans, span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode):
    """파싱된 강조 스팬들을 Scintilla 연속 바이트 스타일 런(offset, length, style_id) 목록으로 변환합니다."""
    if seg_end <= seg_start:
        return []
    if not spans:
        return [(seg_start, seg_end - seg_start, STYLE_DEFAULT_TEXT)]

    spans.sort(key=lambda s: (s[0], -s[3]))
    cuts = set([seg_start, seg_end])
    for o_start, o_end, c_start, c_end, _ in spans:
        cuts.update((o_start, o_end, c_start, c_end))

    pts = sorted(cuts)
    pt_index = dict((val, idx) for idx, val in enumerate(pts))
    num_intervals = len(pts) - 1
    interval_flags = [FLAG_NONE] * num_intervals

    reveal_ctx = (span_line, active_line, caret_pos, sel_start, sel_end, reveal_mode)
    if len(spans) <= 32:
        _fill_interval_flags_small(spans, pt_index, interval_flags, reveal_ctx)
    else:
        _fill_interval_flags_sweep(spans, pt_index, num_intervals, interval_flags, reveal_ctx)

    runs = []
    for k in range(num_intervals):
        s_pos, e_pos = pts[k], pts[k + 1]
        seg_len = e_pos - s_pos
        if seg_len <= 0:
            continue
        st_id = BITMASK_TO_STYLE.get(interval_flags[k], STYLE_DEFAULT_TEXT)
        if runs and runs[-1][2] == st_id and (runs[-1][0] + runs[-1][1] == s_pos):
            prev_s, prev_l, _ = runs[-1]
            runs[-1] = (prev_s, prev_l + seg_len, st_id)
        else:
            runs.append((s_pos, seg_len, st_id))
    return runs


def parse_runs(
    raw,
    multiline=False,
    active_line=-1,
    reveal_active_line=False,
    reveal_mode=None,
    caret_pos=-1,
    sel_start=-1,
    sel_end=-1,
    codepage=65001,
):
    """원시 버퍼 바이트열을 파싱하여 (시작 바이트, 바이트 길이, Scintilla 스타일 ID) 런 목록을 반환합니다."""
    n = len(raw)
    if n == 0:
        return []

    if reveal_mode is None:
        reveal_mode = 'line' if reveal_active_line else 'never'

    if (B_LP2 not in raw) and (B_LB2 not in raw) and (B_STAR2 not in raw):
        return [(0, n, STYLE_DEFAULT_TEXT)]

    if multiline:
        spans = _parse_segment(raw, 0, n, codepage=codepage)
        eff_mode = 'smart' if reveal_mode == 'line' else reveal_mode
        return _spans_to_runs(0, n, spans, 0, active_line, caret_pos, sel_start, sel_end, eff_mode)

    merged_runs = []
    for line_no, l_start, l_content_end, l_next in _iter_lines(raw):
        spans = (
            _parse_segment(raw, l_start, l_content_end, codepage=codepage)
            if l_content_end > l_start
            else []
        )
        line_runs = _spans_to_runs(
            l_start,
            l_next,
            spans,
            line_no,
            active_line,
            caret_pos,
            sel_start,
            sel_end,
            reveal_mode,
        )
        for s_pos, seg_len, st_id in line_runs:
            if merged_runs and merged_runs[-1][2] == st_id and (merged_runs[-1][0] + merged_runs[-1][1] == s_pos):
                ps, pl, _ = merged_runs[-1]
                merged_runs[-1] = (ps, pl + seg_len, st_id)
            else:
                merged_runs.append((s_pos, seg_len, st_id))

    return merged_runs


def build_stripped_bytes_and_runs(raw, multiline=False, codepage=65001):
    """유효한 사내메신저 강조 기호와 필수 구분 공백만 제거한 바이트열 및 재계산된 스타일 런을 반환합니다."""
    runs = parse_runs(raw, multiline=multiline, reveal_mode='never', codepage=codepage)
    chunks = []
    new_runs = []
    out_pos = 0

    for s_pos, length, st_id in runs:
        if st_id == STYLE_HIDDEN:
            continue
        piece = raw[s_pos:s_pos + length]
        chunks.append(piece)
        if new_runs and new_runs[-1][2] == st_id and (new_runs[-1][0] + new_runs[-1][1] == out_pos):
            ps, pl, _ = new_runs[-1]
            new_runs[-1] = (ps, pl + length, st_id)
        else:
            new_runs.append((out_pos, length, st_id))
        out_pos += length

    return b''.join(chunks), new_runs


def _map_offset_after_strip(raw, pos, multiline=False, codepage=65001):
    """기호 영구 삭제(PERMANENT_DELETE_MARKERS) 시 원본 바이트 오프셋을 삭제 후 오프셋으로 정확히 사상합니다."""
    if pos <= 0 or not raw:
        return 0
    runs = parse_runs(raw, multiline=multiline, reveal_mode='never', codepage=codepage)
    removed_before = 0
    for s_pos, length, st_id in runs:
        if s_pos >= pos:
            break
        if st_id == STYLE_HIDDEN:
            removed_before += max(0, min(pos, s_pos + length) - s_pos)
    return max(0, pos - removed_before)


def _detect_theme_colors(ed, npp_notepad=None):
    """현재 에디터의 기본 배경·전경 RGB와 다크 모드 여부 및 기본 폰트 메트릭을 감지합니다."""
    bg = None
    fg = None
    if npp_notepad is not None:
        try:
            bg = npp_notepad.getEditorDefaultBackgroundColor()
        except Exception:
            bg = None
        try:
            fg = npp_notepad.getEditorDefaultForegroundColor()
        except Exception:
            fg = None

    if not bg or len(bg) < 3:
        bg = ed.styleGetBack(32)
    if not bg or len(bg) < 3:
        bg = ed.styleGetBack(0) or (255, 255, 255)

    if not fg or len(fg) < 3:
        fg = ed.styleGetFore(32)
    if not fg or len(fg) < 3:
        fg = ed.styleGetFore(0) or (0, 0, 0)

    return bg, fg


def configure_scintilla_styles(ed, large_delta=LARGE_FONT_DELTA, npp_mod=None, warn_indic_id=None):
    """현재 에디터 배경·전경 테마를 감지하여 WCAG AA 대비가 보장된 커스텀 스타일(61~73)과 경고 인디케이터를 설정합니다."""
    npp_notepad = getattr(npp_mod, 'notepad', None) if npp_mod is not None else None
    bg, fg = _detect_theme_colors(ed, npp_notepad=npp_notepad)
    indic_id = INDIC_SPACE_WARN if warn_indic_id is None else warn_indic_id

    font_name = ed.styleGetFont(0)
    if isinstance(font_name, bytes) and not PY2:
        font_name = font_name.decode('utf-8', 'replace')
    if font_name:
        font_name = font_name.split('\x00')[0].strip()
    if not font_name:
        fallback_font = ed.styleGetFont(32)
        if isinstance(fallback_font, bytes) and not PY2:
            fallback_font = fallback_font.decode('utf-8', 'replace')
        font_name = (fallback_font or '').split('\x00')[0].strip() or 'Malgun Gothic'

    base_size = ed.styleGetSize(0)
    if not base_size or base_size <= 0:
        base_size = ed.styleGetSize(32)
    if not base_size or base_size <= 0:
        base_size = 10

    bg_lum = wcag_relative_luminance(bg)
    is_dark = (bg_lum < 0.1791287847)

    base_blue = DARK_BLUE_RGB if is_dark else LIGHT_BLUE_RGB
    base_red = DARK_RED_RGB if is_dark else LIGHT_RED_RGB
    base_dim = DARK_DIM_RGB if is_dark else LIGHT_DIM_RGB

    blue_rgb = ensure_wcag_contrast(base_blue, bg, min_ratio=4.5)
    red_rgb = ensure_wcag_contrast(base_red, bg, min_ratio=4.5)
    dim_rgb = ensure_wcag_contrast(base_dim, bg, min_ratio=4.5)
    warn_rgb = ensure_wcag_contrast(WARN_AMBER_RGB, bg, min_ratio=4.5)
    large_size = base_size + max(1, int(large_delta))

    for st in ALL_CUSTOM_STYLES:
        ed.styleSetFont(st, font_name)
        ed.styleSetBack(st, bg)
        ed.styleSetFore(st, fg)
        ed.styleSetSize(st, base_size)
        ed.styleSetBold(st, False)
        ed.styleSetUnderline(st, False)
        ed.styleSetVisible(st, True)

    for st in (STYLE_BLUE, STYLE_BLUE_LARGE_UL, STYLE_BLUE_BOLD, STYLE_BLUE_LARGE_UL_BOLD):
        ed.styleSetFore(st, blue_rgb)
    for st in (STYLE_RED, STYLE_RED_LARGE_UL, STYLE_RED_BOLD, STYLE_RED_LARGE_UL_BOLD):
        ed.styleSetFore(st, red_rgb)

    for st in (
        STYLE_BLUE_LARGE_UL,
        STYLE_RED_LARGE_UL,
        STYLE_BLUE_LARGE_UL_BOLD,
        STYLE_RED_LARGE_UL_BOLD,
        STYLE_LARGE_UL,
        STYLE_LARGE_UL_BOLD,
    ):
        ed.styleSetSize(st, large_size)
        ed.styleSetUnderline(st, True)

    for st in (
        STYLE_BOLD,
        STYLE_BLUE_BOLD,
        STYLE_RED_BOLD,
        STYLE_BLUE_LARGE_UL_BOLD,
        STYLE_RED_LARGE_UL_BOLD,
        STYLE_LARGE_UL_BOLD,
    ):
        ed.styleSetBold(st, True)

    ed.styleSetVisible(STYLE_HIDDEN, False)
    ed.styleSetFore(STYLE_DIM_MARKER, dim_rgb)
    ed.styleSetVisible(STYLE_DIM_MARKER, True)

    try:
        cur_desc = ed.getExtraDescent()
        if cur_desc < 2:
            ed.setExtraDescent(2)
        cur_asc = ed.getExtraAscent()
        if cur_asc < 1:
            ed.setExtraAscent(1)
    except Exception:
        pass

    try:
        ed.setCaretLineLayer(2)
        ed.setCaretLineBackAlpha(35)
    except Exception:
        pass

    if WARN_MISSING_SPACE:
        try:
            indic_dots = 10
            if npp_mod is not None and hasattr(npp_mod, 'INDICATORSTYLE'):
                indic_dots = getattr(npp_mod.INDICATORSTYLE, 'DOTS', 10)
            ed.indicSetStyle(indic_id, indic_dots)
            ed.indicSetFore(indic_id, warn_rgb)
            ed.indicSetAlpha(indic_id, 210)
        except Exception:
            pass


def apply_runs_to_editor(ed, runs):
    """계산된 (시작 바이트, 길이, 스타일 ID) 런 목록을 Scintilla 에디터 버퍼에 연속 적용합니다."""
    if not runs:
        return
    cur_end = None
    for s_pos, length, st_id in runs:
        if length <= 0:
            continue
        if cur_end != s_pos:
            ed.startStyling(s_pos, 0)
        ed.setStyling(length, st_id)
        cur_end = s_pos + length


def _restore_view_metrics(ed, orig_metrics=None):
    """뷰(HWND) 단위의 숨김 스타일 가시성과 줄 간격·캐럿 레이어 설정만 안전하게 원복합니다(타 언어 렉서 스타일 보존)."""
    try:
        ed.styleSetVisible(STYLE_HIDDEN, True)
    except Exception:
        pass
    if orig_metrics:
        try:
            if 'ascent' in orig_metrics:
                ed.setExtraAscent(orig_metrics['ascent'])
            if 'descent' in orig_metrics:
                ed.setExtraDescent(orig_metrics['descent'])
        except Exception:
            pass
        if 'caret_layer' in orig_metrics:
            try:
                ed.setCaretLineLayer(orig_metrics['caret_layer'])
            except Exception:
                pass
        if 'caret_alpha' in orig_metrics:
            try:
                ed.setCaretLineBackAlpha(orig_metrics['caret_alpha'])
            except Exception:
                pass


def clear_editor_styling(ed, orig_metrics=None, warn_indic_id=None):
    """숨김 스타일을 해제하고 전체 버퍼 스타일·인디케이터·줄 간격·캐럿 레이어 설정을 원상 복구합니다."""
    indic_id = INDIC_SPACE_WARN if warn_indic_id is None else warn_indic_id
    _restore_view_metrics(ed, orig_metrics=orig_metrics)
    doc_len = ed.getLength()
    if doc_len > 0:
        ed.startStyling(0, 0)
        ed.setStyling(doc_len, STYLE_DEFAULT_TEXT)
        try:
            ed.setIndicatorCurrent(indic_id)
            ed.indicatorClearRange(0, doc_len)
        except Exception:
            pass


# ===========================================================================
# 인코딩 보존 · 백업 · 원자적 파일 저장 기반 원클릭 자동 실행 등록기
# ===========================================================================
STARTUP_BLOCK = (
    u'\n# --- Notepad++ Messenger Theme Auto-Start ---\n'
    u'import os as _mt_os, sys as _mt_sys, traceback as _mt_tb\n'
    u'_mt_dir = _mt_os.path.dirname(_mt_os.path.abspath(__file__)) if "__file__" in globals() else _mt_os.getcwd()\n'
    u'if _mt_dir not in _mt_sys.path:\n'
    u'    _mt_sys.path.insert(0, _mt_dir)\n'
    u'try:\n'
    u'    import messenger_theme as _mt_mod\n'
    u'    _mt_mod.enable_messenger_theme()\n'
    u'except Exception:\n'
    u'    try:\n'
    u'        import Npp as _mt_npp\n'
    u'        _mt_npp.console.writeError("[messenger_theme startup error]\\n" + _mt_tb.format_exc())\n'
    u'    except Exception:\n'
    u'        pass\n'
    u'# --------------------------------------------\n'
)


def _read_text_preserve_encoding(fpath):
    """UTF-8-SIG, UTF-8, CP949 순으로 무손실 디코딩하여 (unicode_text, encoding_name, raw_bytes)를 반환."""
    with io.open(fpath, 'rb') as rf:
        raw_b = rf.read()
    for enc in ('utf-8-sig', 'utf-8', 'cp949'):
        # utf-8-sig 코덱은 BOM 없는 UTF-8도 성공적으로 디코딩하므로, 실제 BOM이 있을 때만 utf-8-sig로 판정해야
        # BOM 없던 startup.py / PythonScriptStartup.cnf 재저장 시 BOM이 새로 추가되는 오염을 막을 수 있습니다.
        if enc == 'utf-8-sig' and not raw_b.startswith(codecs.BOM_UTF8):
            continue
        try:
            return raw_b.decode(enc), enc, raw_b
        except UnicodeDecodeError:
            continue
    return None, None, raw_b


def _decode_ps_path(raw_path):
    """PythonScript 2.1(WcharMbcsConverter CP_UTF8) 경로 바이트열을 UTF-8 우선·MBCS 폴백으로 무손실 디코딩합니다."""
    if isinstance(raw_path, bytes):
        try:
            return raw_path.decode('utf-8')
        except UnicodeDecodeError:
            fallback_enc = 'cp949'
            if sys.platform.startswith('win'):
                try:
                    codecs.lookup('mbcs')
                    fallback_enc = 'mbcs'
                except LookupError:
                    fallback_enc = 'cp949'
            return raw_path.decode(fallback_enc, 'replace')
    return raw_path


def _coerce_exc_item_unicode(item):
    """예외 인자 단일 항목(unicode·bytes·정수 등)을 ASCII 인코딩 크래시 없이 유니코드로 변환합니다."""
    if type(item).__name__ == 'unicode':
        return item
    if isinstance(item, bytes):
        return _decode_ps_path(item)
    if (not PY2) and isinstance(item, str):
        return item
    return u'%s' % (item,)


def _safe_exc_unicode(exc):
    """한국어 Windows Py2.7 예외의 비-ASCII unicode 및 CP949 bytes 인자·경로를 손실 없이 유니코드로 변환합니다."""
    try:
        if isinstance(exc, bytes):
            return _decode_ps_path(exc)
        args = getattr(exc, 'args', ())
        fname = getattr(exc, 'filename', None)
        if args:
            parts = [_coerce_exc_item_unicode(a) for a in args if a is not None and a != '']
            msg_u = u': '.join(parts) if len(parts) > 1 else (parts[0] if parts else u'')
            if fname is not None:
                fn_u = _coerce_exc_item_unicode(fname)
                if fn_u and (fn_u not in msg_u):
                    msg_u = (msg_u + u': ' + fn_u) if msg_u else fn_u
            if msg_u:
                return msg_u
        return _decode_ps_path(str(exc)) if PY2 else str(exc)
    except Exception:
        try:
            return repr(exc).decode('ascii', 'replace') if PY2 else repr(exc)
        except Exception:
            return u'unknown error'


def _win32_replace_file(src_u, dst_u):
    """Windows 커널 MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) 원자적 교체 헬퍼."""
    if not sys.platform.startswith('win'):
        return False
    try:
        import ctypes
        kernel32 = getattr(getattr(ctypes, 'windll', None), 'kernel32', None)
        if kernel32 is None:
            return False
        move_fn = kernel32.MoveFileExW
        move_fn.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_uint]
        move_fn.restype = ctypes.c_int
        for delay_s in (0.02, 0.04, 0.08, 0.12, 0.0):
            if move_fn(src_u, dst_u, 0x1 | 0x8):
                return True
            if delay_s > 0.0:
                time.sleep(delay_s)
    except Exception:
        return False
    return False


def _atomic_write_text(fpath, text_u, encoding='utf-8'):
    # Windows에서 io.open(..., 'w') 기본 newline 변환이 기존 CRLF(\r\n)를 \r\r\n으로 이중 변환하여
    # PythonScriptStartup.cnf 의 ATSTARTUP/ITEM 파싱을 깨뜨리는 문제를 막기 위해 바이너리 모드로 직접 기록합니다.
    """임시 파일(.tmp) 바이너리 기록과 원자적 교체(os.replace/MoveFileExW)로 설정 파일을 안전하게 저장합니다."""
    fpath = _decode_ps_path(fpath)
    tmp_path = fpath + u'.tmp'
    raw_out = text_u if isinstance(text_u, bytes) else text_u.encode(encoding)
    if os.path.exists(tmp_path):
        try:
            os.remove(tmp_path)
        except Exception:
            pass
    try:
        with io.open(tmp_path, 'wb') as wf:
            wf.write(raw_out)
    except Exception:
        if os.path.exists(tmp_path):
            try:
                os.remove(tmp_path)
            except Exception:
                pass
        raise
    if hasattr(os, 'replace'):
        last_err = None
        for attempt in range(3):
            try:
                os.replace(tmp_path, fpath)
                return
            except Exception as exc:
                last_err = exc
                if attempt < 2 and sys.platform.startswith('win'):
                    time.sleep(0.03)
                else:
                    break
        if os.path.exists(tmp_path):
            try:
                os.remove(tmp_path)
            except Exception:
                pass
        raise last_err
    else:
        if _win32_replace_file(tmp_path, fpath):
            return
        swap_bak = fpath + u'.swap_bak'
        moved_orig = False
        try:
            if os.path.exists(fpath):
                if os.path.exists(swap_bak):
                    os.remove(swap_bak)
                os.rename(fpath, swap_bak)
                moved_orig = True
            os.rename(tmp_path, fpath)
            if moved_orig and os.path.exists(swap_bak):
                try:
                    os.remove(swap_bak)
                except Exception:
                    pass
        except Exception:
            restored = (not moved_orig) or os.path.exists(fpath)
            if moved_orig and (not os.path.exists(fpath)) and os.path.exists(swap_bak):
                for attempt in range(3):
                    try:
                        os.rename(swap_bak, fpath)
                        restored = True
                        break
                    except Exception:
                        if attempt < 2:
                            time.sleep(0.03)
            if restored and os.path.exists(tmp_path):
                try:
                    os.remove(tmp_path)
                except Exception:
                    pass
            raise


def maybe_prompt_auto_startup(npp_mod):
    """최초 수동 실행 시 startup.py 자동 실행 블록 추가 및 ATSTARTUP 설정 등록 여부를 사용자에게 안내·적용합니다."""
    if not AUTO_PROMPT_STARTUP:
        return
    try:
        cfg_dir = _decode_ps_path(npp_mod.notepad.getPluginConfigDir())
    except Exception as exc:
        _log_exception('startup.getPluginConfigDir', exc, npp_mod=npp_mod)
        return

    ps_cfg_dir = os.path.join(cfg_dir, u'PythonScript')
    scripts_dir = os.path.join(ps_cfg_dir, u'scripts')
    startup_py = os.path.join(scripts_dir, u'startup.py')
    decline_flag = os.path.join(ps_cfg_dir, u'.messenger_theme_no_prompt')
    cnf_path = os.path.join(cfg_dir, u'PythonScriptStartup.cnf')

    if os.path.exists(decline_flag):
        _debug_log('DEBUG', 'startup.skip_declined', npp_mod=npp_mod, flag=decline_flag)
        return

    existing_startup = u''
    startup_enc = 'utf-8'
    raw_startup = b''
    if os.path.exists(startup_py):
        try:
            existing_startup, startup_enc, raw_startup = _read_text_preserve_encoding(startup_py)
            if existing_startup is None:
                _debug_log('WARN', 'startup.encoding_unrecognized', npp_mod=npp_mod, path=startup_py)
                return
            if _STARTUP_IMPORT_RE.search(existing_startup):
                _debug_log('DEBUG', 'startup.already_registered', npp_mod=npp_mod, path=startup_py)
                return
        except Exception as exc:
            _log_exception('startup.read_startup_py', exc, npp_mod=npp_mod, path=startup_py)
            return

    if not hasattr(npp_mod, 'MESSAGEBOXFLAGS'):
        return

    mb = npp_mod.MESSAGEBOXFLAGS
    ans = _show_message_box(
        npp_mod,
        u'Notepad++ 실행 시 사내메신저 강조 테마를 자동으로 켤까요?\n'
        u'(나중에 해제: Python Script → Show Console에서 import messenger_theme; messenger_theme.uninstall_auto_startup(restore_lazy=True) 실행)\n\n'
        u'- [예(Yes)]: startup.py와 PythonScriptStartup.cnf(ATSTARTUP)를 .bak 백업 후 자동 등록 (재시작 후 적용)\n'
        u'- [아니오(No)]: 지금처럼 수동 실행만 사용 (.messenger_theme_no_prompt 생성, 다시 묻지 않음)',
        u'사내메신저 강조 테마 자동 실행 설정',
        mb.YESNO,
    )

    if ans == mb.RESULTNO:
        try:
            if not os.path.isdir(ps_cfg_dir):
                os.makedirs(ps_cfg_dir)
            _atomic_write_text(decline_flag, u'declined\n', encoding='utf-8')
            _debug_log('INFO', 'startup.declined', npp_mod=npp_mod, flag=decline_flag)
        except Exception as exc:
            _log_exception('startup.write_decline_flag', exc, npp_mod=npp_mod, flag=decline_flag)
        return

    if ans == mb.RESULTYES:
        try:
            # 0) 부분 커밋(startup.py만 수정되고 손상된 cnf에서 실패) 원천 차단을 위해 양쪽 파일 인코딩과 백업 쓰기 가능 여부를 선검증
            cnf_exists = os.path.exists(cnf_path)
            cnf_txt, cnf_enc, raw_cnf = (u'', 'utf-8', b'')
            if cnf_exists:
                cnf_txt, cnf_enc, raw_cnf = _read_text_preserve_encoding(cnf_path)
                if cnf_txt is None:
                    raise RuntimeError('PythonScriptStartup.cnf encoding detection failed')

            if not os.path.isdir(scripts_dir):
                os.makedirs(scripts_dir)

            # 기존 .bak 이 읽기 전용이면 원본 덮어쓰기 전에 예외를 발생시켜 두 파일 모두 무손실 상태로 중단
            if os.path.exists(startup_py):
                st_bak = startup_py + u'.bak'
                if os.path.exists(st_bak) and not os.access(st_bak, os.W_OK):
                    raise IOError('Backup file is read-only: ' + st_bak)
            need_cnf_write = (not cnf_exists) or (u'SETTING/STARTUP/LAZY' in cnf_txt) or (u'SETTING/STARTUP/ATSTARTUP' not in cnf_txt)
            if cnf_exists and need_cnf_write:
                cnf_bak = cnf_path + u'.bak'
                if os.path.exists(cnf_bak) and not os.access(cnf_bak, os.W_OK):
                    raise IOError('Backup file is read-only: ' + cnf_bak)

            # 1) startup.py 백업(원자적 교체) 및 기존 인코딩 보존 쓰기
            if os.path.exists(startup_py):
                _atomic_write_text(startup_py + u'.bak', raw_startup)
            blk_to_add = STARTUP_BLOCK.replace(u'\n', u'\r\n') if (u'\r\n' in existing_startup) else STARTUP_BLOCK
            new_startup = existing_startup + blk_to_add
            _atomic_write_text(startup_py, new_startup, encoding=(startup_enc or 'utf-8'))

            # 2) PythonScriptStartup.cnf 인코딩 무손실 보존 및 원자적 백업 후 ATSTARTUP 전환
            if cnf_exists:
                if u'SETTING/STARTUP/LAZY' in cnf_txt:
                    _atomic_write_text(cnf_path + u'.bak', raw_cnf)
                    cnf_txt = cnf_txt.replace(u'SETTING/STARTUP/LAZY', u'SETTING/STARTUP/ATSTARTUP')
                    _atomic_write_text(cnf_path, cnf_txt, encoding=cnf_enc)
                elif u'SETTING/STARTUP/ATSTARTUP' not in cnf_txt:
                    _atomic_write_text(cnf_path + u'.bak', raw_cnf)
                    c_sep = u'\n' if (cnf_txt and not cnf_txt.endswith(u'\n')) else u''
                    _atomic_write_text(cnf_path, cnf_txt + c_sep + u'SETTING/STARTUP/ATSTARTUP\n', encoding=cnf_enc)
            else:
                _atomic_write_text(cnf_path, u'SETTING/STARTUP/ATSTARTUP\n', encoding='utf-8')
            _debug_log(
                'INFO',
                'startup.registered',
                npp_mod=npp_mod,
                startup_py=startup_py,
                startup_enc=startup_enc,
                cnf_path=cnf_path,
                cnf_enc=cnf_enc,
            )
        except Exception as exc:
            _log_exception('startup.register_failed', exc, npp_mod=npp_mod, startup_py=startup_py, cnf_path=cnf_path)
            try:
                _show_message_box(
                    npp_mod,
                    u'자동 실행 등록에 실패했습니다. 기존 설정 파일은 변경되지 않았습니다.\n'
                    u'확인 사항: %s 폴더의 쓰기 권한, 기존 .bak 파일의 읽기 전용 속성, 설정 파일 인코딩을 점검해 주세요.\n'
                    u'[확인(OK)]: 이 안내 창을 닫습니다.\n\n상세: %s' % (ps_cfg_dir, _safe_exc_unicode(exc)),
                    u'사내메신저 강조 테마 등록 실패',
                    0,
                )
            except Exception as dlg_exc:
                _log_exception('startup.error_dialog_failed', dlg_exc, npp_mod=npp_mod)


# ===========================================================================
# Notepad++ 런타임 컨트롤러 (분할 뷰 · 다중 탭 지연 원복 · 콜백 해제 완벽 지원)
# ===========================================================================
class MessengerThemeController(object):
    """Notepad++ 분할 뷰(editor1/editor2), 탭 전환, O(1) 증분 스타일링 및 지연 원복 수명주기를 관리하는 컨트롤러."""
    _schema_version = _CTRL_SCHEMA_VERSION

    def __init__(self, npp_mod):
        """컨트롤러 상태, 2계층 라인 캐시, 버퍼 추적 집합 및 재진입 보호 플래그를 초기화합니다."""
        self.npp = npp_mod
        self.enabled = False
        self._update_cb_registered = False
        self._buffer_cb_registered = False
        self._is_styling = False
        self._is_mutating = False
        self._last_ui_cfg_sig = None
        self._configured_view_cfg = {}
        self._buf_hot_lines = {}
        self._last_active_slot = {}
        self._last_state = {}
        self._line_cache = {}
        self._line_parse_memo = {}
        self._line_parse_memo_order = []
        self._registered_ed_targets = []
        self._configured_views = set()
        self._opted_in_buffers = set()
        self._styled_buffers = set()
        self._styled_doc_ptrs = {}
        self._non_txt_buffers = set()
        self._orig_lang_types = {}
        self._orig_view_metrics = {}
        self._warn_indic_id = _allocate_warn_indicator(npp_mod, fallback=INDIC_SPACE_WARN_FALLBACK)
        self._last_toggle_ts = 0.0

    def _view_slot(self, view):
        """Boost.Python 프록시 id() 재사용 문제를 피하기 위해 결정론적 뷰 슬롯(0 또는 1)을 반환."""
        try:
            if view is self.npp.editor1:
                return 0
            if view is self.npp.editor2:
                return 1
            if hasattr(view, 'hwnd') and hasattr(self.npp.editor2, 'hwnd'):
                if view.hwnd == self.npp.editor2.hwnd:
                    return 1
                return 0
            if hasattr(self.npp.notepad, 'getCurrentView'):
                return int(self.npp.notepad.getCurrentView())
        except Exception:
            pass
        return 0

    def _is_target_buffer(self):
        """현재 버퍼가 자동 또는 수동 opt-in 강조 대상(.txt 또는 수동 활성화 탭)인지 확인합니다."""
        buf_id = self.npp.notepad.getCurrentBufferID()
        if buf_id in self._opted_in_buffers:
            return True
        return self.npp.notepad.getLangType() == self.npp.LANGTYPE.TXT

    def _save_orig_metrics(self, view):
        """테마 비활성화 시 원복할 뷰별 초기 스타일 가시성·인디케이터 메트릭을 백업합니다."""
        slot = self._view_slot(view)
        if slot in self._orig_view_metrics:
            return
        m = {}
        try:
            m['ascent'] = view.getExtraAscent()
            m['descent'] = view.getExtraDescent()
        except Exception:
            pass
        try:
            m['caret_layer'] = view.getCaretLineLayer()
        except Exception:
            pass
        try:
            m['caret_alpha'] = view.getCaretLineBackAlpha()
        except Exception:
            pass
        self._orig_view_metrics[slot] = m

    def _ensure_callbacks(self):
        """UPDATEUI 및 버퍼 이벤트 콜백을 중복 없이 1회만 등록합니다."""
        if not self._update_cb_registered:
            ed_ref = self.npp.editor
            ed_ref.callback(self.on_update_ui, [self.npp.SCINTILLANOTIFICATION.UPDATEUI])
            self._registered_ed_targets = [ed_ref]
            self._update_cb_registered = True
        if not self._buffer_cb_registered:
            notif = self.npp.NOTIFICATION
            events = [notif.BUFFERACTIVATED]
            for extra in ('LANGCHANGED', 'FILEOPENED', 'READY', 'FILECLOSED', 'FILESAVED', 'FILERELOADED'):
                if hasattr(notif, extra):
                    events.append(getattr(notif, extra))
            self.npp.notepad.callback(self.on_buffer_event, events)
            self._buffer_cb_registered = True

    def _clear_update_callback(self):
        """등록된 Scintilla UPDATEUI 콜백을 예외 격리 상태로 안전하게 해제합니다."""
        if self._update_cb_registered:
            candidates = list(self._registered_ed_targets)
            for attr_nm in ('editor', 'editor1', 'editor2'):
                cand = getattr(self.npp, attr_nm, None)
                if cand is not None:
                    candidates.append(cand)
            cleared_any = False
            for cand in candidates:
                try:
                    if hasattr(cand, 'clearCallbacks'):
                        cand.clearCallbacks(self.on_update_ui)
                        cleared_any = True
                except Exception:
                    pass
            if cleared_any:
                self._registered_ed_targets = []
                self._update_cb_registered = False

    def _maybe_clear_buffer_callback(self):
        """추적 중인 버퍼가 없을 때 Notepad++ 버퍼 이벤트 콜백을 안전하게 해제합니다."""
        if not self.enabled and not self._styled_buffers and not self._orig_lang_types:
            if self._buffer_cb_registered:
                try:
                    if hasattr(self.npp.notepad, 'clearCallbacks'):
                        self.npp.notepad.clearCallbacks(self.on_buffer_event)
                        self._buffer_cb_registered = False
                except Exception:
                    pass

    def _configure_both_views(self):
        """주 편집창(editor1)과 분할 뷰(editor2) 중 활성 대상 뷰에 커스텀 스타일을 구성합니다."""
        for view in (self.npp.editor1, self.npp.editor2):
            try:
                self._save_orig_metrics(view)
                configure_scintilla_styles(
                    view,
                    large_delta=LARGE_FONT_DELTA,
                    npp_mod=self.npp,
                    warn_indic_id=self._warn_indic_id,
                )
            except Exception:
                pass

    def _get_selection_bounds(self, ed):
        """현재 에디터의 캐럿 위치와 정규화된 선택 시작·종료 오프셋 및 다중 선택 여부를 반환합니다."""
        caret_pos = ed.getCurrentPos()
        try:
            sel_s = ed.getSelectionStart()
            sel_e = ed.getSelectionEnd()
        except Exception:
            sel_s = caret_pos
            sel_e = caret_pos
        if sel_s > sel_e:
            sel_s, sel_e = sel_e, sel_s
        return caret_pos, sel_s, sel_e

    def get_selection_bounds(self, ed):
        """캐럿 오프셋과 역방향 선택이 정규화된 (caret, sel_start, sel_end) 공개 튜플을 반환합니다."""
        return self._get_selection_bounds(ed)

    def _parse_line_cached(self, line_raw, expected_len, cp):
        """줄 바이트·코드페이지 키 기반 LRU/상한 메모이제이션으로 스팬과 오타 경고를 조회합니다."""
        if expected_len <= 0 or len(line_raw) != expected_len:
            return (), (), False
        if (B_LP2 not in line_raw) and (B_LB2 not in line_raw) and (B_STAR2 not in line_raw):
            return (), (), True
        memo_key = (cp, WARN_MISSING_SPACE, line_raw)
        cached = self._line_parse_memo.get(memo_key)
        if cached is not None:
            return cached
        raw_spans = tuple(_parse_segment(line_raw, 0, expected_len, codepage=cp))
        if WARN_MISSING_SPACE:
            local_warns = tuple(find_missing_space_warnings(line_raw, 0, expected_len, raw_spans, codepage=cp))
        else:
            local_warns = ()
        res = (raw_spans, local_warns, True)
        if len(self._line_parse_memo) >= 4096:
            evict_keys = self._line_parse_memo_order[:2048]
            self._line_parse_memo_order = self._line_parse_memo_order[2048:]
            for ek in evict_keys:
                self._line_parse_memo.pop(ek, None)
        self._line_parse_memo[memo_key] = res
        self._line_parse_memo_order.append(memo_key)
        return res

    def _touched_lines(self, ed, line_count, active_line, sel_s, sel_e):
        """현재 캐럿 및 선택 영역이 걸친 Scintilla 줄 번호 집합을 계산합니다."""
        if line_count <= 0:
            return set()
        if sel_s == sel_e:
            if 0 <= active_line < line_count:
                return set([active_line])
            return set()
        l_a = ed.lineFromPosition(sel_s)
        l_b = ed.lineFromPosition(sel_e)
        lo = max(0, min(active_line, l_a, l_b))
        hi = min(line_count - 1, max(active_line, l_a, l_b))
        return set(range(lo, hi + 1))

    def _touched_lines_from_starts(self, ls_arr, line_count, active_line, sel_s, sel_e):
        """캐시된 줄 시작 바이트 오프셋 배열(ls_arr)에서 이진 탐색으로 터치된 줄 집합을 O(log N)에 계산합니다."""
        if line_count <= 0 or not ls_arr:
            return set()
        l_a = max(0, min(line_count - 1, bisect.bisect_right(ls_arr, sel_s) - 1))
        l_b = max(0, min(line_count - 1, bisect.bisect_right(ls_arr, sel_e) - 1))
        lo = max(0, min(active_line, l_a, l_b))
        hi = min(line_count - 1, max(active_line, l_a, l_b))
        return set(range(lo, hi + 1))

    def _has_synced_line_starts(self, cache, cp, cfg_sig):
        """캐시가 현재 코드페이지·설정 시그니처와 일치하고 유효한 line_starts 배열을 보유하는지 확인합니다."""
        if cache is None or cache['cp'] != cp or cache.get('cfg_sig') != cfg_sig:
            return False
        ls_arr = cache.get('line_starts')
        return bool(ls_arr) and (len(ls_arr) == cache['line_count'])

    def _restyle_cursor_dirty_only(self, ctx, ls_arr, line_count_val, act_ln):
        """텍스트 변경 없이 커서·선택 이동으로 노출 상태가 바뀐 줄(hot_lines | cur_touched)만 재스타일링합니다."""
        cache = ctx['cache']
        cursor_sig = ctx['cursor_sig']
        if ctx['same_active_slot'] and cache['cursor_sig'] == cursor_sig:
            return
        ed, view_key, doc_len = ctx['ed'], ctx['view_key'], ctx['doc_len']
        caret_pos, sel_s, sel_e = ctx['caret_pos'], ctx['sel_s'], ctx['sel_e']
        buf_id, slot = view_key
        cur_touched = (
            self._touched_lines_from_starts(ls_arr, line_count_val, act_ln, sel_s, sel_e)
            if REVEAL_MODE != 'never'
            else set()
        )
        shared_hot = self._buf_hot_lines.get(buf_id, set())
        dirty_lines = cache['hot_lines'] | shared_hot | cur_touched
        lines_arr = cache['lines']
        for ln in sorted(dirty_lines):
            if 0 <= ln < line_count_val:
                _, raw_spans, _, valid_ln = lines_arr[ln]
                if not valid_ln or not raw_spans:
                    continue
                l_start = ls_arr[ln]
                l_next = ls_arr[ln + 1] if (ln + 1 < line_count_val) else doc_len
                abs_spans = [
                    (l_start + os_, l_start + oe_, l_start + cs_, l_start + ce_, fl_)
                    for (os_, oe_, cs_, ce_, fl_) in raw_spans
                ]
                line_runs = _spans_to_runs(
                    l_start, l_next, abs_spans, ln, act_ln, caret_pos, sel_s, sel_e, REVEAL_MODE
                )
                apply_runs_to_editor(ed, line_runs)
        new_hot = set(ln for ln in cur_touched if (0 <= ln < line_count_val and lines_arr[ln][1]))
        cache['hot_lines'] = new_hot
        self._buf_hot_lines[buf_id] = set(new_hot)
        self._last_active_slot[buf_id] = slot
        cache['cursor_sig'] = cursor_sig
        cache['active_line'] = act_ln
        cache['active_l_start'] = ls_arr[act_ln] if (0 <= act_ln < line_count_val) else 0
        self._last_state[view_key] = (doc_len, cursor_sig, cache['rolling_hash'], ctx['cfg_sig'], cache.get('doc_hash'))

    def _commit_single_line_edit(self, ctx, edit_info, new_ls_arr, full_now_b):
        """단일 줄 증분 편집 결과를 더티 줄 스타일·국소 경고 인디케이터·2계층 캐시에 원자적으로 커밋합니다."""
        ed, cache, view_key, doc_len = ctx['ed'], ctx['cache'], ctx['view_key'], ctx['doc_len']
        caret_pos, sel_s, sel_e = ctx['caret_pos'], ctx['sel_s'], ctx['sel_e']
        cursor_sig, cfg_sig = ctx['cursor_sig'], ctx['cfg_sig']
        line_count, active_line, act_l_start, act_l_next, line_raw, local_warns = edit_info
        buf_id, slot = view_key
        if REVEAL_MODE != 'never':
            cur_touched = (
                self._touched_lines_from_starts(new_ls_arr, line_count, active_line, sel_s, sel_e)
                if new_ls_arr
                else self._touched_lines(ed, line_count, active_line, sel_s, sel_e)
            )
        else:
            cur_touched = set()
        shared_hot = self._buf_hot_lines.get(buf_id, set())
        dirty_lines = cache['hot_lines'] | shared_hot | cur_touched | set([active_line])
        lines_arr = cache['lines']
        for ln in sorted(dirty_lines):
            if 0 <= ln < line_count:
                _, ln_spans, _, ln_valid = lines_arr[ln]
                if ln != active_line and (not ln_valid or not ln_spans):
                    continue
                if ln == active_line:
                    l_s, l_n = act_l_start, act_l_next
                elif new_ls_arr:
                    l_s = new_ls_arr[ln]
                    l_n = new_ls_arr[ln + 1] if (ln + 1 < line_count) else doc_len
                else:
                    l_s = ed.positionFromLine(ln)
                    l_n = ed.positionFromLine(ln + 1) if (ln + 1 < line_count) else doc_len
                abs_sp = [
                    (l_s + os_, l_s + oe_, l_s + cs_, l_s + ce_, fl_)
                    for (os_, oe_, cs_, ce_, fl_) in ln_spans
                ]
                l_runs = _spans_to_runs(l_s, l_n, abs_sp, ln, active_line, caret_pos, sel_s, sel_e, REVEAL_MODE)
                apply_runs_to_editor(ed, l_runs)
        try:
            ed.setIndicatorCurrent(self._warn_indic_id)
            clr_len = act_l_next - act_l_start
            if clr_len > 0:
                ed.indicatorClearRange(act_l_start, clr_len)
            if WARN_MISSING_SPACE and local_warns:
                for ws_pos, ws_len in local_warns:
                    if ws_len > 0 and act_l_start + ws_pos + ws_len <= doc_len:
                        ed.indicatorFillRange(act_l_start + ws_pos, ws_len)
        except Exception:
            pass
        doc_hash_lazy = hash(full_now_b) if (full_now_b is not None and doc_len <= 16384) else None
        cache['doc_len'] = doc_len
        new_hot = set(ln for ln in cur_touched if (0 <= ln < line_count and lines_arr[ln][1]))
        cache['hot_lines'] = new_hot
        self._buf_hot_lines[buf_id] = set(new_hot)
        self._last_active_slot[buf_id] = slot
        cache['cursor_sig'] = cursor_sig
        cache['active_line'] = active_line
        cache['active_l_start'] = new_ls_arr[active_line] if new_ls_arr else act_l_start
        cache['doc_hash'] = doc_hash_lazy
        cache['full_b'] = full_now_b
        cache['rolling_hash'] = (cache['rolling_hash'] ^ hash(line_raw) ^ doc_len) & 0x7FFFFFFF
        self._last_state[view_key] = (doc_len, cursor_sig, cache['rolling_hash'], cfg_sig, doc_hash_lazy)
        other_vk = (buf_id, 1 - slot)
        self._line_cache.pop(other_vk, None)
        self._last_state.pop(other_vk, None)

    def _check_window_sentinels(self, ctx, old_ls_arr, old_lc, lines_arr, win_bounds):
        """>MAX_AUTO_STYLE_BYTES(2MB) 국소 윈도우 바깥 센티넬 3곳(첫 줄·중간 줄·끝 줄)의 불변성을 검증해 전역 치환을 탐지합니다."""
        lo_ln, hi_ln = win_bounds
        get_range, cp, doc_len, delta_len = ctx['get_range'], ctx['cp'], ctx['doc_len'], ctx['delta_len']
        for s_ln in (0, old_lc // 2, old_lc - 1):
            if s_ln < lo_ln or s_ln >= hi_ln:
                s_old_start = old_ls_arr[s_ln]
                s_old_end = s_old_start + len(lines_arr[s_ln][0])
                shift_s = delta_len if s_ln >= hi_ln else 0
                s_cur_s, s_cur_e = s_old_start + shift_s, s_old_end + shift_s
                if 0 <= s_cur_s <= s_cur_e <= doc_len:
                    s_now_b = to_buffer_bytes(get_range(s_cur_s, s_cur_e), codepage=cp) if s_cur_e > s_cur_s else b''
                    if s_now_b != lines_arr[s_ln][0]:
                        return False
        return True

    def _try_window_fastpath(self, ctx):
        """>MAX_AUTO_STYLE_BYTES(2MB) 대용량 버퍼에서 getText() 전체 할당 없이 국소 바이트 윈도우로 커서·단일 줄 편집을 처리합니다."""
        cache, cp, doc_len, delta_len = ctx['cache'], ctx['cp'], ctx['doc_len'], ctx['delta_len']
        get_range, caret_pos, active_line = ctx['get_range'], ctx['caret_pos'], ctx['active_line']
        old_ls_arr, old_lc, lines_arr = cache['line_starts'], cache['line_count'], cache['lines']
        c_clamped = max(0, min(doc_len, caret_pos))
        est_old_pos = max(0, min(cache['doc_len'], c_clamped - (delta_len if delta_len > 0 else 0)))
        est_ln = max(0, min(old_lc - 1, bisect.bisect_right(old_ls_arr, est_old_pos) - 1))
        if delta_len == 0:
            chk_ok = True
            for s_ln in (est_ln, 0, old_lc - 1):
                s_st = old_ls_arr[s_ln]
                s_en = s_st + len(lines_arr[s_ln][0])
                s_b = to_buffer_bytes(get_range(s_st, s_en), codepage=cp) if s_en > s_st else b''
                if s_b != lines_arr[s_ln][0]:
                    chk_ok = False
                    break
            if chk_ok:
                act_ln_fast = active_line if active_line is not None else est_ln
                self._restyle_cursor_dirty_only(ctx, old_ls_arr, old_lc, act_ln_fast)
                return True

        lo_ln, hi_ln = max(0, est_ln - 1), min(old_lc, est_ln + 2)
        win_s = old_ls_arr[lo_ln]
        win_e = doc_len if hi_ln >= old_lc else (old_ls_arr[hi_ln] + delta_len)
        if not (0 <= win_s <= win_e <= doc_len):
            return False
        win_b = to_buffer_bytes(get_range(win_s, win_e), codepage=cp) if win_e > win_s else b''
        if len(win_b) != (win_e - win_s):
            return False
        if not self._check_window_sentinels(ctx, old_ls_arr, old_lc, lines_arr, (lo_ln, hi_ln)):
            return False

        win_lines = list(_iter_lines(win_b))
        if len(win_lines) != (hi_ln - lo_ln):
            return False

        changed_idxs = []
        for rel_i, (_, rl_s, rl_ce, rl_next) in enumerate(win_lines):
            g_ln = lo_ln + rel_i
            cur_line_b = win_b[rl_s:rl_ce]
            if cur_line_b != lines_arr[g_ln][0]:
                changed_idxs.append((g_ln, win_s + rl_s, win_s + rl_ce, win_s + rl_next, cur_line_b))
        if len(changed_idxs) == 0 and delta_len == 0:
            act_ln_w = (
                active_line if active_line is not None
                else max(0, min(old_lc - 1, bisect.bisect_right(old_ls_arr, c_clamped) - 1))
            )
            self._restyle_cursor_dirty_only(ctx, old_ls_arr, old_lc, act_ln_w)
            return True
        if len(changed_idxs) != 1:
            return False

        ch_ln, act_l_start, act_l_end, act_l_next, line_raw = changed_idxs[0]
        old_len_w, new_len_w = len(lines_arr[ch_ln][0]), act_l_end - act_l_start
        if (new_len_w - old_len_w) != delta_len or (not lines_arr[ch_ln][3]):
            return False
        raw_spans, local_warns, valid_ln = self._parse_line_cached(line_raw, new_len_w, cp)
        if not valid_ln:
            return False
        lines_arr[ch_ln] = (line_raw, raw_spans, local_warns, True)
        if delta_len != 0:
            t_idx = ch_ln + 1
            new_ls_w = old_ls_arr[:t_idx] + [v + delta_len for v in old_ls_arr[t_idx:]]
            cache['line_starts'] = new_ls_w
        else:
            new_ls_w = old_ls_arr
        act_ln_now = max(0, min(old_lc - 1, bisect.bisect_right(new_ls_w, c_clamped) - 1))
        edit_info = (old_lc, ch_ln, act_l_start, act_l_next, line_raw, local_warns)
        self._commit_single_line_edit(ctx, edit_info, new_ls_w, None)
        cache['active_line'] = act_ln_now
        cache['active_l_start'] = new_ls_w[act_ln_now]
        return True

    def _locate_edited_line_in_bytes(self, full_now_b, doc_len, caret_pos, delta_len, old_ls_arr, old_lc, old_doc_len):
        """<=MAX_AUTO_STYLE_BYTES(2MB) 버퍼에서 이진 탐색(O(log L))으로 현재 캐럿이 속한 단일 편집 줄의 경계를 식별합니다."""
        c_clamped = max(0, min(doc_len, caret_pos))
        prev_nl = full_now_b.rfind(B_LF, 0, c_clamped)
        scan_from = 0 if prev_nl < 0 else (prev_nl + 1)
        prev_cr = full_now_b.rfind(B_CR, scan_from, c_clamped)
        if prev_cr >= 0 and (prev_cr + 1 < doc_len) and full_now_b[prev_cr + 1:prev_cr + 2] == B_LF:
            cand_start = scan_from
        else:
            cand_start = (prev_cr + 1) if prev_cr >= 0 else scan_from
        cand_ln = bisect.bisect_left(old_ls_arr, cand_start)
        if not (0 <= cand_ln < old_lc and old_ls_arr[cand_ln] == cand_start):
            return None
        old_l_next = old_ls_arr[cand_ln + 1] if (cand_ln + 1 < old_lc) else old_doc_len
        cand_next = old_l_next + delta_len
        if not (cand_start <= cand_next <= doc_len):
            return None
        seg_with_eol = full_now_b[cand_start:cand_next]
        if seg_with_eol.endswith(b'\r\n'):
            cand_end, body_part, eol_ok = cand_next - 2, seg_with_eol[:-2], True
        elif seg_with_eol.endswith(B_LF) or seg_with_eol.endswith(B_CR):
            cand_end, body_part = cand_next - 1, seg_with_eol[:-1]
            is_split_crlf = (cand_next < doc_len and seg_with_eol.endswith(B_CR))
            eol_ok = not (is_split_crlf and full_now_b[cand_next:cand_next + 1] == B_LF)
        else:
            cand_end, body_part, eol_ok = cand_next, seg_with_eol, (cand_ln == old_lc - 1)
        if eol_ok and (B_LF not in body_part) and (B_CR not in body_part):
            return (old_lc, cand_ln, cand_start, cand_end, cand_next)
        return None

    def _try_inline_fastpath(self, ctx, full_now_b):
        """<=MAX_AUTO_STYLE_BYTES(2MB) 버퍼에서 무변경 단락(Subcase 2A) 및 앞뒤 바이트 완전 대조 단일 줄 편집(Subcase 2B)을 처리합니다."""
        ed, cache, cp, doc_len, delta_len = ctx['ed'], ctx['cache'], ctx['cp'], ctx['doc_len'], ctx['delta_len']
        caret_pos, active_line, get_range = ctx['caret_pos'], ctx['active_line'], ctx['get_range']
        old_ls_arr = cache.get('line_starts')
        old_lc = cache['line_count']
        prev_full_b = cache.get('full_b')
        has_synced_ls = bool(old_ls_arr) and (len(old_ls_arr) == old_lc)
        has_both_bufs = (full_now_b is not None) and (prev_full_b is not None)

        can_2a = (delta_len == 0) and has_both_bufs and has_synced_ls
        if can_2a and (full_now_b == prev_full_b):
            act_ln_2a = (
                active_line if active_line is not None
                else max(0, min(old_lc - 1, bisect.bisect_right(old_ls_arr, caret_pos) - 1))
            )
            self._restyle_cursor_dirty_only(ctx, old_ls_arr, old_lc, act_ln_2a)
            return True

        located = None
        if has_both_bufs and has_synced_ls and (len(full_now_b) == doc_len):
            located = self._locate_edited_line_in_bytes(
                full_now_b, doc_len, caret_pos, delta_len, old_ls_arr, old_lc, cache['doc_len']
            )
        if located is not None:
            line_count, active_line, act_l_start, act_l_end, act_l_next = located
            fast_located = True
        else:
            fast_located = False
            line_count = ed.getLineCount()
            if active_line is None:
                active_line = ed.lineFromPosition(caret_pos) if doc_len > 0 else 0
            if 0 <= active_line < line_count:
                act_l_start = ed.positionFromLine(active_line)
                act_l_end = ed.getLineEndPosition(active_line)
                act_l_next = ed.positionFromLine(active_line + 1) if (active_line + 1 < line_count) else doc_len
            else:
                act_l_start = act_l_end = act_l_next = 0

        if cache['line_count'] != line_count or not (0 <= active_line < line_count):
            return False
        old_line_entry = cache['lines'][active_line]
        old_l_start = (
            old_ls_arr[active_line] if (old_ls_arr and len(old_ls_arr) == line_count)
            else (cache['active_l_start'] if (cache.get('active_line') == active_line) else -1)
        )
        old_expected_len = len(old_line_entry[0])
        new_expected_len = act_l_end - act_l_start
        if act_l_start != old_l_start or (new_expected_len - old_expected_len) != delta_len or (not old_line_entry[3]):
            return False

        line_raw = (
            full_now_b[act_l_start:act_l_end] if (fast_located and full_now_b is not None)
            else (to_buffer_bytes(get_range(act_l_start, act_l_end), codepage=cp) if new_expected_len > 0 else b'')
        )
        other_lines_intact = True
        if has_both_bufs:
            prev_act_end = old_l_start + old_expected_len
            if full_now_b[:act_l_start] != prev_full_b[:old_l_start] or full_now_b[act_l_end:] != prev_full_b[prev_act_end:]:
                other_lines_intact = False
        if (not other_lines_intact) or ((delta_len == 0) and (line_raw == old_line_entry[0])):
            return False
        raw_spans, local_warns, valid_ln = self._parse_line_cached(line_raw, new_expected_len, cp)
        if not valid_ln:
            return False

        cache['lines'][active_line] = (line_raw, raw_spans, local_warns, True)
        if old_ls_arr and len(old_ls_arr) == line_count:
            if delta_len != 0:
                tail_idx = active_line + 1
                new_ls_arr = old_ls_arr[:tail_idx] + [v + delta_len for v in old_ls_arr[tail_idx:]]
                cache['line_starts'] = new_ls_arr
            else:
                new_ls_arr = old_ls_arr
        else:
            new_ls_arr = None
        edit_info = (line_count, active_line, act_l_start, act_l_next, line_raw, local_warns)
        self._commit_single_line_edit(ctx, edit_info, new_ls_arr, full_now_b)
        return True

    def _collect_full_scan_records(self, ed, cp, doc_len, caret_pos, active_line, full_now_b, get_range):
        """전체 문서를 줄 단위로 스캔하고 메모이제이션 파싱 결과와 rolling_hash를 수집합니다."""
        line_records, cached_entries, line_starts_list = [], [], []
        rolling_hash = 17
        if full_now_b is not None and len(full_now_b) == doc_len:
            for line_no, l_start, l_content_end, l_next in _iter_lines(full_now_b):
                line_starts_list.append(l_start)
                expected_len = l_content_end - l_start
                line_raw = full_now_b[l_start:l_content_end] if expected_len > 0 else b''
                rolling_hash = ((rolling_hash * 31) ^ hash(line_raw) ^ l_start ^ l_next) & 0x7FFFFFFF
                raw_spans, local_warns, valid_ln = self._parse_line_cached(line_raw, expected_len, cp)
                cached_entries.append((line_raw, raw_spans, local_warns, valid_ln))
                line_records.append((line_no, l_start, l_next, raw_spans, local_warns, valid_ln))
            if doc_len > 0 and full_now_b[-1:] in (B_LF, B_CR):
                eof_ln = len(line_records)
                line_starts_list.append(doc_len)
                rolling_hash = ((rolling_hash * 31) ^ hash(b'') ^ doc_len ^ doc_len) & 0x7FFFFFFF
                cached_entries.append((b'', (), (), False))
                line_records.append((eof_ln, doc_len, doc_len, (), (), False))
            line_count = len(line_starts_list)
            if active_line is None:
                c_cl = max(0, min(doc_len, caret_pos))
                active_line = max(0, min(line_count - 1, bisect.bisect_right(line_starts_list, c_cl) - 1)) if line_count > 0 else 0
        else:
            line_count = ed.getLineCount()
            if active_line is None:
                active_line = ed.lineFromPosition(caret_pos) if doc_len > 0 else 0
            for line_no in range(line_count):
                l_start = ed.positionFromLine(line_no)
                l_content_end = ed.getLineEndPosition(line_no)
                l_next = ed.positionFromLine(line_no + 1) if (line_no + 1 < line_count) else doc_len
                line_starts_list.append(l_start)
                expected_len = l_content_end - l_start
                line_raw = to_buffer_bytes(get_range(l_start, l_content_end), codepage=cp) if expected_len > 0 else b''
                rolling_hash = ((rolling_hash * 31) ^ hash(line_raw) ^ l_start ^ l_next) & 0x7FFFFFFF
                raw_spans, local_warns, valid_ln = self._parse_line_cached(line_raw, expected_len, cp)
                cached_entries.append((line_raw, raw_spans, local_warns, valid_ln))
                line_records.append((line_no, l_start, l_next, raw_spans, local_warns, valid_ln))
        return line_records, cached_entries, line_starts_list, line_count, active_line, rolling_hash

    def _build_merged_runs_and_warnings(self, line_records, active_line, caret_pos, sel_s, sel_e):
        """줄별 파싱 레코드를 병합된 연속 Scintilla 스타일 런 목록과 전체 경고 오프셋 목록으로 변환합니다."""
        all_runs, all_warnings = [], []
        for line_no, l_start, l_next, raw_spans, local_warns, valid_ln in line_records:
            if WARN_MISSING_SPACE and valid_ln and local_warns:
                for ws_pos, ws_len in local_warns:
                    all_warnings.append((l_start + ws_pos, ws_len))
            if (not valid_ln) or (not raw_spans):
                if l_next > l_start:
                    can_merge_def = bool(all_runs) and (all_runs[-1][2] == STYLE_DEFAULT_TEXT)
                    if can_merge_def and (all_runs[-1][0] + all_runs[-1][1] == l_start):
                        ps, pl, _ = all_runs[-1]
                        all_runs[-1] = (ps, pl + (l_next - l_start), STYLE_DEFAULT_TEXT)
                    else:
                        all_runs.append((l_start, l_next - l_start, STYLE_DEFAULT_TEXT))
                continue
            abs_spans = [
                (l_start + os_, l_start + oe_, l_start + cs_, l_start + ce_, fl_)
                for (os_, oe_, cs_, ce_, fl_) in raw_spans
            ]
            line_runs = _spans_to_runs(
                l_start, l_next, abs_spans, line_no, active_line, caret_pos, sel_s, sel_e, REVEAL_MODE
            )
            for s_pos, seg_len, st_id in line_runs:
                can_merge = bool(all_runs) and (all_runs[-1][2] == st_id)
                if can_merge and (all_runs[-1][0] + all_runs[-1][1] == s_pos):
                    ps, pl, _ = all_runs[-1]
                    all_runs[-1] = (ps, pl + seg_len, st_id)
                else:
                    all_runs.append((s_pos, seg_len, st_id))
        return all_runs, all_warnings

    def _style_by_scintilla_lines(self, ed, cp, sel_bounds, view_key, force, get_range, selection_only=False):
        """2계층 증분 캐시(커서 전용 Fast Path 1, 국소 윈도우/단일 줄 Fast Path 2, 메모이제이션 Full Scan)로 스타일링합니다."""
        caret_pos, sel_s, sel_e = sel_bounds
        buf_id, slot = view_key
        doc_len = ed.getLength()
        cursor_sig = (caret_pos, sel_s, sel_e) if REVEAL_MODE != 'never' else (-1, -1, -1)
        cfg_sig = (REVEAL_MODE, bool(WARN_MISSING_SPACE), int(LARGE_FONT_DELTA), bool(ALLOW_MULTILINE))
        cache = self._line_cache.get(view_key)
        same_active_slot = (self._last_active_slot.get(buf_id) == slot)
        synced_ls = self._has_synced_line_starts(cache, cp, cfg_sig)
        delta_len = (doc_len - cache['doc_len']) if (cache is not None) else 0
        ctx = {
            'ed': ed, 'cp': cp, 'caret_pos': caret_pos, 'sel_s': sel_s, 'sel_e': sel_e,
            'active_line': None, 'view_key': view_key, 'get_range': get_range,
            'doc_len': doc_len, 'delta_len': delta_len, 'cursor_sig': cursor_sig,
            'cfg_sig': cfg_sig, 'cache': cache, 'same_active_slot': same_active_slot,
        }

        can_fp1 = selection_only and (not force) and synced_ls
        if can_fp1 and (cache['doc_len'] == doc_len):
            ls_cached, lc_cached = cache['line_starts'], cache['line_count']
            act_ln_fp1 = max(0, min(lc_cached - 1, bisect.bisect_right(ls_cached, caret_pos) - 1))
            self._restyle_cursor_dirty_only(ctx, ls_cached, lc_cached, act_ln_fp1)
            return

        can_incremental = (not force) and (not selection_only)
        use_window_fastpath = can_incremental and synced_ls and (doc_len > MAX_AUTO_STYLE_BYTES)
        if use_window_fastpath and self._try_window_fastpath(ctx):
            return

        full_now_b = to_buffer_bytes(ed.getText(), codepage=cp) if hasattr(ed, 'getText') else None
        if can_incremental and (not use_window_fastpath) and (cache is not None):
            if cache['cp'] == cp and cache.get('cfg_sig') == cfg_sig:
                if self._try_inline_fastpath(ctx, full_now_b):
                    return

        doc_hash = hash(full_now_b) if (full_now_b is not None and doc_len <= 16384) else None
        line_records, cached_entries, line_starts_list, line_count, active_line, rolling_hash = (
            self._collect_full_scan_records(ed, cp, doc_len, caret_pos, None, full_now_b, get_range)
        )
        state_key = (doc_len, cursor_sig, rolling_hash, cfg_sig, doc_hash)
        if not force and same_active_slot and self._last_state.get(view_key) == state_key:
            return
        self._last_state[view_key] = state_key

        all_runs, all_warnings = self._build_merged_runs_and_warnings(
            line_records, active_line, caret_pos, sel_s, sel_e
        )
        apply_runs_to_editor(ed, all_runs)
        self._apply_warning_indicators(ed, all_warnings)

        cur_touched = (
            self._touched_lines_from_starts(line_starts_list, line_count, active_line, sel_s, sel_e)
            if REVEAL_MODE != 'never' else set()
        )
        other_vk = (buf_id, 1 - slot)
        if other_vk in self._line_cache and self._line_cache[other_vk].get('rolling_hash') != rolling_hash:
            self._line_cache.pop(other_vk, None)
            self._last_state.pop(other_vk, None)
        act_ls_now = line_starts_list[active_line] if (0 <= active_line < line_count) else 0
        new_hot_full = set(ln for ln in cur_touched if (0 <= ln < line_count and cached_entries[ln][1]))
        self._buf_hot_lines[buf_id] = set(new_hot_full)
        self._last_active_slot[buf_id] = slot
        self._line_cache[view_key] = {
            'doc_len': doc_len, 'line_count': line_count, 'cp': cp,
            'reveal_mode': REVEAL_MODE, 'cfg_sig': cfg_sig, 'doc_hash': doc_hash,
            'full_b': (full_now_b if doc_len <= MAX_AUTO_STYLE_BYTES else None), 'cursor_sig': cursor_sig,
            'rolling_hash': rolling_hash, 'active_line': active_line, 'active_l_start': act_ls_now,
            'line_starts': line_starts_list, 'lines': cached_entries, 'hot_lines': new_hot_full,
        }

    def _apply_warning_indicators(self, ed, warnings):
        """지정 바이트 범위의 기존 경고 인디케이터를 지우고 공백 누락 오타 점선을 다시 표시합니다."""
        doc_len = ed.getLength()
        if doc_len <= 0:
            return
        try:
            ed.setIndicatorCurrent(self._warn_indic_id)
            ed.indicatorClearRange(0, doc_len)
            if WARN_MISSING_SPACE and warnings:
                for w_pos, w_len in warnings:
                    if w_len > 0 and w_pos + w_len <= doc_len:
                        ed.indicatorFillRange(w_pos, w_len)
        except Exception:
            pass

    def _record_styled_buffer(self, ed, buf_id):
        """스타일링이 적용된 버퍼 ID와 문서 포인터를 지연 원복 추적 집합에 기록합니다."""
        self._styled_buffers.add(buf_id)
        if hasattr(ed, 'getDocPointer'):
            try:
                self._styled_doc_ptrs[buf_id] = ed.getDocPointer()
            except Exception:
                pass

    def _collect_warnings_for_bytes(self, raw_bytes, codepage):
        """현재 ALLOW_MULTILINE 설정에 맞춰 바이트 버퍼 전체의 공백 누락 경고 목록을 수집합니다."""
        if not WARN_MISSING_SPACE:
            return ()
        if ALLOW_MULTILINE:
            spans = _parse_segment(raw_bytes, 0, len(raw_bytes), codepage=codepage)
            return find_missing_space_warnings(raw_bytes, 0, len(raw_bytes), spans, codepage=codepage)
        warns = []
        for _, l_s, l_ce, _ in _iter_lines(raw_bytes):
            if l_ce > l_s:
                l_sp = _parse_segment(raw_bytes, l_s, l_ce, codepage=codepage)
                warns.extend(find_missing_space_warnings(raw_bytes, l_s, l_ce, l_sp, codepage=codepage))
        return warns

    def _revert_non_target_buffer(self, ed, slot, buf_id, view_key):
        """비대상 언어 탭으로 전환되었을 때 커스텀 뷰 메트릭과 경고 인디케이터를 안전하게 원복합니다."""
        if slot in self._orig_view_metrics:
            _restore_view_metrics(ed, orig_metrics=self._orig_view_metrics.get(slot))
        self._configured_views.discard(view_key)
        self._configured_view_cfg.pop(view_key, None)
        if buf_id in self._styled_buffers:
            doc_len = ed.getLength()
            if doc_len > 0:
                try:
                    ed.setIndicatorCurrent(self._warn_indic_id)
                    ed.indicatorClearRange(0, doc_len)
                except Exception:
                    pass
            self._styled_buffers.discard(buf_id)
            self._styled_doc_ptrs.pop(buf_id, None)
            self._last_state.pop(view_key, None)
            self._line_cache.pop(view_key, None)
        self._non_txt_buffers.add(buf_id)
        self._update_status_bar(is_target=False)

    def _apply_permanent_delete_mode(self, ed, cp, doc_len, caret_pos, buf_id):
        """PERMANENT_DELETE_MARKERS 활성화 시 강조 기호를 영구 제거하고 스타일과 경고를 갱신합니다."""
        raw = to_buffer_bytes(ed.getText(), codepage=cp)
        if len(raw) == doc_len:
            stripped, new_runs = build_stripped_bytes_and_runs(raw, multiline=ALLOW_MULTILINE, codepage=cp)
            if stripped != raw:
                mapped_caret = _map_offset_after_strip(raw, caret_pos, multiline=ALLOW_MULTILINE, codepage=cp)
                pdm_undo = False
                if hasattr(ed, 'beginUndoAction'):
                    ed.beginUndoAction()
                    pdm_undo = True
                try:
                    ed.setText(from_buffer_bytes(stripped, cp))
                    safe_pos = min(mapped_caret, ed.getLength())
                    _select_range(ed, safe_pos, safe_pos)
                finally:
                    if pdm_undo and hasattr(ed, 'endUndoAction'):
                        ed.endUndoAction()
            apply_runs_to_editor(ed, new_runs)
            cur_raw = to_buffer_bytes(ed.getText(), codepage=cp) if WARN_MISSING_SPACE else b''
            self._apply_warning_indicators(ed, self._collect_warnings_for_bytes(cur_raw, cp))
            self._record_styled_buffer(ed, buf_id)
        self._update_status_bar(is_target=True)

    def style_active_editor(self, force=False, target_view=None, selection_only=False):
        """현재 활성 텍스트 버퍼(또는 지정된 뷰)를 줄 단위로 파싱하여 실시간 강조 스타일과 오타 힌트를 반영합니다."""
        if not self.enabled or self._is_styling or getattr(self, '_is_mutating', False):
            return
        try:
            self._style_active_editor_impl(force=force, target_view=target_view, selection_only=selection_only)
        except Exception as exc:
            _log_exception(
                'ctrl.style_active_editor',
                exc,
                npp_mod=self.npp,
                force=force,
                selection_only=selection_only,
            )

    def _style_active_editor_impl(self, force=False, target_view=None, selection_only=False):
        """현재 활성 에디터 탭의 언어·크기 서킷 브레이커를 점검하고 스타일링 또는 원복을 수행합니다."""
        ed = self.npp.editor if target_view is None else target_view
        slot = self._view_slot(ed)
        buf_id = self.npp.notepad.getCurrentBufferID()
        view_key = (buf_id, slot)

        if not self._is_target_buffer():
            _debug_log('DEBUG', 'ctrl.skip_non_target_buffer', npp_mod=self.npp, buf_id=buf_id, slot=slot)
            self._revert_non_target_buffer(ed, slot, buf_id, view_key)
            return
        self._non_txt_buffers.discard(buf_id)

        self._is_styling = True
        try:
            doc_len = ed.getLength()
            if MAX_AUTO_STYLE_BYTES > 0 and doc_len > MAX_AUTO_STYLE_BYTES and (buf_id not in self._opted_in_buffers):
                _debug_log(
                    'INFO',
                    'ctrl.circuit_breaker_large_file',
                    npp_mod=self.npp,
                    buf_id=buf_id,
                    doc_len=doc_len,
                    limit=MAX_AUTO_STYLE_BYTES,
                )
                if slot in self._orig_view_metrics:
                    _restore_view_metrics(ed, orig_metrics=self._orig_view_metrics.get(slot))
                self._configured_views.discard(view_key)
                mb_val = float(MAX_AUTO_STYLE_BYTES) / 1048576.0
                mb_label = ('%dMB' % int(mb_val)) if abs(mb_val - round(mb_val)) < 0.05 else ('%.1fMB' % mb_val)
                self.set_status(
                    u'[사내메신저 테마: 대용량 파일(>%s) 자동 보호 | 이 탭에 켜려면 플러그인 → Python Script → Scripts → messenger_theme 실행]'
                    % mb_label
                )
                return

            view_style_sig = (int(LARGE_FONT_DELTA), LIGHT_BLUE_RGB, LIGHT_RED_RGB, DARK_BLUE_RGB, DARK_RED_RGB, WARN_AMBER_RGB)
            if force or (view_key not in self._configured_views) or (self._configured_view_cfg.get(view_key) != view_style_sig):
                self._save_orig_metrics(ed)
                configure_scintilla_styles(
                    ed, large_delta=LARGE_FONT_DELTA, npp_mod=self.npp, warn_indic_id=self._warn_indic_id
                )
                self._configured_views.add(view_key)
                self._configured_view_cfg[view_key] = view_style_sig

            cp = ed.getCodePage()
            caret_pos, sel_s, sel_e = self.get_selection_bounds(ed)
            if DEBUG_LOG_VERBOSE:
                _debug_log(
                    'DEBUG',
                    'ctrl.style_pass',
                    npp_mod=self.npp,
                    buf_id=buf_id,
                    slot=slot,
                    cp=cp,
                    doc_len=doc_len,
                    caret=caret_pos,
                    sel=(sel_s, sel_e),
                    force=force,
                    sel_only=selection_only,
                )
            if PERMANENT_DELETE_MARKERS:
                self._apply_permanent_delete_mode(ed, cp, doc_len, caret_pos, buf_id)
                return
            if doc_len == 0:
                self._last_state[view_key] = (0, (0, 0, 0), 0)
                self._line_cache.pop(view_key, None)
                self._update_status_bar(is_target=True)
                return

            get_range = _get_text_range_fn(ed, npp_mod=self.npp)
            can_line_style = (not ALLOW_MULTILINE) and (get_range is not None)
            has_line_api = can_line_style and hasattr(ed, 'getLineCount') and hasattr(ed, 'positionFromLine')
            if has_line_api and hasattr(ed, 'getLineEndPosition'):
                self._style_by_scintilla_lines(
                    ed, cp, (caret_pos, sel_s, sel_e), view_key, force, get_range, selection_only=selection_only
                )
                self._record_styled_buffer(ed, buf_id)
            else:
                self._line_cache.pop(view_key, None)
                self._line_cache.pop((buf_id, 1 - slot), None)
                self._last_active_slot[buf_id] = slot
                active_line = ed.lineFromPosition(caret_pos) if (doc_len > 0 and hasattr(ed, 'lineFromPosition')) else 0
                raw_full = to_buffer_bytes(ed.getText(), codepage=cp)
                cursor_sig = (caret_pos, sel_s, sel_e) if REVEAL_MODE != 'never' else (-1, -1, -1)
                cfg_sig_fb = (REVEAL_MODE, bool(WARN_MISSING_SPACE), int(LARGE_FONT_DELTA), bool(ALLOW_MULTILINE))
                state_key = (doc_len, cursor_sig, hash(raw_full), cfg_sig_fb)
                if not force and self._last_state.get(view_key) == state_key:
                    return
                self._last_state[view_key] = state_key
                if len(raw_full) == doc_len:
                    runs = parse_runs(
                        raw_full, multiline=ALLOW_MULTILINE, active_line=active_line, reveal_mode=REVEAL_MODE,
                        caret_pos=caret_pos, sel_start=sel_s, sel_end=sel_e, codepage=cp
                    )
                    apply_runs_to_editor(ed, runs)
                    self._apply_warning_indicators(ed, self._collect_warnings_for_bytes(raw_full, cp))
                    self._record_styled_buffer(ed, buf_id)
                else:
                    _debug_log(
                        'WARN',
                        'ctrl.byte_length_mismatch',
                        npp_mod=self.npp,
                        buf_id=buf_id,
                        cp=cp,
                        doc_len=doc_len,
                        raw_len=len(raw_full),
                    )

            self._update_status_bar(is_target=True)
        finally:
            self._is_styling = False

    def _get_buffer_lang_safe(self, bid, current_buf_id):
        """현재 또는 지정 버퍼의 Notepad++ LANGTYPE 정수값을 예외 없이 안전하게 조회합니다."""
        try:
            if bid == current_buf_id:
                return self.npp.notepad.getLangType()
            return self.npp.notepad.getLangType(bid)
        except TypeError:
            if bid in self._non_txt_buffers:
                return -1
            return self.npp.LANGTYPE.TXT
        except Exception as exc:
            _log_exception('ctrl.get_buffer_lang_safe', exc, npp_mod=self.npp, bid=bid)
            return None

    def on_buffer_event(self, args):
        """탭 전환·언어 변경·파일 열기/닫기/저장/리로드 이벤트를 수신하여 스타일 재적용 또는 지연 원복을 수행합니다."""
        if self._is_styling or getattr(self, '_is_mutating', False):
            return
        try:
            self._on_buffer_event_impl(args)
        except Exception as exc:
            _log_exception('ctrl.on_buffer_event', exc, npp_mod=self.npp, args=args)

    def _on_buffer_event_impl(self, args):
        """탭 전환·언어 변경·저장·리로드·닫기 이벤트에 맞춰 캐시와 스타일 상태를 동기화합니다."""
        if DEBUG_LOG_VERBOSE:
            _debug_log('DEBUG', 'ctrl.buffer_event', npp_mod=self.npp, args=args)
        if isinstance(args, dict):
            ev_code = args.get('code')
            ev_buf = args.get('bufferID')
            file_closed_code = getattr(self.npp.NOTIFICATION, 'FILECLOSED', None)
            if file_closed_code is not None and ev_code == file_closed_code and ev_buf is not None:
                self._styled_buffers.discard(ev_buf)
                self._styled_doc_ptrs.pop(ev_buf, None)
                self._non_txt_buffers.discard(ev_buf)
                self._orig_lang_types.pop(ev_buf, None)
                self._opted_in_buffers.discard(ev_buf)
                for s_idx in (0, 1):
                    self._last_state.pop((ev_buf, s_idx), None)
                    self._line_cache.pop((ev_buf, s_idx), None)
                self._maybe_clear_buffer_callback()
                return

        buf_id = self.npp.notepad.getCurrentBufferID()
        if not self.enabled:
            # 비활성화 상태에서 이전에 스타일링되었던 백그라운드 탭으로 전환 시 지연 원복 후 콜백 정리
            if buf_id in self._styled_buffers:
                ed = self.npp.editor
                slot = self._view_slot(ed)
                try:
                    if self.npp.notepad.getLangType() == self.npp.LANGTYPE.TXT:
                        clear_editor_styling(
                            ed,
                            orig_metrics=self._orig_view_metrics.get(slot),
                            warn_indic_id=self._warn_indic_id,
                        )
                    else:
                        if slot in self._orig_view_metrics:
                            _restore_view_metrics(ed, orig_metrics=self._orig_view_metrics.get(slot))
                        doc_len = ed.getLength()
                        if doc_len > 0:
                            ed.setIndicatorCurrent(self._warn_indic_id)
                            ed.indicatorClearRange(0, doc_len)
                except Exception as exc:
                    _log_exception('ctrl.lazy_revert_buffer', exc, npp_mod=self.npp, buf_id=buf_id)
                self._styled_buffers.discard(buf_id)
                self._styled_doc_ptrs.pop(buf_id, None)
            if buf_id in self._orig_lang_types:
                orig_lt = self._orig_lang_types.pop(buf_id)
                try:
                    self.npp.notepad.setLangType(orig_lt)
                except Exception as exc:
                    _log_exception('ctrl.restore_lang_type', exc, npp_mod=self.npp, buf_id=buf_id, orig_lt=orig_lt)
            self._maybe_clear_buffer_callback()
            return

        lang_changed_code = getattr(self.npp.NOTIFICATION, 'LANGCHANGED', None)
        if isinstance(args, dict) and lang_changed_code is not None and args.get('code') == lang_changed_code:
            target_bid = args.get('bufferID')
            chk_bid = buf_id if target_bid is None else target_bid
            b_lang = self._get_buffer_lang_safe(chk_bid, buf_id)
            if b_lang is not None and b_lang != self.npp.LANGTYPE.TXT:
                self._non_txt_buffers.add(chk_bid)
                if chk_bid in self._opted_in_buffers:
                    self._opted_in_buffers.discard(chk_bid)
                    self._orig_lang_types.pop(chk_bid, None)
                if chk_bid != buf_id:
                    self._styled_buffers.discard(chk_bid)
                    self._styled_doc_ptrs.pop(chk_bid, None)
                    for s_idx in (0, 1):
                        self._last_state.pop((chk_bid, s_idx), None)
                        self._line_cache.pop((chk_bid, s_idx), None)
            elif b_lang == self.npp.LANGTYPE.TXT:
                self._non_txt_buffers.discard(chk_bid)

        for s_idx in (0, 1):
            self._last_state.pop((buf_id, s_idx), None)
            self._line_cache.pop((buf_id, s_idx), None)
        self._configured_views.clear()
        self.style_active_editor(force=True)

    def on_update_ui(self, args):
        """Scintilla UPDATEUI 이벤트(텍스트 변경 또는 커서/선택 이동) 발생 시 활성 뷰 스타일을 갱신합니다."""
        if not self.enabled or self._is_styling or getattr(self, '_is_mutating', False):
            return
        gc_was_on = gc.isenabled()
        if gc_was_on:
            gc.disable()
        try:
            ui_cfg_sig = (REVEAL_MODE, bool(WARN_MISSING_SPACE), int(LARGE_FONT_DELTA), bool(ALLOW_MULTILINE))
            if self._last_ui_cfg_sig is not None and self._last_ui_cfg_sig != ui_cfg_sig:
                self._last_ui_cfg_sig = ui_cfg_sig
                self.style_active_editor(force=True, selection_only=False)
                return
            self._last_ui_cfg_sig = ui_cfg_sig
            updated = args.get('updated', 3) if isinstance(args, dict) else 3
            watch_mask = 1 if REVEAL_MODE == 'never' else 3
            if not (updated & watch_mask):
                return
            sel_only = (REVEAL_MODE != 'never') and ((updated & 1) == 0) and ((updated & 2) != 0)
            self.style_active_editor(force=False, selection_only=sel_only)
        except Exception as exc:
            _log_exception('ctrl.on_update_ui', exc, npp_mod=self.npp, args=args)
        finally:
            if gc_was_on:
                gc.enable()

    def enable(self, manual_on_current_tab=False):
        """사내메신저 테마 콜백을 활성화하고 대상(.txt 또는 수동 지정) 탭에 즉시 스타일을 적용합니다."""
        _resolve_npp_mod_optional(self.npp)
        _log_boot_diagnostics_once(self.npp)
        self._ensure_callbacks()
        self.enabled = True
        buf_id = None
        cur_lang = None
        if manual_on_current_tab:
            buf_id = self.npp.notepad.getCurrentBufferID()
            self._opted_in_buffers.add(buf_id)
            self._non_txt_buffers.discard(buf_id)
            cur_lang = self.npp.notepad.getLangType()
            if cur_lang != self.npp.LANGTYPE.TXT:
                self._orig_lang_types.setdefault(buf_id, cur_lang)
                prev_styling = self._is_styling
                self._is_styling = True
                try:
                    self.npp.notepad.setLangType(self.npp.LANGTYPE.TXT)
                finally:
                    self._is_styling = prev_styling
        _debug_log(
            'INFO',
            'ctrl.enable',
            npp_mod=self.npp,
            manual_on_current_tab=manual_on_current_tab,
            buf_id=buf_id,
            orig_lang=cur_lang,
            reveal_mode=REVEAL_MODE,
        )
        self._last_state.clear()
        self._line_cache.clear()
        self._buf_hot_lines.clear()
        self._last_active_slot.clear()
        self._configured_views.clear()
        self.style_active_editor(force=True)

    def disable(self):
        """사내메신저 테마를 비활성화하고 스타일링된 버퍼만 선별 원복합니다(타 언어 구문 강조 보존)."""
        self.enabled = False
        self._clear_update_callback()
        self._last_state.clear()
        self._line_cache.clear()
        self._buf_hot_lines.clear()
        self._last_active_slot.clear()
        self._configured_views.clear()
        self._opted_in_buffers.clear()

        cur_buf_id = self.npp.notepad.getCurrentBufferID()
        active_ed = self.npp.editor
        active_slot = self._view_slot(active_ed)
        _debug_log(
            'INFO',
            'ctrl.disable',
            npp_mod=self.npp,
            cur_buf_id=cur_buf_id,
            active_slot=active_slot,
            styled_buffers=len(self._styled_buffers),
        )

        for idx, view in enumerate((self.npp.editor1, self.npp.editor2)):
            if idx in self._orig_view_metrics:
                _restore_view_metrics(view, orig_metrics=self._orig_view_metrics.get(idx))

        if cur_buf_id in self._styled_buffers:
            try:
                if self.npp.notepad.getLangType() == self.npp.LANGTYPE.TXT:
                    clear_editor_styling(
                        active_ed,
                        orig_metrics=self._orig_view_metrics.get(active_slot),
                        warn_indic_id=self._warn_indic_id,
                    )
                else:
                    doc_len = active_ed.getLength()
                    if doc_len > 0:
                        active_ed.setIndicatorCurrent(self._warn_indic_id)
                        active_ed.indicatorClearRange(0, doc_len)
            except Exception as exc:
                _log_exception('ctrl.disable_clear_active', exc, npp_mod=self.npp, buf_id=cur_buf_id)
            self._styled_buffers.discard(cur_buf_id)
            self._styled_doc_ptrs.pop(cur_buf_id, None)

        other_slot = 1 - active_slot
        other_view = self.npp.editor2 if other_slot == 1 else self.npp.editor1
        if other_view is not active_ed and self._styled_doc_ptrs and hasattr(other_view, 'getDocPointer'):
            try:
                other_ptr = other_view.getDocPointer()
                matched_bufs = [bid for bid, dptr in self._styled_doc_ptrs.items() if dptr == other_ptr]
                if matched_bufs:
                    other_is_txt = True
                    if hasattr(other_view, 'getLexer'):
                        try:
                            other_is_txt = (other_view.getLexer() in (0, 1))
                        except Exception:
                            other_is_txt = True
                    for bid in matched_bufs:
                        if bid in self._non_txt_buffers:
                            other_is_txt = False
                        else:
                            bl = self._get_buffer_lang_safe(bid, cur_buf_id)
                            if bl is not None and bl != self.npp.LANGTYPE.TXT:
                                other_is_txt = False
                    if other_is_txt:
                        clear_editor_styling(
                            other_view,
                            orig_metrics=self._orig_view_metrics.get(other_slot),
                            warn_indic_id=self._warn_indic_id,
                        )
                    else:
                        doc_len = other_view.getLength()
                        if doc_len > 0:
                            other_view.setIndicatorCurrent(self._warn_indic_id)
                            other_view.indicatorClearRange(0, doc_len)
                    for bid in matched_bufs:
                        self._styled_buffers.discard(bid)
                        self._styled_doc_ptrs.pop(bid, None)
            except Exception as exc:
                _log_exception('ctrl.disable_clear_other_view', exc, npp_mod=self.npp, other_slot=other_slot)

        if cur_buf_id in self._orig_lang_types:
            orig_lt = self._orig_lang_types.pop(cur_buf_id)
            try:
                self.npp.notepad.setLangType(orig_lt)
            except Exception as exc:
                _log_exception('ctrl.disable_restore_lang', exc, npp_mod=self.npp, buf_id=cur_buf_id, orig_lt=orig_lt)

        self._maybe_clear_buffer_callback()
        self.set_status(u"[사내메신저 테마: 꺼짐] 원본 기호('((', '[[', '**') 전체 표시")

    def toggle(self, prompt_startup=False):
        """사내메신저 테마의 켜짐/꺼짐 상태를 디바운스 보호와 함께 전환합니다(대기 탭에서는 현재 탭 수동 활성화)."""
        now = time.time()
        if now - self._last_toggle_ts < 0.25:
            _debug_log('DEBUG', 'ctrl.toggle_debounced', npp_mod=self.npp)
            return
        self._last_toggle_ts = now
        if self.enabled and self._is_target_buffer():
            self.disable()
        else:
            was_enabled = self.enabled
            self.enable(manual_on_current_tab=True)
            if prompt_startup and not was_enabled:
                maybe_prompt_auto_startup(self.npp)

    def _update_status_bar(self, is_target=True):
        """현재 탭의 테마 활성/대기/대용량 생략 상태를 사용자 친화적 한국어 라벨로 상태 표시줄에 갱신합니다."""
        if not self.enabled:
            self.set_status(u'[사내메신저 테마: 꺼짐]')
        elif not is_target:
            self.set_status(
                u'[사내메신저 테마: 대기 - 일반 텍스트(.txt) 전용 | 이 탭에 켜려면 플러그인 → Python Script → Scripts → messenger_theme 실행]'
            )
        else:
            mode_labels = {
                'smart': u'스마트 숨김',
                'never': u'항상 숨김',
                'line': u'현재 줄 표시',
                'always': u'항상 표시',
            }
            mode_ko = mode_labels.get(REVEAL_MODE, u'%s' % REVEAL_MODE)
            self.set_status(
                u'[사내메신저 테마: 켜짐 (%s)] (( 파랑 )) | [[ 빨강 ]] | ((( 큰 파랑+밑줄 ))) | [[[ 큰 빨강+밑줄 ]]] | **굵은 볼드체**'
                % mode_ko
            )

    def set_status(self, msg):
        """Notepad++ 상태 표시줄의 문서 형식 섹션에 안내 문자열을 예외 없이 공개 기록합니다."""
        self._set_status(msg)

    def _set_status(self, msg):
        """Notepad++ 상태 표시줄의 문서 형식 섹션에 안내 문자열을 예외 없이 기록합니다."""
        try:
            self.npp.notepad.setStatusBar(self.npp.STATUSBARSECTION.DOCTYPE, _to_utf8_arg(msg))
        except Exception as exc:
            _log_exception('ctrl.setStatusBar', exc, npp_mod=self.npp)


# ===========================================================================
# 선택 영역 · 무선택 커서 스마트 감싸기 · 스타일 교체 · 토글 해제 엔진 (v2.4)
# ===========================================================================
def _split_line_ending(line_str):
    """문자열 끝의 개행 시퀀스(\r\n, \n, \r)와 본문을 분리합니다."""
    if line_str.endswith('\r\n'):
        return line_str[:-2], '\r\n'
    if line_str.endswith('\n'):
        return line_str[:-1], '\n'
    if line_str.endswith('\r'):
        return line_str[:-1], '\r'
    return line_str, ''


def _split_indent(body, codepage=65001):
    """줄 앞부분의 수평 들여쓰기 공백과 본문을 코드페이지 안전하게 분리합니다."""
    raw = to_buffer_bytes(body, codepage=codepage)
    pos = 0
    n = len(raw)
    while pos < n:
        wl = _hspace_len_at(raw, pos, n, codepage=codepage)
        if wl <= 0:
            break
        pos += wl
    if pos == 0:
        return '', body
    return from_buffer_bytes(raw[:pos], codepage), from_buffer_bytes(raw[pos:], codepage)


def _split_trailing_hspace(core, codepage=65001):
    """줄 뒷부분의 후행 수평 공백과 본문을 코드페이지 안전하게 분리합니다."""
    raw = to_buffer_bytes(core, codepage=codepage)
    end = len(raw)
    while end > 0:
        wl = _hspace_len_ending_at(raw, end, 0, codepage=codepage)
        if wl <= 0:
            break
        end -= wl
    if end == len(raw):
        return core, ''
    return from_buffer_bytes(raw[:end], codepage), from_buffer_bytes(raw[end:], codepage)


def _unwrap_exact(text, open_tok, close_tok, codepage=65001):
    """
    단일 스팬이 text 전체 [0 .. len]을 정확히 감싸고 있을 때만 해제합니다.
    '(( a )) (( b ))' 또는 '**a** **b**' 같은 형제 스팬을 잘못 단일 스팬으로 오판하지 않습니다.
    """
    open_sym = open_tok.rstrip(' ')
    close_sym = close_tok.lstrip(' ')
    if not (text.startswith(open_sym) and text.endswith(close_sym) and len(text) > len(open_sym) + len(close_sym)):
        return text, False

    raw = to_buffer_bytes(text, codepage=codepage)
    spans = _parse_segment(raw, 0, len(raw), codepage=codepage)
    expected_flag = None
    for o_cand, c_cand, fl in _BRACKET_STYLES:
        if (o_cand, c_cand) == (open_tok, close_tok):
            expected_flag = fl
            break
    if open_tok == '**' and close_tok == '**':
        expected_flag = FLAG_BOLD

    for os_, oe_, cs_, ce_, fl_ in spans:
        if os_ == 0 and ce_ == len(raw):
            if expected_flag is None or fl_ == expected_flag:
                return from_buffer_bytes(raw[oe_:cs_], codepage), True
    return text, False


def _strip_bold_markers_in_bytes(raw_slice, codepage=65001):
    """바이트 구간 내부의 매칭된 **...** 볼드 마커만 제거하여 중첩 **** 오염을 막습니다."""
    spans = _parse_segment(raw_slice, 0, len(raw_slice), codepage=codepage)
    bold_cuts = []
    for os_, oe_, cs_, ce_, fl_ in spans:
        if fl_ == FLAG_BOLD:
            bold_cuts.append((os_, oe_))
            bold_cuts.append((cs_, ce_))
    if not bold_cuts:
        return raw_slice
    bold_cuts.sort()
    out = []
    cur = 0
    for s_cut, e_cut in bold_cuts:
        if s_cut > cur:
            out.append(raw_slice[cur:s_cut])
        cur = max(cur, e_cut)
    if cur < len(raw_slice):
        out.append(raw_slice[cur:])
    return b''.join(out)


def _strip_bracket_markers_in_bytes(raw_slice, codepage=65001):
    """바이트 구간 내부의 매칭된 괄호 강조 마커(필수 공백 포함)를 평탄화합니다."""
    spans = _parse_segment(raw_slice, 0, len(raw_slice), codepage=codepage)
    br_cuts = []
    for os_, oe_, cs_, ce_, fl_ in spans:
        if fl_ & (FLAG_BLUE | FLAG_RED):
            br_cuts.append((os_, oe_))
            br_cuts.append((cs_, ce_))
    if not br_cuts:
        return raw_slice
    br_cuts.sort()
    out = []
    cur = 0
    for s_cut, e_cut in br_cuts:
        if s_cut > cur:
            out.append(raw_slice[cur:s_cut])
        cur = max(cur, e_cut)
    if cur < len(raw_slice):
        out.append(raw_slice[cur:])
    return b''.join(out)


def _is_stars_or_hspace_only(raw_b, codepage=65001):
    """바이트 구간이 별표(*)와 수평 공백만으로 구성되어 실질 텍스트가 없는지 확인합니다."""
    if not raw_b:
        return False
    has_star = False
    i = 0
    n = len(raw_b)
    while i < n:
        if raw_b[i:i + 1] == b'*':
            has_star = True
            i += 1
            continue
        ws = _hspace_len_at(raw_b, i, n, codepage=codepage)
        if ws > 0:
            i += ws
            continue
        return False
    return has_star


def _has_exact_or_bold_wrapped_style(text, open_tok, close_tok, codepage=65001):
    """대상 문자열이 지정 강조 기호(볼드 중첩 및 외곽 별표 클러스터 포함)로 이미 감싸져 있는지 판별합니다."""
    u1, ok1 = _unwrap_exact(text, open_tok, close_tok, codepage=codepage)
    if ok1:
        return u1, True
    if (open_tok, close_tok) in _BRACKET_PAIR_SET:
        ib, ok_b = _unwrap_exact(text, '**', '**', codepage=codepage)
        if ok_b:
            u2, ok2 = _unwrap_exact(ib, open_tok, close_tok, codepage=codepage)
            if ok2:
                return '**' + u2 + '**', True
    elif open_tok == '**' and close_tok == '**':
        for o_br, c_br, _ in _BRACKET_STYLES:
            ibr, ok_br = _unwrap_exact(text, o_br, c_br, codepage=codepage)
            if ok_br:
                u2, ok2 = _unwrap_exact(ibr, '**', '**', codepage=codepage)
                if ok2:
                    return o_br + u2 + c_br, True
        raw_t = to_buffer_bytes(text, codepage=codepage)
        b_sps = [sp for sp in _parse_segment(raw_t, 0, len(raw_t), codepage=codepage) if sp[4] == FLAG_BOLD]
        if len(b_sps) == 1:
            os_, oe_, cs_, ce_, _ = b_sps[0]
            if raw_t[:os_] == (b'*' * os_) and raw_t[ce_:] == (b'*' * (len(raw_t) - ce_)):
                unw_b = raw_t[:os_] + raw_t[oe_:cs_] + raw_t[ce_:]
                return from_buffer_bytes(unw_b, codepage=codepage), True
    return text, False


def _replace_competing_bracket(core, open_tok, close_tok, codepage=65001, allow_same_unwrap=True):
    """기존 괄호 강조를 동일 키 해제하거나 타 색상·크기 괄호 강조로 원자적 교체합니다."""
    for o2, c2, _ in _BRACKET_STYLES:
        if (o2, c2) != (open_tok, close_tok):
            u2, ok2 = _unwrap_exact(core, o2, c2, codepage=codepage)
            if ok2:
                return open_tok + u2 + close_tok, True

    inner_bold, is_outer_bold = _unwrap_exact(core, '**', '**', codepage=codepage)
    if is_outer_bold:
        u_same, ok_same = _unwrap_exact(inner_bold, open_tok, close_tok, codepage=codepage)
        if ok_same:
            return ('**' + u_same + '**', True) if allow_same_unwrap else (core, True)
        for o2, c2, _ in _BRACKET_STYLES:
            if (o2, c2) != (open_tok, close_tok):
                u2, ok2 = _unwrap_exact(inner_bold, o2, c2, codepage=codepage)
                if ok2:
                    return '**' + open_tok + u2 + close_tok + '**', True

    return core, False


def _normalize_inner_bold_if_needed(target_str, open_tok, close_tok, codepage=65001):
    """볼드 감싸기 시 내부에 산재한 부분 ** 마커를 평탄화해 중첩 깨짐을 방지합니다."""
    if open_tok == '**' and close_tok == '**':
        tb = _strip_bold_markers_in_bytes(to_buffer_bytes(target_str, codepage=codepage), codepage=codepage)
        return from_buffer_bytes(tb, codepage=codepage)
    return target_str


def _split_list_bullet_prefix(core_str, preserve_indent=True, codepage=65001):
    """줄 본문 앞의 목록 불릿·번호 접두사('- ', '+ ', '* ', '• ', '· ', '※ ', '1. ', '1) ')를 코드페이지 무관 분리합니다."""
    empty_s = b'' if isinstance(core_str, bytes) else ''
    if not preserve_indent:
        return empty_s, core_str
    c_raw = to_buffer_bytes(core_str, codepage=codepage)
    enc = _codepage_to_encoding(codepage)
    u_core = c_raw.decode(enc, 'replace')
    m_u = _LIST_BULLET_PREFIX_RE.match(u_core)
    if m_u:
        pre_b = m_u.group(0).encode(enc, 'replace')
        if c_raw.startswith(pre_b):
            rem_raw = c_raw[len(pre_b):]
            if not _is_whitespace_only(rem_raw, 0, len(rem_raw), codepage=codepage):
                return from_buffer_bytes(pre_b, codepage=codepage), from_buffer_bytes(rem_raw, codepage=codepage)
    return empty_s, core_str


def _wrap_multiline_text(sel_text, open_tok, close_tok, preserve_indent=True, codepage=65001):
    """단일·다중 줄 선택 텍스트에 들여쓰기·불릿 보존 및 일괄 토글/감싸기 규칙을 적용합니다."""
    lines = sel_text.splitlines(True)
    if not lines:
        return open_tok + close_tok

    is_bracket = (open_tok, close_tok) in _BRACKET_PAIR_SET

    if len(lines) == 1:
        body, eol = _split_line_ending(lines[0])
        body_raw_1 = to_buffer_bytes(body, codepage=codepage)
        if _is_whitespace_only(body_raw_1, 0, len(body_raw_1), codepage=codepage):
            return sel_text if eol else (open_tok + body + close_tok)

        indent, core = _split_indent(body, codepage=codepage) if preserve_indent else ('', body)
        lead_sp, after_lead = _split_indent(core, codepage=codepage)
        mid, trail_sp = _split_trailing_hspace(after_lead, codepage=codepage)
        target = mid if mid else core
        wrap_prefix = indent + (lead_sp if mid else '')
        wrap_suffix = (trail_sp if mid else '') + eol

        unwrapped, ok = _has_exact_or_bold_wrapped_style(target, open_tok, close_tok, codepage=codepage)
        if ok:
            return wrap_prefix + unwrapped + wrap_suffix

        if is_bracket:
            rep_core, rep_ok = _replace_competing_bracket(
                target, open_tok, close_tok, codepage=codepage, allow_same_unwrap=True
            )
            if rep_ok:
                return wrap_prefix + rep_core + wrap_suffix

        if open_tok == '**' and close_tok == '**' and _is_stars_or_hspace_only(to_buffer_bytes(target, codepage=codepage), codepage=codepage):
            return sel_text
        clean_target = _normalize_inner_bold_if_needed(target, open_tok, close_tok, codepage=codepage)
        return wrap_prefix + open_tok + clean_target + close_tok + wrap_suffix

    def _split_bullet(c_str):
        """목록 불릿 접두사('- ', '* ', '• ' 등)를 강조 기호 바깥으로 분리합니다."""
        return _split_list_bullet_prefix(c_str, preserve_indent=preserve_indent, codepage=codepage)

    non_empty_targets = []
    for ln in lines:
        body, _ = _split_line_ending(ln)
        body_raw = to_buffer_bytes(body, codepage=codepage)
        if not _is_whitespace_only(body_raw, 0, len(body_raw), codepage=codepage):
            _, core0 = _split_indent(body, codepage=codepage) if preserve_indent else ('', body)
            _, core = _split_bullet(core0)
            _, after_l = _split_indent(core, codepage=codepage)
            mid_t, _ = _split_trailing_hspace(after_l, codepage=codepage)
            non_empty_targets.append(mid_t or core)

    all_wrapped = bool(non_empty_targets) and all(
        _has_exact_or_bold_wrapped_style(t, open_tok, close_tok, codepage=codepage)[1]
        for t in non_empty_targets
    )

    out = []
    for ln in lines:
        body, eol = _split_line_ending(ln)
        body_raw = to_buffer_bytes(body, codepage=codepage)
        if _is_whitespace_only(body_raw, 0, len(body_raw), codepage=codepage):
            out.append(ln)
            continue
        indent, core0 = _split_indent(body, codepage=codepage) if preserve_indent else ('', body)
        bullet_pre, core = _split_bullet(core0)
        lead_sp, after_lead = _split_indent(core, codepage=codepage)
        mid, trail_sp = _split_trailing_hspace(after_lead, codepage=codepage)
        target = mid if mid else core
        wrap_prefix = indent + bullet_pre + (lead_sp if mid else '')
        wrap_suffix = (trail_sp if mid else '') + eol

        if all_wrapped:
            unw, _ = _has_exact_or_bold_wrapped_style(target, open_tok, close_tok, codepage=codepage)
            out.append(wrap_prefix + unw + wrap_suffix)
            continue

        if _has_exact_or_bold_wrapped_style(target, open_tok, close_tok, codepage=codepage)[1]:
            out.append(ln)
            continue

        if is_bracket:
            rep_core, rep_ok = _replace_competing_bracket(
                target, open_tok, close_tok, codepage=codepage, allow_same_unwrap=False
            )
            if rep_ok:
                out.append(wrap_prefix + rep_core + wrap_suffix)
                continue

        if open_tok == '**' and close_tok == '**' and _is_stars_or_hspace_only(to_buffer_bytes(target, codepage=codepage), codepage=codepage):
            out.append(ln)
            continue
        clean_target = _normalize_inner_bold_if_needed(target, open_tok, close_tok, codepage=codepage)
        out.append(wrap_prefix + open_tok + clean_target + close_tok + wrap_suffix)
    return ''.join(out)


def _match_outer_delimiter_around(get_range, doc_len, s_pos, e_pos, codepage=65001):
    """선택 영역 바로 바깥에 맞닿은 강조 여닫는 기호 쌍이 있으면 전체 스팬 경계를 반환합니다."""
    for o_tok, c_tok, _ in _BRACKET_STYLES:
        ol = len(o_tok)
        cl = len(c_tok)
        if s_pos >= ol and (e_pos + cl <= doc_len):
            before = get_range(s_pos - ol, s_pos)
            after = get_range(e_pos, e_pos + cl)
            if before == o_tok and after == c_tok:
                prev_ch = get_range(s_pos - ol - 1, s_pos - ol) if (s_pos > ol) else ''
                next_ch = get_range(e_pos + cl, e_pos + cl + 1) if (e_pos + cl < doc_len) else ''
                if o_tok == '(( ' and prev_ch == '(' and next_ch == ')':
                    continue
                if o_tok == '[[ ' and prev_ch == '[' and next_ch == ']':
                    continue
                if _unwrap_exact(get_range(s_pos - ol, e_pos + cl), o_tok, c_tok, codepage=codepage)[1]:
                    return (o_tok, c_tok)
    return None


def _is_word_boundary_byte(b_ch):
    """무선택 커서 자동 단어 확장 시 공백·개행·구두점 경계 바이트인지 판별합니다."""
    return b_ch in (b' ', b'\t', b'\r', b'\n', b'(', b')', b'[', b']', b'*')


def _find_word_around_caret(line_raw, rel_caret, codepage=65001, min_offset=0):
    """드래그 선택이 없을 때 캐럿이 접한 단어의 시작·종료 바이트 오프셋을 DBCS 안전하게 탐색합니다."""
    n = len(line_raw)
    if rel_caret <= min_offset or rel_caret > n or min_offset >= n:
        return None

    # UTF-8 다중 바이트(이모지·결합 자모) 및 CJK 2바이트(CP949/932/936/950 트레일 바이트 0x5B 등) 문자 경계 토큰화
    tokens = []
    pos = min_offset
    caret_tok_idx = None
    while pos < n:
        hs = _hspace_len_at(line_raw, pos, n, codepage=codepage)
        if hs > 0:
            clen = hs
            is_delim = True
        else:
            clen = _char_len_at(line_raw, pos, n, codepage=codepage)
            if clen <= 0:
                clen = 1
            is_delim = (clen == 1 and _is_word_boundary_byte(line_raw[pos:pos + 1]))
        t_end = min(n, pos + clen)
        if pos < rel_caret < t_end:
            caret_tok_idx = len(tokens)
        tokens.append((pos, t_end, is_delim))
        pos = t_end

    if not tokens:
        return None

    if caret_tok_idx is not None:
        if tokens[caret_tok_idx][2]:
            return None
        left_idx = caret_tok_idx
        right_idx = caret_tok_idx
    else:
        prev_idx = None
        next_idx = None
        for idx, (ts, te, _) in enumerate(tokens):
            if te == rel_caret:
                prev_idx = idx
            if ts == rel_caret:
                next_idx = idx
        # 커서 바로 왼쪽이 반드시 단어 문자여야 함 ('끝 |' 또는 BOM 직후에서는 빈 기호 쌍 삽입 유지)
        if prev_idx is None or tokens[prev_idx][2]:
            return None
        # 커서 오른쪽이 1바이트 구분 기호('(', ')', '[', ']', '*')에 맞닿아 있으면 기존 스팬 경계이므로 제외
        if next_idx is not None:
            ns, ne, _ = tokens[next_idx]
            if (ne - ns) == 1 and line_raw[ns:ne] in (b'(', b')', b'[', b']', b'*'):
                return None
        left_idx = prev_idx
        right_idx = prev_idx

    while left_idx > 0 and not tokens[left_idx - 1][2]:
        left_idx -= 1
    while (right_idx + 1) < len(tokens) and not tokens[right_idx + 1][2]:
        right_idx += 1

    w_start = tokens[left_idx][0]
    w_end = tokens[right_idx][1]
    if w_end > w_start:
        return (w_start, w_end)
    return None


def _supports_editor_line_queries(ed, get_range):
    """에디터 객체가 줄 번호·줄 시작/끝 오프셋 및 바이트 범위 조회 API를 모두 지원하는지 판별합니다."""
    if get_range is None or not hasattr(ed, 'lineFromPosition'):
        return False
    return hasattr(ed, 'positionFromLine') and hasattr(ed, 'getLineEndPosition')


def _is_triple_inner_ambiguous_pair(open_tok, prev_ch, next_ch):
    """삼중 괄호('((( )))', '[[[ ]]]')의 안쪽 2중 기호가 바깥 1겹과 분리 매칭되는 오판을 차단합니다."""
    if open_tok in ('(( ', b'(( '):
        return (prev_ch in ('(', b'(')) and (next_ch in (')', b')'))
    if open_tok in ('[[ ', b'[[ '):
        return (prev_ch in ('[', b'[')) and (next_ch in (']', b']'))
    return False


def _try_toggle_empty_delimiter_pair(ed, cp, line_raw, l_start, rel_caret, open_tok, close_tok, is_bracket):
    """빈 기호 쌍('(( | ))', '[[ | ]]', '**|**') 정중앙 캐럿에서 단축키 실행 시 해제·교체·중첩을 처리합니다."""
    o_len = len(open_tok)
    empty_pairs = (('((( ', ' )))'), ('[[[ ', ' ]]]'), ('(( ', ' ))'), ('[[ ', ' ]]'), ('**', '**'))
    for eo_str, ec_str in empty_pairs:
        eo_b = to_buffer_bytes(eo_str, cp)
        ec_b = to_buffer_bytes(ec_str, cp)
        eol_b, ecl_b = len(eo_b), len(ec_b)
        bounds_ok = (rel_caret >= eol_b) and (rel_caret + ecl_b <= len(line_raw))
        if not bounds_ok:
            continue
        if line_raw[rel_caret - eol_b:rel_caret] != eo_b or line_raw[rel_caret:rel_caret + ecl_b] != ec_b:
            continue
        # empty_pairs orders 3-bracket pairs before 2-bracket pairs so '(((  )))' matches '((( ' first
        pair_start = l_start + rel_caret - eol_b
        pair_end = l_start + rel_caret + ecl_b
        _select_range(ed, pair_start, pair_end)
        if (eo_str, ec_str) == (open_tok, close_tok):
            ed.replaceSel(from_buffer_bytes(b'', cp))
            _select_range(ed, pair_start, pair_start)
        elif is_bracket and eo_str != '**':
            ed.replaceSel(open_tok + close_tok)
            _select_range(ed, pair_start + o_len, pair_start + o_len)
        elif (not is_bracket) and eo_str != '**':
            ed.replaceSel(eo_str + open_tok + close_tok + ec_str)
            _select_range(ed, pair_start + eol_b + o_len, pair_start + eol_b + o_len)
        else:
            if _try_swap_outer_bracket_around_empty_bold(
                ed, cp, line_raw, l_start, (rel_caret - eol_b, rel_caret + ecl_b), (open_tok, close_tok)
            ):
                return True
            ed.replaceSel(open_tok + eo_str + ec_str + close_tok)
            _select_range(ed, pair_start + o_len + eol_b, pair_start + o_len + eol_b)
        return True
    return False


def _try_swap_outer_bracket_around_empty_bold(ed, cp, line_raw, l_start, inner_bounds, target_pair):
    """빈 볼드('****') 바깥을 감싼 기존 빈 괄호 쌍('(( **** ))' 등)이 있으면 중첩 대신 교체·해제합니다."""
    b_start, b_end = inner_bounds
    open_tok, close_tok = target_pair
    br_pairs = (('((( ', ' )))'), ('[[[ ', ' ]]]'), ('(( ', ' ))'), ('[[ ', ' ]]'))
    for bo_s, bc_s in br_pairs:
        bo_b, bc_b = to_buffer_bytes(bo_s, cp), to_buffer_bytes(bc_s, cp)
        bol, bcl = len(bo_b), len(bc_b)
        if b_start < bol or (b_end + bcl > len(line_raw)):
            continue
        if line_raw[b_start - bol:b_start] != bo_b or line_raw[b_end:b_end + bcl] != bc_b:
            continue
        out_s = l_start + b_start - bol
        out_e = l_start + b_end + bcl
        bold_pair = from_buffer_bytes(b'****', cp)
        _select_range(ed, out_s, out_e)
        if (bo_b, bc_b) == (to_buffer_bytes(open_tok, cp), to_buffer_bytes(close_tok, cp)):
            ed.replaceSel(bold_pair)
            _select_range(ed, out_s + 2, out_s + 2)
        else:
            ed.replaceSel(open_tok + bold_pair + close_tok)
            _select_range(ed, out_s + len(open_tok) + 2, out_s + len(open_tok) + 2)
        return True
    return False


def _try_toggle_enclosing_bold_at_caret(ed, cp, line_raw, l_start, rel_caret, enclosing):
    """무선택 캐럿이 기존 스팬 내부/경계에 있을 때 볼드(Ctrl+Alt+5) 토글 또는 중첩 감싸기를 수행합니다."""
    bold_sps = [sp for sp in enclosing if sp[4] == FLAG_BOLD]
    outer_br_sps = [sp for sp in enclosing if (sp[4] & (FLAG_BLUE | FLAG_RED))]
    if bold_sps:
        os_, oe_, cs_, ce_, _ = bold_sps[0]
        inner_b = line_raw[oe_:cs_]
        delta_b = len(inner_b) - (ce_ - os_)
        _select_range(ed, l_start + os_, l_start + ce_)
        ed.replaceSel(from_buffer_bytes(inner_b, cp))
        if outer_br_sps and rel_caret >= outer_br_sps[0][2]:
            new_pos = l_start + outer_br_sps[0][3] + delta_b
        else:
            new_pos = l_start + os_ + len(inner_b) + max(0, rel_caret - ce_)
        _select_range(ed, new_pos, new_pos)
        return True

    os_, oe_, cs_, ce_, _ = enclosing[0]
    raw_inner_b = line_raw[oe_:cs_]
    if _is_stars_or_hspace_only(raw_inner_b, codepage=cp):
        outer_wrapped_b = b'**' + line_raw[os_:ce_] + b'**'
        _select_range(ed, l_start + os_, l_start + ce_)
        ed.replaceSel(from_buffer_bytes(outer_wrapped_b, cp))
        new_outer_end = l_start + os_ + len(outer_wrapped_b)
        _select_range(ed, new_outer_end, new_outer_end)
        return True

    inner_sps = _parse_segment(raw_inner_b, 0, len(raw_inner_b), codepage=cp)
    full_bold = [sp for sp in inner_sps if sp[4] == FLAG_BOLD and sp[0] == 0 and sp[3] == len(raw_inner_b)]
    if full_bold:
        target_b = raw_inner_b[full_bold[0][1]:full_bold[0][2]]
    else:
        target_b = b'**' + _strip_bold_markers_in_bytes(raw_inner_b, codepage=cp) + b'**'
    delta_b = len(target_b) - (cs_ - oe_)
    _select_range(ed, l_start + oe_, l_start + cs_)
    ed.replaceSel(from_buffer_bytes(target_b, cp))
    new_outer_end = l_start + ce_ + delta_b
    _select_range(ed, new_outer_end, new_outer_end)
    return True


def _try_toggle_enclosing_bracket_at_caret(ed, cp, line_raw, l_start, enclosing, open_tok, close_tok):
    """무선택 캐럿이 기존 스팬 내부/경계에 있을 때 괄호 강조(Ctrl+Alt+1~4) 해제·교체·체이닝을 수행합니다."""
    brack_sps = [sp for sp in enclosing if (sp[4] & (FLAG_BLUE | FLAG_RED))]
    if brack_sps:
        os_, oe_, cs_, ce_, fl_ = brack_sps[0]
        inner_b = line_raw[oe_:cs_]
        cur_pair = _FLAG_TO_TOKENS.get(fl_)
        _select_range(ed, l_start + os_, l_start + ce_)
        if cur_pair == (open_tok, close_tok):
            ed.replaceSel(from_buffer_bytes(inner_b, cp))
            new_end = l_start + os_ + len(inner_b)
        else:
            rep_b = to_buffer_bytes(open_tok, cp) + inner_b + to_buffer_bytes(close_tok, cp)
            ed.replaceSel(from_buffer_bytes(rep_b, cp))
            new_end = l_start + os_ + len(rep_b)
        _select_range(ed, new_end, new_end)
        return True

    bold_only_sps = [sp for sp in enclosing if sp[4] == FLAG_BOLD]
    if not bold_only_sps:
        return False
    os_, oe_, cs_, ce_, _ = bold_only_sps[0]
    raw_inner_b = line_raw[oe_:cs_]
    inner_sps = _parse_segment(raw_inner_b, 0, len(raw_inner_b), codepage=cp)
    full_brack = [
        sp for sp in inner_sps
        if (sp[4] & (FLAG_BLUE | FLAG_RED)) and sp[0] == 0 and sp[3] == len(raw_inner_b)
    ]
    if full_brack:
        br_inner_b = raw_inner_b[full_brack[0][1]:full_brack[0][2]]
        cur_pair = _FLAG_TO_TOKENS.get(full_brack[0][4])
        if cur_pair == (open_tok, close_tok):
            target_b = br_inner_b
        else:
            target_b = to_buffer_bytes(open_tok, cp) + br_inner_b + to_buffer_bytes(close_tok, cp)
        delta_b = len(target_b) - (cs_ - oe_)
        _select_range(ed, l_start + oe_, l_start + cs_)
        ed.replaceSel(from_buffer_bytes(target_b, cp))
        new_outer_end = l_start + ce_ + delta_b
        _select_range(ed, new_outer_end, new_outer_end)
        return True

    rep_b = to_buffer_bytes(open_tok, cp) + line_raw[os_:ce_] + to_buffer_bytes(close_tok, cp)
    _select_range(ed, l_start + os_, l_start + ce_)
    ed.replaceSel(from_buffer_bytes(rep_b, cp))
    new_end = l_start + os_ + len(rep_b)
    _select_range(ed, new_end, new_end)
    return True


def _handle_empty_caret_action(ed, get_range, cp, caret_pos, open_tok, close_tok, auto_word_expand=True):
    """무선택 캐럿에서 스팬 토글/교체, 인접 단어 자동 감싸기 또는 빈 템플릿 삽입을 수행합니다."""
    is_bracket = (open_tok, close_tok) in _BRACKET_PAIR_SET
    o_len = len(open_tok)

    if _supports_editor_line_queries(ed, get_range):
        line_no = ed.lineFromPosition(caret_pos)
        l_start = ed.positionFromLine(line_no)
        l_end = ed.getLineEndPosition(line_no)
        if l_end > l_start:
            line_raw = to_buffer_bytes(get_range(l_start, l_end), codepage=cp)
            if len(line_raw) == (l_end - l_start):
                bom_len = 3 if (l_start == 0 and line_raw.startswith(codecs.BOM_UTF8)) else 0
                if l_start == 0 and caret_pos < bom_len:
                    caret_pos = bom_len
                rel_caret = caret_pos - l_start
                if _try_toggle_empty_delimiter_pair(
                    ed, cp, line_raw, l_start, rel_caret, open_tok, close_tok, is_bracket
                ):
                    return

                spans = _parse_segment(line_raw, bom_len, len(line_raw), codepage=cp)
                enclosing = []
                for sp in spans:
                    e_ce = sp[3]
                    if sp[4] == FLAG_BOLD:
                        while e_ce < len(line_raw) and line_raw[e_ce:e_ce + 1] == b'*':
                            e_ce += 1
                    if sp[0] < rel_caret <= e_ce:
                        enclosing.append(sp)
                enclosing.sort(key=lambda sp: (sp[3] - sp[0]))

                if enclosing:
                    if not is_bracket:
                        if _try_toggle_enclosing_bold_at_caret(ed, cp, line_raw, l_start, rel_caret, enclosing):
                            return
                    elif _try_toggle_enclosing_bracket_at_caret(
                        ed, cp, line_raw, l_start, enclosing, open_tok, close_tok
                    ):
                        return

                if auto_word_expand:
                    word_bounds = _find_word_around_caret(line_raw, rel_caret, codepage=cp, min_offset=bom_len)
                    if word_bounds is not None:
                        ws_rel, we_rel = word_bounds
                        rep_b = to_buffer_bytes(open_tok, cp) + line_raw[ws_rel:we_rel] + to_buffer_bytes(close_tok, cp)
                        _select_range(ed, l_start + ws_rel, l_start + we_rel)
                        ed.replaceSel(from_buffer_bytes(rep_b, cp))
                        new_end = l_start + ws_rel + len(rep_b)
                        _select_range(ed, new_end, new_end)
                        return

    if not is_bracket and get_range is not None:
        doc_l_chk = ed.getLength()
        left_star = (caret_pos > 0 and to_buffer_bytes(get_range(caret_pos - 1, caret_pos), cp) == b'*')
        right_star = (caret_pos < doc_l_chk and to_buffer_bytes(get_range(caret_pos, caret_pos + 1), cp) == b'*')
        if left_star or right_star:
            return
    ed.insertText(caret_pos, open_tok + close_tok)
    _select_range(ed, caret_pos + o_len, caret_pos + o_len)


def _emit_ctrl_status(ctrl, msg):
    """컨트롤러(또는 테스트 스텁)의 공개 set_status 우선 경로로 상태 표시줄 안내를 전달합니다."""
    setter = getattr(ctrl, 'set_status', None) or getattr(ctrl, '_set_status', None)
    if setter is not None:
        setter(msg)


def _check_selection_edit_guards(ed, ctrl):
    """읽기 전용 문서 및 다중·열(직사각형) 선택 상태에서 버퍼 변형을 차단하고 해결 방법을 안내합니다."""
    if hasattr(ed, 'getReadOnly'):
        try:
            if ed.getReadOnly():
                _emit_ctrl_status(
                    ctrl,
                    u'[사내메신저 테마] 읽기 전용 문서입니다. 편집(Edit) → 읽기 전용 해제(Clear Read-Only Flag) 후 단축키를 사용하세요.',
                )
                return False
        except Exception:
            pass
    if hasattr(ed, 'getSelections'):
        try:
            if ed.getSelections() > 1:
                _emit_ctrl_status(
                    ctrl,
                    u'[사내메신저 테마] 다중·열(직사각형) 선택에서는 감싸기가 제한됩니다. 단일 영역만 선택한 뒤 실행하세요.',
                )
                return False
        except Exception:
            pass
    return True


def _find_single_line_target_spans(line_raw, l_spans, bold_spans, rel_s, rel_e, is_bracket, cp):
    """단일 줄 선택 범위와 정확히 대응하는 기존 강조 스팬(여분 공백·비대칭 삼중·내부 볼드 포함)을 탐색합니다."""
    hit_spans = []
    for sp in l_spans:
        os_, oe_, cs_, ce_, fl_ = sp
        is_rel_cat = bool(fl_ & (FLAG_BLUE | FLAG_RED)) if is_bracket else (fl_ == FLAG_BOLD)
        if not is_rel_cat:
            continue
        ext_os, ext_ce = os_, ce_
        pad_pair = (b'(', b')') if (fl_ & FLAG_BLUE) else ((b'[', b']') if (fl_ & FLAG_RED) else (b'*', b'*'))
        while ext_os > 0 and line_raw[ext_os - 1:ext_os] == pad_pair[0]:
            ext_os -= 1
        while ext_ce < len(line_raw) and line_raw[ext_ce:ext_ce + 1] == pad_pair[1]:
            ext_ce += 1

        core_s, core_e = _trim_hspace_bounds(line_raw, oe_, cs_, codepage=cp)
        inner_core_s, inner_core_e = core_s, core_e
        if is_bracket:
            for b_os, b_oe, b_cs, b_ce, _ in bold_spans:
                if b_os == core_s and b_ce == core_e:
                    inner_core_s, inner_core_e = _trim_hspace_bounds(line_raw, b_oe, b_cs, codepage=cp)
                    break
        within_outer = (ext_os <= rel_s) and (rel_e <= ext_ce)
        covers_core = (rel_s <= inner_core_s) and (rel_e >= inner_core_e)
        if within_outer and covers_core:
            hit_spans.append(sp)
    return hit_spans


def _apply_hit_span_toggle_or_swap(ed, cp, line_ctx, hit_span, tok_spec):
    """탐지된 단일 기존 스팬을 동일 단축키면 해제하고 타 단축키면 비대칭 여분 기호까지 흡수해 교체합니다."""
    line_raw, l_start, orig_rel_e, sel_e, eol = line_ctx
    open_tok, close_tok, is_bracket = tok_spec
    os_, oe_, cs_, ce_, fl_ = hit_span
    inner_str = from_buffer_bytes(line_raw[oe_:cs_], cp)
    cur_pair = _FLAG_TO_TOKENS.get(fl_)
    rep_os, rep_ce = os_, ce_
    if is_bracket and cur_pair != (open_tok, close_tok):
        if open_tok == '((( ' and fl_ == FLAG_BLUE:
            if rep_os > 0 and line_raw[rep_os - 1:rep_os] == b'(':
                rep_os -= 1
            if rep_ce < len(line_raw) and line_raw[rep_ce:rep_ce + 1] == b')':
                rep_ce += 1
        elif open_tok == '[[[ ' and fl_ == FLAG_RED:
            if rep_os > 0 and line_raw[rep_os - 1:rep_os] == b'[':
                rep_os -= 1
            if rep_ce < len(line_raw) and line_raw[rep_ce:rep_ce + 1] == b']':
                rep_ce += 1
    suffix_after_ce = from_buffer_bytes(line_raw[rep_ce:orig_rel_e], cp) if orig_rel_e > rep_ce else ''
    rep_end = sel_e if eol else (l_start + max(rep_ce, orig_rel_e))
    _select_range(ed, l_start + rep_os, rep_end)
    rep_core = inner_str if cur_pair == (open_tok, close_tok) else (open_tok + inner_str + close_tok)
    ed.replaceSel(rep_core + suffix_after_ce + eol)
    new_pos = l_start + rep_os + len(to_buffer_bytes(rep_core, cp))
    _select_range(ed, new_pos, new_pos)


def _snap_split_delimiter_bounds(l_spans, rel_s, rel_e):
    """여닫는 강조 기호 바이트 중간을 자르는 부분 드래그 선택을 기호 오염 없이 전체 스팬 경계로 정렬합니다."""
    changed = True
    while changed:
        changed = False
        for os_, oe_, cs_, ce_, _ in l_spans:
            cuts_open = (os_ < rel_s < oe_) or (os_ <= rel_s and rel_e <= oe_)
            cuts_close = (cs_ < rel_e < ce_) or (cs_ <= rel_s and rel_e <= ce_)
            within_span = (os_ <= rel_s) and (rel_e <= ce_)
            if within_span and (cuts_open or cuts_close):
                if (rel_s, rel_e) != (os_, ce_):
                    rel_s, rel_e = os_, ce_
                    changed = True
            elif (os_ < rel_s < oe_) and (rel_s != os_):
                rel_s = os_
                changed = True
            elif (cs_ < rel_e < ce_) and (rel_e != ce_):
                rel_e = ce_
                changed = True
    return rel_s, rel_e


def _resolve_single_line_span_or_expand(ed, get_range, cp, sel_state, tok_spec):
    """단일 줄 선택에서 기존 스팬 즉시 토글/평탄화를 처리하거나 숨김 기호 경계를 확장한 새 선택 상태를 반환합니다."""
    sel, sel_s, sel_e, body, eol, body_bytes_len, body_end_pos = sel_state
    open_tok, close_tok, is_bracket = tok_spec
    line_no = ed.lineFromPosition(sel_s)
    l_start = ed.positionFromLine(line_no)
    l_end = ed.getLineEndPosition(line_no)
    if not (l_start <= sel_s and body_end_pos <= l_end and l_end > l_start):
        return False, sel_state
    line_raw = to_buffer_bytes(get_range(l_start, l_end), cp)
    if len(line_raw) != (l_end - l_start):
        return False, sel_state

    orig_rel_s, orig_rel_e = sel_s - l_start, body_end_pos - l_start
    l_spans = _parse_segment(line_raw, 0, len(line_raw), codepage=cp)
    rel_s, rel_e = _snap_split_delimiter_bounds(l_spans, orig_rel_s, orig_rel_e)
    bold_spans = [sp for sp in l_spans if sp[4] == FLAG_BOLD]
    hit_spans = _find_single_line_target_spans(line_raw, l_spans, bold_spans, rel_s, rel_e, is_bracket, cp)
    if hit_spans:
        hit_spans.sort(key=lambda sp: (sp[3] - sp[0]))
        line_ctx = (line_raw, l_start, orig_rel_e, sel_e, eol)
        _apply_hit_span_toggle_or_swap(ed, cp, line_ctx, hit_spans[0], tok_spec)
        return True, sel_state

    crossed_brackets = []
    changed = True
    while changed:
        changed = False
        for sp in l_spans:
            os_, oe_, cs_, ce_, fl_ = sp
            sp_core_s, sp_core_e = _trim_hspace_bounds(line_raw, oe_, cs_, codepage=cp)
            hits_left = (os_ < rel_s <= sp_core_s) or (oe_ == rel_s)
            if hits_left and (ce_ <= rel_e) and (os_ < rel_s):
                rel_s = os_
                if (fl_ & (FLAG_BLUE | FLAG_RED)) and (sp not in crossed_brackets):
                    crossed_brackets.append(sp)
                changed = True
            hits_right = (sp_core_e <= rel_e < ce_) or (cs_ == rel_e)
            if hits_right and (os_ >= rel_s) and (ce_ > rel_e):
                rel_e = ce_
                if (fl_ & (FLAG_BLUE | FLAG_RED)) and (sp not in crossed_brackets):
                    crossed_brackets.append(sp)
                changed = True

    if is_bracket and len(crossed_brackets) == 1:
        br_in_range = [
            sp for sp in l_spans if (sp[4] & (FLAG_BLUE | FLAG_RED)) and sp[0] >= rel_s and sp[3] <= rel_e
        ]
        if len(br_in_range) == 1 and ((rel_s < br_in_range[0][0]) or (rel_e > br_in_range[0][3])):
            flat_raw = _strip_bracket_markers_in_bytes(line_raw[rel_s:rel_e], codepage=cp)
            rep_str = _wrap_multiline_text(from_buffer_bytes(flat_raw, cp) + eol, open_tok, close_tok, codepage=cp)
            new_sel_e = sel_e if eol else (l_start + rel_e)
            _select_range(ed, l_start + rel_s, new_sel_e)
            ed.replaceSel(rep_str)
            rep_body, _ = _split_line_ending(rep_str)
            rep_caret_part, _ = _split_trailing_hspace(rep_body, codepage=cp)
            if not rep_caret_part.endswith(close_tok):
                rep_caret_part = rep_body
            new_pos = l_start + rel_s + len(to_buffer_bytes(rep_caret_part, cp))
            _select_range(ed, new_pos, new_pos)
            return True, sel_state

    if (l_start + rel_s) != sel_s or (l_start + rel_e) != body_end_pos:
        new_sel_e = sel_e if eol else (l_start + rel_e)
        _select_range(ed, l_start + rel_s, new_sel_e)
        sel_s, sel_e = l_start + rel_s, new_sel_e
        sel = ed.getSelText()
        body, eol = _split_line_ending(sel)
        body_bytes_len = len(to_buffer_bytes(body, cp))
        body_end_pos = sel_s + body_bytes_len
        sel_state = (sel, sel_s, sel_e, body, eol, body_bytes_len, body_end_pos)
    return False, sel_state


def _try_unwrap_adjacent_bold(ed, get_range, cp, doc_len, sel_state, tok_spec):
    """단일 줄 볼드 선택에서 선택 경계 바깥 또는 한쪽에 맞닿은 '**' 기호를 탐지해 해제합니다."""
    _, sel_s, sel_e, body, eol, body_bytes_len, body_end_pos = sel_state
    open_tok, close_tok, _ = tok_spec
    o_len, c_len = len(open_tok), len(close_tok)
    if (not eol) and sel_s >= o_len and (body_end_pos + c_len <= doc_len):
        if get_range(sel_s - o_len, sel_s) == open_tok and get_range(body_end_pos, body_end_pos + c_len) == close_tok:
            if _unwrap_exact(get_range(sel_s - o_len, body_end_pos + c_len), open_tok, close_tok, codepage=cp)[1]:
                _select_range(ed, sel_s - o_len, body_end_pos + c_len)
                ed.replaceSel(body)
                _select_range(ed, sel_s - o_len + body_bytes_len, sel_s - o_len + body_bytes_len)
                return True
    if body.endswith(close_tok) and len(body) > c_len and sel_s >= o_len:
        if get_range(sel_s - o_len, sel_s) == open_tok:
            pure_inner = body[:len(body) - c_len]
            pi_raw = to_buffer_bytes(pure_inner, cp)
            if (not _is_whitespace_only(pi_raw, 0, len(pi_raw), codepage=cp)) and _unwrap_exact(
                get_range(sel_s - o_len, body_end_pos), open_tok, close_tok, codepage=cp
            )[1]:
                _select_range(ed, sel_s - o_len, sel_e)
                ed.replaceSel(pure_inner + eol)
                _select_range(ed, sel_s - o_len + len(pi_raw), sel_s - o_len + len(pi_raw))
                return True
    has_head_open = (not eol) and body.startswith(open_tok) and (len(body) > o_len)
    if has_head_open and (body_end_pos + c_len <= doc_len) and get_range(body_end_pos, body_end_pos + c_len) == close_tok:
        pure_inner = body[o_len:]
        pi_raw = to_buffer_bytes(pure_inner, cp)
        if (not _is_whitespace_only(pi_raw, 0, len(pi_raw), codepage=cp)) and _unwrap_exact(
            get_range(sel_s, body_end_pos + c_len), open_tok, close_tok, codepage=cp
        )[1]:
            _select_range(ed, sel_s, body_end_pos + c_len)
            ed.replaceSel(pure_inner)
            _select_range(ed, sel_s + len(pi_raw), sel_s + len(pi_raw))
            return True
    return False


def _try_unwrap_adjacent_bracket(ed, get_range, cp, doc_len, sel_state, tok_spec):
    """단일 줄 괄호 선택에서 바깥 또는 한쪽 숨김 기호만 걸친 선택을 교차 오염 없이 해제·교체합니다."""
    _, sel_s, sel_e, body, eol, body_bytes_len, body_end_pos = sel_state
    open_tok, close_tok, _ = tok_spec
    if not eol:
        outer_pair = _match_outer_delimiter_around(get_range, doc_len, sel_s, body_end_pos, codepage=cp)
        if outer_pair is not None:
            old_o, old_c = outer_pair
            _select_range(ed, sel_s - len(old_o), body_end_pos + len(old_c))
            if outer_pair == (open_tok, close_tok):
                ed.replaceSel(body)
                new_pos = sel_s - len(old_o) + body_bytes_len
            else:
                rep_str = open_tok + body + close_tok
                ed.replaceSel(rep_str)
                new_pos = sel_s - len(old_o) + len(to_buffer_bytes(rep_str, cp))
            _select_range(ed, new_pos, new_pos)
            return True

    for o2, c2, _ in _BRACKET_STYLES:
        if body.endswith(c2) and len(body) > len(c2) and sel_s >= len(o2):
            prev_o = get_range(sel_s - len(o2), sel_s)
            prev_ch = get_range(sel_s - len(o2) - 1, sel_s - len(o2)) if (sel_s > len(o2)) else ''
            next_ch = get_range(body_end_pos, body_end_pos + 1) if (body_end_pos < doc_len) else ''
            if prev_o == o2 and (not _is_triple_inner_ambiguous_pair(o2, prev_ch, next_ch)):
                pure_inner = body[:len(body) - len(c2)]
                pi_raw = to_buffer_bytes(pure_inner, cp)
                if (not _is_whitespace_only(pi_raw, 0, len(pi_raw), codepage=cp)) and _unwrap_exact(
                    get_range(sel_s - len(o2), body_end_pos), o2, c2, codepage=cp
                )[1]:
                    _select_range(ed, sel_s - len(o2), sel_e)
                    rep_full = (pure_inner + eol) if (o2, c2) == (open_tok, close_tok) else (open_tok + pure_inner + close_tok + eol)
                    ed.replaceSel(rep_full)
                    rep_b_no_eol, _ = _split_line_ending(rep_full)
                    new_pos = sel_s - len(o2) + len(to_buffer_bytes(rep_b_no_eol, cp))
                    _select_range(ed, new_pos, new_pos)
                    return True
        has_head_o2 = (not eol) and body.startswith(o2) and (len(body) > len(o2))
        if has_head_o2 and (body_end_pos + len(c2) <= doc_len):
            after_c = get_range(body_end_pos, body_end_pos + len(c2))
            prev_ch = get_range(sel_s - 1, sel_s) if (sel_s > 0) else ''
            next_ch = get_range(body_end_pos + len(c2), body_end_pos + len(c2) + 1) if (body_end_pos + len(c2) < doc_len) else ''
            if after_c == c2 and (not _is_triple_inner_ambiguous_pair(o2, prev_ch, next_ch)):
                pure_inner = body[len(o2):]
                pi_raw = to_buffer_bytes(pure_inner, cp)
                if (not _is_whitespace_only(pi_raw, 0, len(pi_raw), codepage=cp)) and _unwrap_exact(
                    get_range(sel_s, body_end_pos + len(c2)), o2, c2, codepage=cp
                )[1]:
                    _select_range(ed, sel_s, body_end_pos + len(c2))
                    rep_str = pure_inner if (o2, c2) == (open_tok, close_tok) else (open_tok + pure_inner + close_tok)
                    ed.replaceSel(rep_str)
                    new_pos = sel_s + len(to_buffer_bytes(rep_str, cp))
                    _select_range(ed, new_pos, new_pos)
                    return True
    return False


def _try_multiline_allow_span_action(ed, get_range, cp, doc_len, sel_bounds, tok_spec):
    """ALLOW_MULTILINE=True 상태에서 다중 줄 단일 스팬 전체·내부 선택을 줄 분할 없이 일괄 해제·교체합니다."""
    sel, sel_s, sel_e = sel_bounds
    open_tok, close_tok, is_bracket = tok_spec
    ml_pairs = (
        ((open_tok, close_tok),) + tuple((o2, c2) for o2, c2, _ in _BRACKET_STYLES if (o2, c2) != (open_tok, close_tok))
        if is_bracket else ((open_tok, close_tok),)
    )
    for cand_o, cand_c in ml_pairs:
        unw_ml, ok_ml = _unwrap_exact(sel, cand_o, cand_c, codepage=cp)
        if ok_ml:
            rep_ml = unw_ml if (cand_o, cand_c) == (open_tok, close_tok) else (open_tok + unw_ml + close_tok)
            ed.replaceSel(rep_ml)
            new_pos = sel_s + len(to_buffer_bytes(rep_ml, cp))
            _select_range(ed, new_pos, new_pos)
            return True
        if get_range is not None:
            co_len, cc_len = len(cand_o), len(cand_c)
            in_bounds = (sel_s >= co_len) and (sel_e + cc_len <= doc_len)
            if in_bounds and get_range(sel_s - co_len, sel_s) == cand_o and get_range(sel_e, sel_e + cc_len) == cand_c:
                if _unwrap_exact(cand_o + sel + cand_c, cand_o, cand_c, codepage=cp)[1]:
                    _select_range(ed, sel_s - co_len, sel_e + cc_len)
                    rep_ml = sel if (cand_o, cand_c) == (open_tok, close_tok) else (open_tok + sel + close_tok)
                    ed.replaceSel(rep_ml)
                    new_pos = sel_s - co_len + len(to_buffer_bytes(rep_ml, cp))
                    _select_range(ed, new_pos, new_pos)
                    return True
    return False


def _expand_multiline_hidden_delimiters(ed, get_range, cp, doc_len, sel_bounds, lines, tok_spec):
    """다중 줄 선택에서 첫 줄 앞과 마지막 줄 뒤의 숨김 기호를 줄별로 독립 탐지해 선택 범위를 안전 확장합니다."""
    sel, sel_s, sel_e = sel_bounds
    open_tok, close_tok, is_bracket = tok_spec
    if get_range is None:
        return sel, sel_s, sel_e
    last_body, last_eol = _split_line_ending(lines[-1])
    last_body_end = sel_e - len(to_buffer_bytes(last_eol, cp))
    first_body, _ = _split_line_ending(lines[0])
    cand_pairs = (
        ((open_tok, close_tok),) + tuple((o2, c2) for o2, c2, _ in _BRACKET_STYLES if (o2, c2) != (open_tok, close_tok))
        if is_bracket else ((open_tok, close_tok),)
    )
    match_fn = _has_exact_or_bold_wrapped_style if is_bracket else _unwrap_exact
    last_core = _split_indent(last_body, codepage=cp)[1]

    expand_left = 0
    for cand_o, cand_c in cand_pairs:
        for pre_o in ((cand_o, '**' + cand_o) if is_bracket else (cand_o,)):
            po_len = len(pre_o)
            if sel_s >= po_len and get_range(sel_s - po_len, sel_s) == pre_o:
                if match_fn(pre_o + first_body, cand_o, cand_c, codepage=cp)[1]:
                    expand_left = po_len
                    break
        if expand_left:
            break

    expand_right = 0
    last_already_complete = any(match_fn(last_core, co, cc, codepage=cp)[1] for co, cc in cand_pairs)
    if (not last_already_complete) and (not last_eol):
        for cand_o, cand_c in cand_pairs:
            for suf_c in ((cand_c, cand_c + '**') if is_bracket else (cand_c,)):
                sc_len = len(suf_c)
                if (last_body_end + sc_len <= doc_len) and get_range(last_body_end, last_body_end + sc_len) == suf_c:
                    if match_fn(last_core + suf_c, cand_o, cand_c, codepage=cp)[1]:
                        expand_right = sc_len
                        break
            if expand_right:
                break

    if expand_left or expand_right:
        new_s = sel_s - expand_left
        new_e = (last_body_end + expand_right) if expand_right else sel_e
        if expand_left and (last_already_complete or expand_right):
            _select_range(ed, new_s, new_e)
            return ed.getSelText(), new_s, new_e
        first_core = _split_indent(first_body, codepage=cp)[1]
        if expand_right and any(match_fn(first_core, co, cc, codepage=cp)[1] for co, cc in cand_pairs):
            _select_range(ed, sel_s, new_e)
            return ed.getSelText(), sel_s, new_e
    return sel, sel_s, sel_e


def _wrap_active_selection(open_tok, close_tok, npp_mod=None, auto_word_expand=True):
    """현재 에디터 선택 영역에 단일 Undo 단위로 강조 감싸기·해제·교체를 실행합니다."""
    if npp_mod is None:
        import Npp as npp_mod
    _resolve_npp_mod_optional(npp_mod)

    ctrl = _ensure_controller_instance(npp_mod)
    if not ctrl.enabled:
        ctrl.enable(manual_on_current_tab=True)

    ed = npp_mod.editor
    if not _check_selection_edit_guards(ed, ctrl):
        _debug_log('INFO', 'shortcut.blocked_by_guard', npp_mod=npp_mod, open_tok=open_tok)
        return

    cp = ed.getCodePage()
    doc_len = ed.getLength()
    get_range = _get_text_range_fn(ed, npp_mod=npp_mod)
    is_bracket = (open_tok, close_tok) in _BRACKET_PAIR_SET
    tok_spec = (open_tok, close_tok, is_bracket)
    bounds_fn = getattr(ctrl, 'get_selection_bounds', None) or ctrl._get_selection_bounds
    caret_pos, sel_s, sel_e = bounds_fn(ed)
    _debug_log(
        'INFO',
        'shortcut.wrap_start',
        npp_mod=npp_mod,
        open_tok=open_tok,
        cp=cp,
        doc_len=doc_len,
        caret=caret_pos,
        sel=(sel_s, sel_e),
    )

    undo_started = False
    ctrl._is_mutating = True
    try:
        if hasattr(ed, 'beginUndoAction'):
            ed.beginUndoAction()
            undo_started = True

        if doc_len >= 3 and sel_s < 3 and get_range is not None:
            if to_buffer_bytes(get_range(0, 3), cp) == codecs.BOM_UTF8:
                if sel_s == sel_e or sel_e <= 3:
                    _handle_empty_caret_action(ed, get_range, cp, 3, open_tok, close_tok, auto_word_expand=auto_word_expand)
                    return
                sel_s = 3
                _select_range(ed, sel_s, sel_e)

        if sel_s == sel_e:
            _handle_empty_caret_action(ed, get_range, cp, caret_pos, open_tok, close_tok, auto_word_expand=auto_word_expand)
            return

        sel = ed.getSelText()
        lines = sel.splitlines(True)
        if len(lines) <= 1:
            body, eol = _split_line_ending(sel)
            body_raw = to_buffer_bytes(body, cp)
            if _is_whitespace_only(body_raw, 0, len(body_raw), codepage=cp):
                return
            sel_state = (sel, sel_s, sel_e, body, eol, len(body_raw), sel_s + len(body_raw))

            if _supports_editor_line_queries(ed, get_range):
                done, sel_state = _resolve_single_line_span_or_expand(ed, get_range, cp, sel_state, tok_spec)
                if done:
                    return

            if get_range is not None:
                adj_fn = _try_unwrap_adjacent_bracket if is_bracket else _try_unwrap_adjacent_bold
                if adj_fn(ed, get_range, cp, doc_len, sel_state, tok_spec):
                    return

            sel, sel_s = sel_state[0], sel_state[1]
            replaced = _wrap_multiline_text(sel, open_tok, close_tok, codepage=cp)
            ed.replaceSel(replaced)
            rep_body, _ = _split_line_ending(replaced)
            trimmed_body, _ = _split_trailing_hspace(rep_body, codepage=cp)
            rep_caret_part = trimmed_body if trimmed_body.endswith(close_tok) else rep_body
            new_pos = sel_s + len(to_buffer_bytes(rep_caret_part, cp))
            _select_range(ed, new_pos, new_pos)
            return

        if ALLOW_MULTILINE and _try_multiline_allow_span_action(
            ed, get_range, cp, doc_len, (sel, sel_s, sel_e), tok_spec
        ):
            return

        sel, sel_s, sel_e = _expand_multiline_hidden_delimiters(
            ed, get_range, cp, doc_len, (sel, sel_s, sel_e), lines, tok_spec
        )
        replaced = _wrap_multiline_text(sel, open_tok, close_tok, codepage=cp)
        ed.replaceSel(replaced)
        new_pos = sel_s + len(to_buffer_bytes(replaced, cp))
        _select_range(ed, new_pos, new_pos)
    except Exception as exc:
        _log_exception(
            'shortcut.wrap_failed',
            exc,
            npp_mod=npp_mod,
            throttle_sec=0.0,
            open_tok=open_tok,
            cp=cp,
            doc_len=doc_len,
            caret=caret_pos,
            sel=(sel_s, sel_e),
        )
        raise
    finally:
        try:
            if undo_started and hasattr(ed, 'endUndoAction'):
                ed.endUndoAction()
        finally:
            ctrl._is_mutating = False
        try:
            ctrl.style_active_editor(force=True)
        except Exception as exc:
            _log_exception('shortcut.post_style_failed', exc, npp_mod=npp_mod)
        if DEBUG_LOG_VERBOSE:
            try:
                _debug_log(
                    'DEBUG',
                    'shortcut.wrap_done',
                    npp_mod=npp_mod,
                    open_tok=open_tok,
                    new_len=ed.getLength(),
                    new_caret=ed.getCurrentPos(),
                )
            except Exception:
                pass


def wrap_blue():
    """선택 영역(또는 현재 단어/커서)을 파란색 강조 문법 (( 내용 )) 으로 감싸거나 해제합니다."""
    _wrap_active_selection('(( ', ' ))')


def wrap_red():
    """선택 영역(또는 현재 단어/커서)을 빨간색 강조 문법 [[ 내용 ]] 으로 감싸거나 해제합니다."""
    _wrap_active_selection('[[ ', ' ]]')


def wrap_blue_large():
    """선택 영역(또는 현재 단어/커서)을 큰 파랑+밑줄 문법 ((( 내용 ))) 으로 감싸거나 해제합니다."""
    _wrap_active_selection('((( ', ' )))')


def wrap_red_large():
    """선택 영역(또는 현재 단어/커서)을 큰 빨강+밑줄 문법 [[[ 내용 ]]] 으로 감싸거나 해제합니다."""
    _wrap_active_selection('[[[ ', ' ]]]')


def wrap_bold():
    """선택 영역(또는 현재 단어/커서)을 굵은 볼드체 문법 **내용** 으로 감싸거나 해제합니다."""
    _wrap_active_selection('**', '**')


def copy_plain_without_markers(npp_mod=None):
    """선택 영역(또는 전체 문서)에서 (( , [[ , ** 기호만 제거한 순수 텍스트를 클립보드에 복사합니다."""
    if npp_mod is None:
        import Npp as npp_mod
    _resolve_npp_mod_optional(npp_mod)
    try:
        ed = npp_mod.editor
        cp = ed.getCodePage()
        src = ed.getSelText() or ed.getText()
        raw = to_buffer_bytes(src, codepage=cp)
        if not raw:
            _debug_log('INFO', 'shortcut.copy_plain_empty', npp_mod=npp_mod, cp=cp)
            try:
                empty_msg = u'[사내메신저 테마] 복사할 텍스트가 없습니다. 텍스트를 입력하거나 영역을 선택한 뒤 다시 실행하세요.'
                npp_mod.notepad.setStatusBar(npp_mod.STATUSBARSECTION.DOCTYPE, _to_utf8_arg(empty_msg))
            except Exception as exc:
                _log_exception('shortcut.copy_plain_status', exc, npp_mod=npp_mod)
            return b''

        stripped, _ = build_stripped_bytes_and_runs(raw, multiline=ALLOW_MULTILINE, codepage=cp)
        try:
            ed.copyText(stripped)
        except TypeError:
            ed.copyText(from_buffer_bytes(stripped, codepage=cp))

        has_removed = (len(raw) > len(stripped))
        _debug_log(
            'INFO',
            'shortcut.copy_plain_ok',
            npp_mod=npp_mod,
            cp=cp,
            raw_len=len(raw),
            stripped_len=len(stripped),
            markers_removed=has_removed,
        )
        try:
            detail_ko = u'강조 기호 자동 제거됨' if has_removed else u'제거할 강조 기호 없음'
            msg = u'[사내메신저 테마] 기호 제외 텍스트 복사 완료 (%s)' % detail_ko
            npp_mod.notepad.setStatusBar(npp_mod.STATUSBARSECTION.DOCTYPE, _to_utf8_arg(msg))
        except Exception as exc:
            _log_exception('shortcut.copy_plain_status', exc, npp_mod=npp_mod)
        return stripped
    except Exception as exc:
        _log_exception('shortcut.copy_plain_failed', exc, npp_mod=npp_mod, throttle_sec=0.0)
        raise


SHORTCUT_MINI_SCRIPTS = (
    (u'msg_1_blue.py', u'wrap_blue', u'(( 내용 )) 파란색 텍스트 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+1]'),
    (u'msg_2_red.py', u'wrap_red', u'[[ 내용 ]] 빨간색 텍스트 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+2]'),
    (u'msg_3_blue_large.py', u'wrap_blue_large', u'((( 내용 ))) 큰 파랑+밑줄 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+3]'),
    (u'msg_4_red_large.py', u'wrap_red_large', u'[[[ 내용 ]]] 큰 빨강+밑줄 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+4]'),
    (u'msg_5_bold.py', u'wrap_bold', u'**내용** 굵은 볼드체 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+5]'),
    (u'msg_6_copy_plain.py', u'copy_plain_without_markers', u'기호 제외 텍스트 복사 [권장: 왼쪽 Ctrl+Alt+6]'),
)


def build_mini_script_source(func_name, desc_ko):
    """Notepad++ 단축키 매퍼(Plugin commands)에 등록할 미니 스크립트의 UTF-8 파이썬 소스 코드를 생성합니다."""
    return (
        u'# -*- coding: utf-8 -*-\n'
        u'"""Notepad++ 단축키 연결용 미니 스크립트: %s"""\n'
        u'import os\n'
        u'import sys\n'
        u'_d = os.path.dirname(os.path.abspath(__file__)) if "__file__" in globals() else os.getcwd()\n'
        u'if _d not in sys.path:\n'
        u'    sys.path.insert(0, _d)\n'
        u'import messenger_theme\n'
        u'messenger_theme.%s()\n'
    ) % (desc_ko, func_name)


def install_shortcut_scripts(target_dir=None, npp_mod=None):
    """사용자 PythonScript scripts 폴더에 단축키 연결용 미니 스크립트 6종을 백업 후 안전하게 생성합니다."""
    if target_dir is None:
        if npp_mod is None:
            import Npp as npp_mod
        _resolve_npp_mod_optional(npp_mod)
        cfg_dir = _decode_ps_path(npp_mod.notepad.getPluginConfigDir())
        target_dir = os.path.join(cfg_dir, u'PythonScript', u'scripts')
    else:
        target_dir = _decode_ps_path(target_dir)

    try:
        if not os.path.isdir(target_dir):
            os.makedirs(target_dir)

        created = []
        for fname, func_name, desc_ko in SHORTCUT_MINI_SCRIPTS:
            fpath = os.path.join(target_dir, fname)
            new_src = build_mini_script_source(func_name, desc_ko)
            if os.path.exists(fpath):
                old_txt, _, old_raw = _read_text_preserve_encoding(fpath)
                if old_txt != new_src:
                    bak_p = fpath + u'.bak'
                    if os.path.exists(bak_p) and not os.access(bak_p, os.W_OK):
                        raise IOError('Backup file is read-only: ' + bak_p)
                    _atomic_write_text(bak_p, old_raw)
            _atomic_write_text(fpath, new_src, encoding='utf-8')
            created.append(fpath)
        _debug_log('INFO', 'install.mini_scripts_ok', npp_mod=npp_mod, target_dir=target_dir, count=len(created))
    except (OSError, IOError) as exc:
        _log_exception('install.mini_scripts_failed', exc, npp_mod=npp_mod, target_dir=target_dir)
        if npp_mod is not None and hasattr(npp_mod, 'notepad'):
            try:
                _show_message_box(
                    npp_mod,
                    u'단축키용 미니 스크립트 생성에 실패했습니다.\n'
                    u'대상 폴더: %s\n'
                    u'해결 방법: 폴더 쓰기 권한을 확인하거나 기존 .bak 파일의 읽기 전용 속성을 해제한 뒤 다시 실행하세요.\n'
                    u'[확인(OK)]: 이 안내 창을 닫습니다.\n\n상세: %s' % (target_dir, _safe_exc_unicode(exc)),
                    u'단축키 미니 스크립트 생성 실패',
                    0,
                )
            except Exception as dlg_exc:
                _log_exception('install.error_dialog_failed', dlg_exc, npp_mod=npp_mod)
        return []

    if npp_mod is not None and hasattr(npp_mod, 'notepad'):
        try:
            _show_message_box(
                npp_mod,
                u'단축키용 미니 스크립트 6종을 생성했습니다 (기존 파일 변경 시 .bak 백업 완료).\n'
                u'저장 경로: %s\n\n'
                u'다음 단계:\n'
                u'1. [플러그인(Plugins) → Python Script → Configuration...] 열기\n'
                u'2. User Scripts에서 msg_1_blue ~ msg_6_copy_plain 선택 후 [Menu items] 쪽 [Add] 클릭\n'
                u'   (하단 Initialisation이 LAZY면 ATSTARTUP으로 변경 후 OK 클릭)\n'
                u'3. Notepad++ 재시작 후 [설정(Settings) → 단축키 설정...(Shortcut Mapper...) → Plugin commands]에서 왼쪽 Ctrl+Alt+1~6 지정\n'
                u'[확인(OK)]: 이 안내 창을 닫습니다.' % target_dir,
                u'단축키 미니 스크립트 생성 완료',
                0,
            )
        except Exception as dlg_exc:
            _log_exception('install.done_dialog_failed', dlg_exc, npp_mod=npp_mod)

    return created


_PEP263_COOKIE_RE = re.compile(r'(?m)^([ \t]*#.*?coding[:=][ \t]*)[-\w.]+')
_LEGACY_BANNER_BLOCK_RE = re.compile(
    r'(?m)^([ \t]*)# --- Notepad\+\+ Messenger Theme Auto-Start ---[\s\S]*?^[ \t]*# -+[ \t]*(?:\r\n|\n)?'
)
_LEGACY_TRY_BLOCK_RE = re.compile(
    r'(?m)^([ \t]*)try:[ \t]*(?:\r\n|\n)'
    r'(?:(?![ \t]*(?:import|from)[ \t]+[^\r\n]*\bmessenger_theme\b)(?:[ \t]+[^ \t\r\n][^\r\n]*|[ \t]*)(?:\r\n|\n)){0,12}'
    r'[ \t]+(?:import|from)[ \t]+[^\r\n]*\bmessenger_theme\b[^\r\n]*(?:\r\n|\n)'
    r'(?:(?![ \t]*except\b)(?:[ \t]+[^ \t\r\n][^\r\n]*|[ \t]*)(?:\r\n|\n)){0,6}'
    r'[ \t]+[A-Za-z0-9_.]*enable_messenger_theme\s*\(\s*\)[ \t]*(?:\r\n|\n)'
    r'[ \t]*except[^\r\n]*:(?:\r\n|\n)'
    r'[ \t]+pass[ \t]*(?:\r\n|\n)?'
)
_LEGACY_BARE_BLOCK_RE = re.compile(
    r'(?m)^([ \t]*)(?:import[ \t]+messenger_theme(?:[ \t]+as[ \t]+[A-Za-z_][A-Za-z0-9_]*)?'
    r'|from[ \t]+messenger_theme[ \t]+import[ \t]+[^\r\n]*\benable_messenger_theme\b[^\r\n]*)[ \t]*(?:\r\n|\n)'
    r'[ \t]*(?:[A-Za-z_][A-Za-z0-9_]*\.)?enable_messenger_theme\s*\(\s*\)[ \t]*(?:\r\n|\n)?'
)


def _py_source_compiles_ok(src_u):
    """PEP-263 CP949 등 인코딩 쿠키를 UTF-8로 정규화한 뒤 Python 구문 유효성(compile)을 검사합니다."""
    clean_u = src_u[1:] if src_u.startswith(u'\ufeff') else src_u
    clean_u = _PEP263_COOKIE_RE.sub(r'\1utf-8', clean_u, count=1)
    try:
        compile(clean_u.encode('utf-8'), '<startup.py>', 'exec')
        return True
    except SyntaxError:
        return False


def _replace_indented_match_with_pass(match_obj):
    """들여쓰기된 제어문 스위트 내부의 유일한 블록을 제거할 때 동일 들여쓰기의 pass 문을 보충합니다."""
    ind = match_obj.group(1) if (match_obj.lastindex and match_obj.lastindex >= 1) else u''
    if ind:
        eol_u = u'\r\n' if u'\r\n' in match_obj.group(0) else u'\n'
        return ind + u'pass' + eol_u
    return u''


def _sub_block_preserve_suite(pattern_re, src_u, orig_valid_py):
    """정규식 블록 제거 후 빈 스위트 SyntaxError가 발생하면 동일 들여쓰기 pass를 보충해 AST 무결성을 지킵니다."""
    cand_empty, cnt_e = pattern_re.subn(u'', src_u)
    if cnt_e == 0:
        return src_u, 0
    if (not orig_valid_py) or _py_source_compiles_ok(cand_empty):
        return cand_empty, cnt_e
    cand_pass, cnt_p = pattern_re.subn(_replace_indented_match_with_pass, src_u)
    if _py_source_compiles_ok(cand_pass):
        return cand_pass, cnt_p
    return src_u, 0


def _strip_startup_blocks_from_text(txt):
    """startup.py 텍스트에서 표준 STARTUP_BLOCK, 구버전 배너 블록, 수동/다중 import 블록을 외과적으로 제거합니다."""
    block_crlf = STARTUP_BLOCK.replace(u'\n', u'\r\n')
    new_txt = txt
    n_sub = 0
    for blk in (block_crlf, STARTUP_BLOCK):
        while blk in new_txt:
            idx = new_txt.find(blk)
            after_idx = idx + len(blk)
            if idx > 0 and new_txt[idx - 1] != u'\n' and after_idx < len(new_txt):
                sep_keep = u'\r\n' if blk == block_crlf else u'\n'
            else:
                sep_keep = u''
            new_txt = new_txt[:idx] + sep_keep + new_txt[after_idx:]
            n_sub += 1

    orig_valid_py = _py_source_compiles_ok(new_txt)
    if n_sub == 0:
        cand_txt, cnt_b = _sub_block_preserve_suite(_LEGACY_BANNER_BLOCK_RE, new_txt, orig_valid_py)
        if cnt_b > 0:
            new_txt, n_sub = cand_txt, n_sub + cnt_b

    if n_sub == 0:
        for leg_re in (_LEGACY_TRY_BLOCK_RE, _LEGACY_BARE_BLOCK_RE):
            cand_txt, cnt_l = _sub_block_preserve_suite(leg_re, new_txt, orig_valid_py)
            if cnt_l > 0:
                new_txt, n_sub = cand_txt, n_sub + cnt_l
        if n_sub == 0 and _STARTUP_IMPORT_RE.search(new_txt):
            multi_tail_re = re.compile(
                r'(?m)^([ \t]*import[ \t]+[^\r\n]*?),[ \t]*messenger_theme(?:[ \t]+as[ \t]+[A-Za-z_][A-Za-z0-9_]*)?\b'
            )
            multi_head_re = re.compile(
                r'(?m)^([ \t]*import[ \t]+)messenger_theme(?:[ \t]+as[ \t]+[A-Za-z_][A-Za-z0-9_]*)?[ \t]*,[ \t]*'
            )
            call_line_re = re.compile(
                r'(?m)^([ \t]*)(?:[A-Za-z_][A-Za-z0-9_]*\.)?enable_messenger_theme\s*\(\s*\)[ \t]*(?:\r\n|\n)?'
            )
            cand_txt, c1 = multi_tail_re.subn(r'\1', new_txt)
            cand_txt, c2 = multi_head_re.subn(r'\1', cand_txt)
            cand_txt, c3 = _sub_block_preserve_suite(call_line_re, cand_txt, orig_valid_py)
            if (c1 + c2 + c3) > 0:
                new_txt, n_sub = cand_txt, n_sub + c1 + c2 + c3
    return new_txt, n_sub


def _restore_cnf_startup_to_lazy(cnf_path):
    """PythonScriptStartup.cnf의 ATSTARTUP 설정을 백업 후 LAZY로 복원하고 변경 여부를 반환합니다."""
    if not os.path.exists(cnf_path):
        return False
    try:
        cnf_txt, cnf_enc, raw_cnf = _read_text_preserve_encoding(cnf_path)
    except Exception:
        return False
    if cnf_txt is None or (u'SETTING/STARTUP/ATSTARTUP' not in cnf_txt):
        return False
    cnf_bak = cnf_path + u'.bak'
    if not (os.path.exists(cnf_bak) and not os.access(cnf_bak, os.W_OK)):
        try:
            _atomic_write_text(cnf_bak, raw_cnf)
        except Exception:
            pass
    new_cnf = cnf_txt.replace(u'SETTING/STARTUP/ATSTARTUP', u'SETTING/STARTUP/LAZY')
    try:
        _atomic_write_text(cnf_path, new_cnf, encoding=(cnf_enc or 'utf-8'))
        return True
    except Exception:
        return False


def _cnf_needs_lazy_restore(cnf_path):
    """PythonScriptStartup.cnf가 존재하며 LAZY 복원이 필요한지(또는 손상되었는지) 사전 판별합니다."""
    if not os.path.exists(cnf_path):
        return False
    try:
        cnf_txt, _, _ = _read_text_preserve_encoding(cnf_path)
    except Exception:
        return True
    return (cnf_txt is None) or (u'SETTING/STARTUP/ATSTARTUP' in cnf_txt)


def _emit_uninstall_feedback(npp_mod, changed, lazy_restored, lazy_failed=False):
    """자동 실행 해제 결과(LAZY 복원 성공·실패 경고 포함)와 재등록 메뉴 경로를 상태 표시줄과 콘솔에 안내합니다."""
    warn_note = u' (주의: PythonScriptStartup.cnf LAZY 복원 실패 — 수동 확인 필요)' if lazy_failed else u''
    if changed:
        lazy_note = u' (PythonScript 시작 방식 LAZY 복원 포함)' if lazy_restored else warn_note
        msg = (
            u'[사내메신저 테마] 자동 실행 설정을 해제했습니다%s. Notepad++ 재시작 후 적용됩니다 '
            u'(다시 등록: 플러그인(Plugins) → Python Script → Scripts → messenger_theme 실행).' % lazy_note
        )
    elif lazy_failed:
        msg = (
            u'[사내메신저 테마] PythonScriptStartup.cnf LAZY 복원에 실패했습니다. '
            u'설정 파일 인코딩 또는 쓰기 권한을 수동으로 확인해 주세요.'
        )
    else:
        msg = u'[사내메신저 테마] 해제할 자동 실행 설정이 없습니다 (이미 해제되었거나 수동 실행 모드입니다).'
    if npp_mod is not None:
        try:
            sec = getattr(getattr(npp_mod, 'STATUSBARSECTION', None), 'DOCTYPE', 0)
            npp_mod.notepad.setStatusBar(sec, _to_utf8_arg(msg))
        except Exception:
            pass
        try:
            if hasattr(npp_mod, 'console') and hasattr(npp_mod.console, 'write'):
                npp_mod.console.write(_to_utf8_arg(msg + u'\n'))
        except Exception:
            pass


def uninstall_auto_startup(npp_mod=None, restore_lazy=False):
    """startup.py에서 사내메신저 테마 자동 실행 블록만 바이트 무결성(CRLF/LF·말미 개행 보존)으로 제거합니다."""
    if npp_mod is None:
        import Npp as npp_mod
    _resolve_npp_mod_optional(npp_mod)
    try:
        cfg_dir = _decode_ps_path(npp_mod.notepad.getPluginConfigDir())
    except Exception as exc:
        _log_exception('uninstall.getPluginConfigDir', exc, npp_mod=npp_mod)
        return False

    ps_cfg_dir = os.path.join(cfg_dir, u'PythonScript')
    startup_py = os.path.join(ps_cfg_dir, u'scripts', u'startup.py')
    cnf_path = os.path.join(cfg_dir, u'PythonScriptStartup.cnf')
    decline_flag = os.path.join(ps_cfg_dir, u'.messenger_theme_no_prompt')
    changed = False

    if os.path.exists(decline_flag):
        try:
            os.remove(decline_flag)
            changed = True
        except Exception as exc:
            _log_exception('uninstall.remove_decline_flag', exc, npp_mod=npp_mod, flag=decline_flag)

    if os.path.exists(startup_py):
        try:
            txt, enc, raw_b = _read_text_preserve_encoding(startup_py)
        except Exception as exc:
            _log_exception('uninstall.read_startup_py', exc, npp_mod=npp_mod, path=startup_py)
            txt, enc, raw_b = (None, None, b'')
        if txt is not None:
            new_txt, n_sub = _strip_startup_blocks_from_text(txt)
            if n_sub > 0:
                st_bak = startup_py + u'.bak'
                bak_target = (startup_py + u'.uninstall.bak') if (os.path.exists(st_bak) and not os.access(st_bak, os.W_OK)) else st_bak
                try:
                    _atomic_write_text(bak_target, raw_b)
                except Exception as exc:
                    _log_exception('uninstall.write_backup', exc, npp_mod=npp_mod, path=bak_target)
                try:
                    _atomic_write_text(startup_py, new_txt, encoding=(enc or 'utf-8'))
                    changed = True
                except Exception as exc:
                    _log_exception('uninstall.write_startup_py', exc, npp_mod=npp_mod, path=startup_py)

    need_lazy = bool(restore_lazy and _cnf_needs_lazy_restore(cnf_path))
    lazy_restored = bool(need_lazy and _restore_cnf_startup_to_lazy(cnf_path))
    lazy_failed = bool(need_lazy and (not lazy_restored))
    if lazy_restored:
        changed = True

    _debug_log(
        'INFO',
        'uninstall.completed',
        npp_mod=npp_mod,
        changed=changed,
        restore_lazy=restore_lazy,
        lazy_restored=lazy_restored,
        lazy_failed=lazy_failed,
    )
    _emit_uninstall_feedback(npp_mod, changed, lazy_restored, lazy_failed=lazy_failed)
    return changed


def _ensure_controller_instance(npp_mod):
    """모듈 리로드 시 구버전 좀비 컨트롤러를 정리하고 최신 싱글톤 인스턴스를 보장합니다."""
    _resolve_npp_mod_optional(npp_mod)
    ctrl = getattr(npp_mod.notepad, '_messenger_theme_ctrl', None)
    migrated_state = None
    if ctrl is not None:
        # StubController(단위 테스트 더블)는 그대로 존중하고, reload(messenger_theme)로 구버전 클래스 인스턴스가 남은 경우만 안전 교체
        if getattr(ctrl, '__class__', type(ctrl)).__name__ == 'MessengerThemeController' and not isinstance(ctrl, MessengerThemeController):
            old_ver = getattr(ctrl, '_schema_version', None)
            _debug_log('INFO', 'ctrl.migrate_reload', npp_mod=npp_mod, old_schema=old_ver, new_schema=_CTRL_SCHEMA_VERSION)
            migrated_state = {
                'styled_buffers': set(getattr(ctrl, '_styled_buffers', ())),
                'styled_doc_ptrs': dict(getattr(ctrl, '_styled_doc_ptrs', {})),
                'orig_lang_types': dict(getattr(ctrl, '_orig_lang_types', {})),
                'orig_view_metrics': dict(getattr(ctrl, '_orig_view_metrics', {})),
            }
            try:
                if getattr(ctrl, 'enabled', False):
                    ctrl.disable()
            except Exception as exc:
                _log_exception('ctrl.migrate_disable_old', exc, npp_mod=npp_mod)
            # disable() 내부에서 예외가 발생하더라도 구 인스턴스의 모든 에디터·버퍼 콜백은 독립적으로 100% 해제하여 좀비 콜백을 차단
            ed_targets = list(getattr(ctrl, '_registered_ed_targets', ()))
            for ed_attr in ('editor', 'editor1', 'editor2'):
                ed_cand = getattr(npp_mod, ed_attr, None)
                if ed_cand is not None and not any(t is ed_cand for t in ed_targets):
                    ed_targets.append(ed_cand)
            for ed_t in ed_targets:
                if hasattr(ed_t, 'clearCallbacks'):
                    try:
                        ed_t.clearCallbacks(ctrl.on_update_ui)
                    except Exception:
                        pass
            if hasattr(npp_mod.notepad, 'clearCallbacks'):
                try:
                    npp_mod.notepad.clearCallbacks(ctrl.on_buffer_event)
                except Exception:
                    pass
            ctrl._update_cb_registered = False
            ctrl._buffer_cb_registered = False
            ctrl = None
    if ctrl is None:
        ctrl = MessengerThemeController(npp_mod=npp_mod)
        if migrated_state:
            ctrl._styled_buffers.update(migrated_state['styled_buffers'])
            ctrl._styled_doc_ptrs.update(migrated_state['styled_doc_ptrs'])
            ctrl._orig_lang_types.update(migrated_state['orig_lang_types'])
            ctrl._orig_view_metrics.update(migrated_state['orig_view_metrics'])
            if ctrl._styled_buffers or ctrl._orig_lang_types:
                try:
                    notif = npp_mod.NOTIFICATION
                    events = [notif.BUFFERACTIVATED]
                    for extra in ('LANGCHANGED', 'FILEOPENED', 'READY', 'FILECLOSED', 'FILESAVED', 'FILERELOADED'):
                        if hasattr(notif, extra):
                            events.append(getattr(notif, extra))
                    npp_mod.notepad.callback(ctrl.on_buffer_event, events)
                    ctrl._buffer_cb_registered = True
                except Exception as exc:
                    _log_exception('ctrl.migrate_rebind_buffer_cb', exc, npp_mod=npp_mod)
        setattr(npp_mod.notepad, '_messenger_theme_ctrl', ctrl)
    return ctrl


def _get_or_create_controller():
    """현재 Notepad++ 세션의 활성 MessengerThemeController 싱글톤을 반환합니다."""
    import Npp
    return _ensure_controller_instance(Npp)


def enable_messenger_theme():
    """startup.py 자동 실행 시 호출되어 일반 텍스트(.txt) 탭 전용으로 사내메신저 테마를 활성화합니다."""
    try:
        ctrl = _get_or_create_controller()
        ctrl.enable(manual_on_current_tab=False)
    except Exception as exc:
        _log_exception('entry.enable_messenger_theme', exc, throttle_sec=0.0)
        raise


def toggle_messenger_theme():
    """메뉴에서 스크립트 수동 실행 시 호출되어 사내메신저 테마를 켜거나 끄고 최초 자동 실행 등록을 안내합니다."""
    try:
        ctrl = _get_or_create_controller()
        ctrl.toggle(prompt_startup=True)
    except Exception as exc:
        _log_exception('entry.toggle_messenger_theme', exc, throttle_sec=0.0)
        raise


if __name__ == '__main__':
    try:
        import Npp  # noqa: F401
        _IN_NPP = True
    except ImportError:
        _IN_NPP = False

    if _IN_NPP:
        toggle_messenger_theme()
