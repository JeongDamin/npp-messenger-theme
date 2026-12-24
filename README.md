# Notepad++ 사내메신저 실시간 강조 테마 (`v2.4.1`)

Notepad++ 편집창(Scintilla 5) 내부에서 별도 미리보기 창 없이 **실시간으로 사내메신저 강조 문법 5종**을 렌더링하고, 화면에서는 강조 기호와 필수 구분 공백을 숨기면서(`Ctrl+C` 복사 시에는 원본 기호 유지), 단축키(`Ctrl + Alt + 1 ~ 6`)로 감싸기·해제·교체·기호 제외 복사를 수행하는 PythonScript 플러그인 스크립트입니다.

## 다운로드 (v2.4.1)

아래 링크 또는 [Releases (v2.4.1)](https://github.com/JeongDamin/npp-messenger-theme/releases/tag/v2.4.1) 페이지에서 바로 내려받을 수 있습니다.

- **배포 압축 파일 (7개 `.py` 포함)**: [`messenger_shortcut_scripts.zip` 바로 다운로드](https://github.com/JeongDamin/npp-messenger-theme/raw/v2.4.1/messenger_shortcut_scripts.zip)
- **1페이지 설치·단축키 요약표 PDF**: [`notepad_messenger_setup_guide.pdf` 바로 보기](./notepad_messenger_setup_guide.pdf) · [다운로드](https://github.com/JeongDamin/npp-messenger-theme/raw/v2.4.1/notepad_messenger_setup_guide.pdf)

> **v2.4.1 수정 사항**: PythonScript `2.0.0.0` 이하(및 `3.0.14` 이하)의 `notepad.messageBox`(`MessageBoxA`) 버그로 안내창 한글이 깨지던 문제를 Win32 `MessageBoxW`(UTF-16) 직접 호출 및 ANSI 폴백으로 해결했습니다.
> 압축 파일 안의 7개 스크립트 원본은 [`scripts/`](./scripts) 폴더에서 바로 열람할 수 있습니다.

---

## 1. 최초 설치 순서 (1단계부터 순서대로)

1. **PythonScript 2.1 플러그인 설치**
   - Notepad++ 상단 메뉴 **플러그인(Plugins) → 플러그인 관리...(Plugins Admin...)**에서 **PythonScript**(기본 `2.1.0.0`, 사내 CP949 호환 필수 · `3.0` 비권장)를 체크 후 **설치(Install)** 합니다. (사내망 차단 시 수동 배포본 압축 해제 후 재시작)
2. **7개 스크립트 복사 및 첫 실행**
   - 아래 설치 경로를 탐색기 주소창에 붙여넣어 엽니다(오류 시 상위 `PythonScript` 폴더를 열어 `scripts` 폴더 생성).
   - `messenger_shortcut_scripts.zip`의 압축을 푼 **7개 `.py` 파일**(`messenger_theme.py` + `msg_1`~`msg_6`)을 모두 복사합니다.
   - **플러그인(Plugins) → Python Script → Scripts → `messenger_theme`**를 클릭하고 자동 실행 등록 창에서 **예(Yes)**를 누릅니다.
3. **단축키 메뉴 등록 및 자동 로드 확인**
   - **플러그인(Plugins) → Python Script → Configuration...**을 엽니다.
   - 상단 `User Scripts`에서 `msg_1_blue` ~ `msg_6_copy_plain` 6개를 각각 `Menu items`의 **Add**로 추가합니다.
   - 하단 `Initialisation`이 **`ATSTARTUP`**인지 확인(2단계에서 `예` 선택 시 자동 전환됨; `LAZY`면 `ATSTARTUP`으로 변경) 후 **OK → Notepad++ 재시작(필수)**.
4. **단축키 배정 및 설치 확인**
   - 재시작 후 **설정(Settings) → 단축키 설정...(Shortcut Mapper...) → `Plugin commands`** 탭 `Filter`에 `msg_`를 입력해 **왼쪽 `Ctrl + Alt + 1 ~ 6`**을 등록합니다.
   - 새 `.txt` 탭에 `(( 테스트 ))`를 입력해 파란색 표시 + 기호 숨김이 동작하면 설치 완료입니다.

---

## 2. 스크립트 복사 경로

| 설치 방식 | 경로 (1단계 완료 후 열기 · `scripts` 폴더가 없으면 새로 생성) |
| :--- | :--- |
| **일반 설치형** (설치 프로그램 사용) | `%APPDATA%\Notepad++\plugins\Config\PythonScript\scripts` |
| **포터블 버전** (무설치 압축 해제형) | `[Notepad++ 폴더]\plugins\Config\PythonScript\scripts` *(시스템 폴더 `plugins\PythonScript` 아님 주의)* |

---

## 3. 단축키 및 강조 문법 일람표 (왼쪽 `Ctrl` + 왼쪽 `Alt`)

| 권장 단축키 | 미니 스크립트 | 입력 문법 (기호 안쪽 공백) | 화면 표시 결과 | 재실행 및 커서 동작 |
| :--- | :--- | :--- | :--- | :--- |
| `Ctrl + Alt + 1` | `msg_1_blue.py` | `(( 내용 ))` (안쪽 공백 **필수**) | 파란색 텍스트 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 2` | `msg_2_red.py` | `[[ 내용 ]]` (안쪽 공백 **필수**) | 빨간색 텍스트 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 3` | `msg_3_blue_large.py` | `((( 내용 )))` (안쪽 공백 **필수**) | 큰 파랑 + 밑줄 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 4` | `msg_4_red_large.py` | `[[[ 내용 ]]]` (안쪽 공백 **필수**) | 큰 빨강 + 밑줄 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 5` | `msg_5_bold.py` | `**내용**` (안쪽 공백 **무관**) | 굵은 볼드체 | 색상 강조와 중첩 · 해제 |
| `Ctrl + Alt + 6` | `msg_6_copy_plain.py` | 선택 영역 또는 전체 문서 | 기호 제외 텍스트 복사 | 메일 · 엑셀 붙여넣기용 |

---

## 4. 필수 확인 주의사항 및 실전 팁

1. **전역 스타일 덮어쓰기 해제**: **설정(Settings) → 스타일 설정...(Style Configurator...) → Global Styles → Global override**에서 **전경색 사용(Enable global foreground colour)**과 **글꼴 크기 사용(Enable global font size)**이 체크되어 있으면 강조 색상·크기가 무시되므로 반드시 체크 해제하세요.
2. **단축키 충돌 주의**: 오른쪽 `Alt`는 한/영 전환 키이고, `Alt + Shift` 조합은 윈도우 입력 언어 전환 및 Notepad++ 열 편집(`Alt + Shift + B`)과 충돌합니다. 단축키는 `Ctrl + Alt + 1 ~ 6`으로 지정하고 실제 사용 시 **왼쪽 `Ctrl` + 왼쪽 `Alt`**를 누르세요.
3. **스마트 기호 숨김 및 오타 힌트**:
   - 기호 완성·단축키 적용 직후에는 기호가 즉시 숨겨지며(`Ctrl+C` 복사 시 전송용 원본 기호 유지), 강조 단어 안으로 커서가 들어갈 때만 회색 기호가 표시됩니다. 항상 숨기려면 `messenger_theme.py` 상단의 `REVEAL_MODE = 'never'`로 수정·저장 후 재시작하세요.
   - 기호 안쪽 공백이 빠진 `((공백누락))` · `[[공백누락]]` 등 괄호 오타는 주황색 점선으로 표시됩니다(끄려면 `WARN_MISSING_SPACE = False`).
4. **무선택 단어 감싸기 및 자동 실행 해제(롤백)**:
   - 드래그 없이 단어 위(예: `회의|실`)에서 단축키를 누르면 자동으로 단어가 감싸집니다.
   - 자동 실행을 끄거나 제거하려면 **Python Script → Show Console**에서 아래 명령을 실행한 뒤 재시작하세요.
     ```python
     import messenger_theme; messenger_theme.uninstall_auto_startup(restore_lazy=True)
     ```

---

## 파일 구성 및 무결성 (SHA-256)

| 파일 | 크기 | SHA-256 |
| :--- | ---: | :--- |
| `messenger_shortcut_scripts.zip` | `50,939 bytes` | `e8133ee9ad4c22bdd083366e3d26bc46efc60637fc4c8bca2a51bbb1ff441417` |
| `notepad_messenger_setup_guide.pdf` | `98,727 bytes` | `4532238a61c4680a8732d259c26d1a069d754a07d192b561b446d0fce494fdad` |
| `scripts/messenger_theme.py` | `197,721 bytes` | `36f9efd6df225333838fd196dfe91dede64d43aa6fc2f6d7bd986fad85b3b2e8` |
