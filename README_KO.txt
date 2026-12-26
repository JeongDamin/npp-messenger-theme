================================================================================
 Notepad++ 사내메신저 실시간 강조 테마 (MessengerTheme.dll v4.2.6 — Native Rust)
================================================================================

1. 핵심 특징 및 v4.2.6 호환성/진단 업데이트
--------------------------------------------------------------------------------
 - 사용자 PC에 Rust, Python, PythonScript, VC++ 재배포 패키지 등 그 어떤 추가
   프로그램도 설치할 필요가 없는 순수 단일 Windows DLL 플러그인입니다.
 - Windows 8 / 8.1 / 10 / 11 (64비트·32비트) 및 구버전 Notepad++ v7.3.2 ~ 최신 v8.x까지
   전 버전 호환됩니다.
   * [v4.2.6 핵심 수정]:
     1) Notepad++ v7.3.2 (32-bit `SciLexer.dll`) 직접 호출 함수(`ScintillaWin::DirectFunction`,
        `__cdecl`) 호출 규약 정합성 수정 및 32-bit MSVC 4바이트 스택 정렬(`-stackrealign`) 적용
     2) v7.3.2 초기 기동 시 `NPPN_READY` 이전 `_pEditView == NULL` 구간 `SCN_MODIFIED` 방어
     3) 무의존성 비행기록계 진단 로거(`MessengerTheme_trace.log`) + 하드웨어 예외 추적기(`VEH`)
        및 독립 로그 수집 배치 도구(`collect_diag_log.bat`) 탑재!

2. 64비트 Windows + 32비트 포터블 Notepad++ (v7.3.2 등) 설치 주의사항
--------------------------------------------------------------------------------
 - Windows OS가 64비트여도 **실행 중인 Notepad++가 32비트(x86)**라면 반드시
   **`x86\MessengerTheme.dll`**을 사용해야 합니다 (64비트 Notepad++만 `x64\MessengerTheme.dll` 사용).
 - Notepad++ **v7.5.9 이하 구버전(예: v7.3.2)**은 하위 폴더(`plugins\MessengerTheme\`)가 아니라
   `notepad++.exe` 옆의 **`plugins\MessengerTheme.dll`** 경로에서 직접 플러그인을 읽습니다!
 - 또한 과거에 `C:\Users\사용자\AppData\Roaming\Notepad++\plugins` 안에 구버전 DLL을 넣어둔 적이
   있다면 포터블 실행 시에도 해당 구버전 DLL이 먼저 로드될 수 있으므로 반드시 삭제해 주세요
   (`install_messenger_theme.bat` 실행 시 자동으로 감지해 정리해 줍니다).

3. 10초 설치 방법
--------------------------------------------------------------------------------
 [방법 A — 원클릭 자동 설치]
  1) 실행 중인 Notepad++를 닫습니다.
  2) 압축을 모두 푼 뒤 `install_messenger_theme.bat`을 실행합니다
     (다운로드 폴더 등의 포터블 버전은 `notepad++.exe`가 있는 폴더 경로를 붙여넣으면
      32/64비트와 구버전/신버전 폴더 구조를 자동 판별해 설치하고 보안 차단을 해제합니다).

 [방법 B — 수동 1파일 복사]
  1) ZIP 압축 해제 전 ZIP 우클릭 -> [속성] -> [차단 해제(Unblock)] 체크 후 [적용].
  2) Notepad++ **v7.6 이상**: `plugins\MessengerTheme\MessengerTheme.dll` 로 복사
     Notepad++ **v7.5.9 이하(v7.3.2 등)**: 하위 폴더 없이 `plugins\MessengerTheme.dll` 로 복사

4. 진단 로그(`MessengerTheme_trace.log`) 확인 방법
--------------------------------------------------------------------------------
 - 플러그인이 로드되는 즉시(`LoadLibrary` 단계부터) DLL과 같은 폴더에
   `MessengerTheme_trace.log` 파일이 자동 생성됩니다
   (예: `<Notepad++ 폴더>\plugins\MessengerTheme_trace.log`, 쓰기 권한이 없는 폴더면
   `%TEMP%\MessengerTheme_trace.log`).
 - Notepad++ 안에서는 `[플러그인 -> 사내메신저 테마 -> 진단 로그 열기]` 메뉴로 바로 열 수 있으며,
   만약 오류창이 뜬 경우에는 동봉된 **`collect_diag_log.bat`**을 더블클릭하면 Rust/Python 없이
   모든 경로의 로그와 환경 정보를 `MessengerTheme_diag_report.txt`로 한 번에 추출해 메모장으로 열어 줍니다.

5. 기본 단축키 (왼쪽 Ctrl + 왼쪽 Alt 기준)
--------------------------------------------------------------------------------
 * Ctrl + Alt + 1 : (( 내용 ))    -> 사내 메신저 순정 파랑(#0000FF) + 볼드 (안쪽 공백 1칸 필수)
 * Ctrl + Alt + 2 : [[ 내용 ]]    -> 사내 메신저 순정 빨강(#FF0000) + 볼드 (안쪽 공백 1칸 필수)
 * Ctrl + Alt + 3 : ((( 내용 )))  -> 큰 파랑(+3pt) + 밑줄 (안쪽 공백 1칸 필수)
 * Ctrl + Alt + 4 : [[[ 내용 ]]]  -> 큰 빨강(+3pt) + 밑줄 (안쪽 공백 1칸 필수)
 * Ctrl + Alt + 5 : **내용**      -> 굵은 볼드체 (안쪽 공백 무관, 색상과 중첩 가능)
 * Ctrl + Alt + 6 : 기호 제외 순수 텍스트 복사 -> 강조 기호를 뺀 텍스트만 복사
   (일반 Ctrl + C 복사 시에는 사내메신저 전송용 원본 기호가 그대로 유지됩니다!)
