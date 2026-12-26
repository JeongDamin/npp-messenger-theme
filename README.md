# Notepad++ 사내메신저 실시간 강조 테마 (`MessengerTheme.dll` `v4.2.3` — Native Rust)

외부 런타임 설치 **0개**(`Python` / `PythonScript` / `Rust` / `VC++ 재배포 패키지` 일절 불필요)로 동작하는 **무의존성 Native Rust Notepad++ 플러그인(`MessengerTheme.dll`)**입니다.

Notepad++ 편집창(Scintilla) 내부에서 별도 미리보기 창 없이 **실시간으로 사내메신저 강조 문법 5종**을 렌더링하고, 화면에서는 양끝 강조 기호와 필수 구분 공백을 숨기면서(일반 `Ctrl+C` 복사 시에는 전송용 원본 기호 유지), 자동 등록되는 기본 단축키(**왼쪽 `Ctrl + Alt + 1 ~ 6`**)로 감싸기·해제·교체·기호 제외 복사를 수행합니다.

## 다운로드 (`v4.2.3`)

아래 링크 또는 [Releases (`v4.2.3`)](https://github.com/JeongDamin/npp-messenger-theme/releases/tag/v4.2.3) 페이지에서 바로 내려받을 수 있습니다.

- **통합 배포 패키지 (64/32비트 DLL + 자동 설치/제거 `.bat` + 소스 포함)**: [`messenger_theme_rust_plugin.zip` 바로 다운로드](https://github.com/JeongDamin/npp-messenger-theme/raw/v4.2.3/messenger_theme_rust_plugin.zip)
- **수동 설치용 단일 DLL 바로 받기**:
  - 64-bit Notepad++용: [`x64/MessengerTheme.dll`](https://github.com/JeongDamin/npp-messenger-theme/raw/v4.2.3/x64/MessengerTheme.dll)
  - 32-bit Notepad++용: [`x86/MessengerTheme.dll`](https://github.com/JeongDamin/npp-messenger-theme/raw/v4.2.3/x86/MessengerTheme.dll)
- **설치·사용 요약 가이드 PDF (2페이지)**: [`notepad_messenger_setup_guide.pdf` 바로 보기](./notepad_messenger_setup_guide.pdf) · [다운로드](https://github.com/JeongDamin/npp-messenger-theme/raw/v4.2.3/notepad_messenger_setup_guide.pdf)

> **`v4.2.3` 업데이트**: 구버전 사내 Notepad++(`v7.3.2` 등 Scintilla 3.x / `v7.x` 계열)에서의 `NPPM_GETPLUGINSCONFIGDIR` NULL 버퍼 크래시(`Unknown exception`) 방지, `SCNotification` 구조체 경계 안전 읽기(`addr_of!`), `NPPM_ALLOCATEINDICATOR` 버전 게이팅(`v8+`)을 적용해 구형 사내 PC부터 최신 Notepad++ `v8.7.9+`까지 완벽 호환됩니다.
> 이전 PythonScript 기반 레거시 버전(`v2.4.2`)이 필요한 경우 [Releases (`v2.4.2`)](https://github.com/JeongDamin/npp-messenger-theme/releases/tag/v2.4.2)에서 확인할 수 있습니다.

---

## 1. 사내 PC 10초 설치 순서 (방법 A 또는 방법 B 중 택 1)

### 방법 A — 원클릭 자동 설치 (권장)
1. 실행 중인 **Notepad++를 모두 종료**합니다.
2. `messenger_theme_rust_plugin.zip` 압축을 모두 푼 뒤, **`install_messenger_theme.bat`**을 우클릭 → **관리자 권한으로 실행(Run as administrator)** 합니다.
   - Notepad++ 64비트/32비트 PE 헤더 자동 판별, 다운로드 보안 차단 스트림(`:Zone.Identifier`) 자동 해제, 포터블 경로 및 특수문자·느낌표 경로까지 모두 자동 처리됩니다.
3. Notepad++를 실행한 뒤 새 `.txt` 탭에 `(( 테스트 ))`를 입력해 **파란색 강조 + 양끝 기호 자동 숨김**과 **왼쪽 `Ctrl + Alt + 1 ~ 6`** 단축키가 바로 동작하면 완료입니다.

### 방법 B — 수동 1파일 복사 (보안 정책으로 `.bat` 실행이 제한된 사내 PC)
1. 다운로드한 ZIP 파일을 풀기 전, ZIP 우클릭 → **속성(Properties)** 하단에 **차단 해제(Unblock)** 체크박스가 있으면 체크 후 **적용**을 누르고 압축을 풉니다.
2. Notepad++ 상단 메뉴 **`?` → `디버그 정보...(Debug Info...)`**에서 `64-bit` / `32-bit`를 확인합니다.
3. 아래 2절 경로에 `MessengerTheme` 폴더를 만들고 `x64\MessengerTheme.dll` 또는 `x86\MessengerTheme.dll` **파일 1개만** `MessengerTheme.dll` 이름으로 복사한 뒤 Notepad++를 재시작합니다.
   - *(중요: 폴더 이름 `MessengerTheme`와 파일 이름 `MessengerTheme.dll`이 정확히 일치해야 Notepad++가 플러그인을 로드합니다.)*

> **기존 PythonScript 버전(`v2.x`) 사용자 안내**: `MessengerTheme.dll`이 단축키(`Ctrl+Alt+1~6`)와 실시간 렌더링을 모두 네이티브로 직접 처리하므로, 이전에 등록해 둔 `PythonScript`의 `messenger_theme.py` 자동 실행이나 `msg_1`~`msg_6` 단축키가 있다면 단축키 중복을 피하기 위해 해제(또는 제거)해 주세요.

---

## 2. 플러그인 설치 및 주석 보존형 실시간 설정 경로

| 구분 | 경로 |
| :--- | :--- |
| **64비트 설치형** | `C:\Program Files\Notepad++\plugins\MessengerTheme\MessengerTheme.dll` |
| **32비트 / 포터블** | `[Notepad++ 폴더]\plugins\MessengerTheme\MessengerTheme.dll` |
| **원클릭 제거** | Notepad++ 종료 후 `uninstall_messenger_theme.bat` 실행 *(설정 파일까지 삭제 시 `/purge` 옵션)* |
| **실시간 개인 설정 (`INI`)** | 상단 메뉴 **플러그인(Plugins) → 사내메신저 테마 → 설정 파일 열기 (`MessengerTheme.ini`)** |

- `MessengerTheme.ini`에서 색상 RGB, 글자 확대 크기(`large_font_delta`), 기호 표시 모드(`reveal_mode=smart|never|line|always`), 여러 줄 강조(`allow_multiline=1`) 등을 수정한 뒤 **`Ctrl+S`로 저장하면 재시작 없이 즉시 화면에 반영**되며, 사용자가 작성한 INI 주석과 타 섹션은 온전히 보존됩니다.

---

## 3. 자동 등록 단축키 및 사내메신저 강조 문법 (왼쪽 `Ctrl` + 왼쪽 `Alt`)

| 기본 단축키 | 플러그인 메뉴 | 입력 문법 (기호 안쪽 공백) | 화면 표시 결과 | 재실행 및 동작 |
| :--- | :--- | :--- | :--- | :--- |
| `Ctrl + Alt + 1` | 파란색 강조 토글 | `(( 내용 ))` (안쪽 공백 **필수**) | 파란색 텍스트 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 2` | 빨간색 강조 토글 | `[[ 내용 ]]` (안쪽 공백 **필수**) | 빨간색 텍스트 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 3` | 큰 파랑+밑줄 토글 | `((( 내용 )))` (안쪽 공백 **필수**) | 큰 파랑(+3pt) + 밑줄 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 4` | 큰 빨강+밑줄 토글 | `[[[ 내용 ]]]` (안쪽 공백 **필수**) | 큰 빨강(+3pt) + 밑줄 | 같은 키: 해제 / 타 키: 교체 |
| `Ctrl + Alt + 5` | 굵은 볼드체 토글 | `**내용**` (안쪽 공백 **무관**) | 굵은 볼드체 | 색상 강조와 중첩 · 해제 |
| `Ctrl + Alt + 6` | 기호 제외 순수 복사 | 선택 영역(다중·열 선택 포함) 또는 전체 | 기호 제거 텍스트 복사 | 메일 · 엑셀 붙여넣기용 |

---

## 4. `v4.2.3` 주요 기능 및 성능 지표

- **구버전 Notepad++ (`v7.3.2+`) ~ 최신 `v8.7.9+` 전 버전 호환**: `NPPM_GETPLUGINSCONFIGDIR` 비-NULL 고정 버퍼 호출, `SCNotification` 부분 필드 안전 읽기(`addr_of!`), `NPPM_GETNPPVERSION` 기반 `v8+` 인디케이터 할당 게이팅으로 구형 사내 배포본에서의 `Unknown exception` 크래시를 원천 차단합니다.
- **타 플러그인 충돌 제로 & 독립 분할창 동기화**: 공식 `NPPM_ALLOCATEINDICATOR` 동적 할당으로 타 플러그인 마커와 충돌하지 않으며, 복제 뷰뿐 아니라 좌·우에 서로 다른 `.txt`를 띄운 독립 분할창까지 동시 렌더링합니다.
- **무버퍼 Win32 클립보드 & 다중·열 선택 복사**: `Ctrl+클릭` 다중 선택과 `Alt+드래그` 열(직사각형) 선택 순수 복사를 지원하며, 직접 `CF_UNICODETEXT` 기록 및 6회 자동 재시도로 사내 VDI 클립보드 점유 경합에도 실패하지 않습니다.
- **다크모드 WCAG 실시간 추종 & 스플릿바 무지연**: 다크↔라이트 테마 전환 시 WCAG 4.5:1 이상 명도 대비 색상으로 자동 보정하고 `0.01pt` 고DPI 배율을 유지하며, 수평 스크롤·스플릿바 드래그 이벤트를 `O(1)`로 필터링해 리사이즈 프리징을 원천 차단합니다.
- **멀티라인 · 이모지 · 다국어 인코딩 무손실**: `allow_multiline=1` 다중 줄 강조, 4바이트 이모지, 특수 공백(`U+00A0` / `U+2003` / `U+3000`), `UTF-8` / `UTF-16LE` / `UTF-16BE` 및 CJK ANSI 4종(`CP949` / `CP932` / `CP936` / `CP950`)을 완벽 지원합니다.

| 실기 검증 항목 (Notepad++ v8.7.9 기준) | 실측 결과 | 비고 |
| :--- | :--- | :--- |
| 1만 줄 (`1.045 MB`) 초기 전체 스캔 | **`5.51 ~ 5.84 ms`** | 10만 줄(`10.45 MB`) 강제 스캔도 `59.11 ~ 60.12 ms` 완료 |
| 100k 클립보드 순수 복사 / 스플릿바 1,000회 | **`53.65 ms` / `0.06 ms`** | 직접 Win32 유니코드 복사 및 리사이즈 CPU 점유 0% |
| 한글 IME 입력 / 10만 줄 첫 줄 삽입 | **`0.12 ms` / `0.15 ms`** | 대용량 문서에서도 타이핑 지연 0에 가까운 `O(K + log L)` 증분 갱신 |
| 실기 `notepad++.exe` E2E & 차등 오라클 퍼저 | **`128 / 128 PASS`** | `1,000,000` 카오스 스텝 0 실패 · 자체 `408,161`건 검증 통과 |

---

## 5. 필수 확인 주의사항 및 실전 팁

1. **전역 스타일 덮어쓰기 해제**: **설정(Settings) → 스타일 설정...(Style Configurator...) → Global Styles → Global override**에서 **전경색 사용(Enable global foreground colour)**과 **글꼴 크기 사용(Enable global font size)**이 체크되어 있으면 강조 색상·크기가 무시되므로 반드시 체크 해제하세요.
2. **왼쪽 `Ctrl + Alt` 사용**: 한국어 키보드의 오른쪽 `Alt`는 한/영 전환 키이므로 단축키 사용 시 반드시 **왼쪽 `Ctrl` + 왼쪽 `Alt` + `1 ~ 6`**을 누르세요(단축키 변경: **설정 → 단축키 설정 → `Plugin commands`**).
3. **스마트 기호 숨김 & 오타 점선 힌트**: 일반 `Ctrl+C`는 사내메신저 전송용 원본 기호를 그대로 유지하며, 커서가 강조 스팬 내부로 들어갈 때만 회색 기호가 표시됩니다. 안쪽 공백이 빠진 `((오타))`는 주황색 점선으로 알려줍니다.
4. **코드 탭 보호 & 2MB 서킷브레이커**: `.py` / `.json` / `.html` 등 코드 구문 강조 탭은 건드리지 않으며, `2MB` 초과 대용량 `.txt` 로그는 열기 속도 보호 후 단축키·플러그인 메뉴 실행 시 해당 탭만 즉시 활성화됩니다.

---

## 6. 소스 코드 구조 및 직접 빌드 (`rust_src/`)

외부 crates.io 의존성이 **0개**(순수 Rust `std` + Win32 FFI 직접 바인딩)이므로 오프라인·사내 폐쇄망에서도 즉시 빌드 및 테스트할 수 있습니다.

```bash
# 단위 테스트 및 408,161건 자체 스트레스·복잡도 검증 실행
cd rust_src
cargo test
cargo run --release --bin diff_oracle -- --self-stress

# Windows 64-bit / 32-bit 무의존성 정적 DLL 크로스/네이티브 빌드 (MinGW-w64)
cargo build --release --lib --target x86_64-pc-windows-gnu
cargo build --release --lib --target i686-pc-windows-gnu
```

---

## 파일 구성 및 무결성 (SHA-256)

| 파일 | 크기 | SHA-256 |
| :--- | ---: | :--- |
| `messenger_theme_rust_plugin.zip` | `781,660 bytes` | `c7370640e0b448bc34647c5c3b9e01db9a950542532ef9c7a5470b70792fe439` |
| `notepad_messenger_setup_guide.pdf` | `511,431 bytes` | `2ed57519806d5323539e6052b4ec883ef8c55670c9b79d905e51e22045b8d1cc` |
| `x64/MessengerTheme.dll` | `612,352 bytes` | `e8f07315876ee9dd9c85e99cee9921d0ed35472b21d936ac433366f2daa20f0b` |
| `x86/MessengerTheme.dll` | `625,152 bytes` | `f5a13ce7c71a0da3b2d4cf0bd46071fc3e01825d25cb6fa169cd272bc42e0edb` |
| `install_messenger_theme.bat` | `7,314 bytes` | `45a7e21e482afc00b08307a17b5ee769a3c874dc3a9691d283f082886a4a792b` |
| `uninstall_messenger_theme.bat` | `3,273 bytes` | `23abf6496c6ca42cd487b5c88771c9c029932e091ec6b654aa125d4ea5184942` |
