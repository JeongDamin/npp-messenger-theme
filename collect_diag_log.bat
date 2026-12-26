@echo off
setlocal EnableExtensions DisableDelayedExpansion
chcp 65001 >nul 2>&1
pushd "%~dp0" >nul 2>&1

set "SILENT=0"
set "CUSTOM_DIR="

:parse_args
if "%~1"=="" goto :args_done
if /I "%~1"=="/silent" (
    set "SILENT=1"
    shift
    goto :parse_args
)
if not defined CUSTOM_DIR set "CUSTOM_DIR=%~1"
shift
goto :parse_args
:args_done

set "REPORT=%~dp0MessengerTheme_diag_report.txt"
echo ============================================================================ > "%REPORT%"
echo  MessengerTheme v4.2.6 독립 진단 리포트 (Rust/Python 실행 불필요) >> "%REPORT%"
echo ============================================================================ >> "%REPORT%"
echo 생성 시각: %DATE% %TIME% >> "%REPORT%"
echo OS 아키텍처: PROCESSOR_ARCHITECTURE=%PROCESSOR_ARCHITECTURE% / WOW64=%PROCESSOR_ARCHITEW6432% >> "%REPORT%"
ver >> "%REPORT%" 2>&1
echo. >> "%REPORT%"

set "NPP_DIR="
if defined CUSTOM_DIR if exist "%CUSTOM_DIR%\notepad++.exe" set "NPP_DIR=%CUSTOM_DIR%"
if not defined NPP_DIR if exist "%~dp0notepad++.exe" for %%I in ("%~dp0.") do set "NPP_DIR=%%~fI"
if not defined NPP_DIR if exist "%~dp0..\notepad++.exe" for %%I in ("%~dp0..") do set "NPP_DIR=%%~fI"
if defined NPP_DIR goto :after_prompt_dir
if not "%SILENT%"=="0" goto :after_prompt_dir
echo [진단 도구] 다운로드 폴더 등 실제 실행 중인 notepad++.exe 폴더 경로가 있으면 입력하세요.
echo            - 그냥 Enter를 누르면 AppData / TEMP 및 기본 설치 경로를 자동 스캔합니다.
set /p "CUSTOM_DIR=notepad++.exe 폴더 경로 [선택]: "
:after_prompt_dir
if defined CUSTOM_DIR set "CUSTOM_DIR=%CUSTOM_DIR:"=%"
if defined CUSTOM_DIR if exist "%CUSTOM_DIR%\notepad++.exe" set "NPP_DIR=%CUSTOM_DIR%"

if defined NPP_DIR (
    echo [대상 Notepad++ 폴더]: %NPP_DIR% >> "%REPORT%"
    dir "%NPP_DIR%\notepad++.exe" "%NPP_DIR%\SciLexer.dll" "%NPP_DIR%\doLocalConf.xml" >> "%REPORT%" 2>&1
    echo. >> "%REPORT%"
    echo [대상 plugins 폴더 목록] >> "%REPORT%"
    dir "%NPP_DIR%\plugins" >> "%REPORT%" 2>&1
    if exist "%NPP_DIR%\plugins\MessengerTheme" dir "%NPP_DIR%\plugins\MessengerTheme" >> "%REPORT%" 2>&1
) else (
    echo [대상 Notepad++ 폴더]: 직접 지정되지 않음 (기본/AppData/TEMP 스캔 진행) >> "%REPORT%"
)

echo. >> "%REPORT%"
echo [AppData\Roaming\Notepad++\plugins 중복/잔존 파일 점검] >> "%REPORT%"
if defined APPDATA (
    if exist "%APPDATA%\Notepad++\plugins" (
        dir "%APPDATA%\Notepad++\plugins" >> "%REPORT%" 2>&1
        if exist "%APPDATA%\Notepad++\plugins\MessengerTheme" dir "%APPDATA%\Notepad++\plugins\MessengerTheme" >> "%REPORT%" 2>&1
    ) else (
        echo   AppData plugins 폴더 없음 >> "%REPORT%"
    )
)

echo. >> "%REPORT%"
echo ============================================================================ >> "%REPORT%"
echo  MessengerTheme_trace.log 수집 결과 >> "%REPORT%"
echo ============================================================================ >> "%REPORT%"
set "FOUND_LOG=0"

if defined NPP_DIR call :append_log "%NPP_DIR%\plugins\MessengerTheme_trace.log"
if defined NPP_DIR call :append_log "%NPP_DIR%\plugins\MessengerTheme\MessengerTheme_trace.log"
if defined APPDATA call :append_log "%APPDATA%\Notepad++\plugins\MessengerTheme_trace.log"
if defined APPDATA call :append_log "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme_trace.log"
if defined TEMP call :append_log "%TEMP%\MessengerTheme_trace.log"

if not "%FOUND_LOG%"=="0" goto :after_not_found
echo [안내] 아직 생성된 MessengerTheme_trace.log 파일을 찾지 못했습니다. >> "%REPORT%"
echo   - v4.2.6 DLL로 교체한 뒤 Notepad++를 한 번 실행해 주세요. >> "%REPORT%"
echo   - 그래도 로그가 없다면 DLL 우클릭 [속성 - 차단 해제] 여부와 x86/x64 비트 일치 여부를 확인해 주세요. >> "%REPORT%"
:after_not_found

echo.
type "%REPORT%"
echo.
echo [완료] 진단 리포트가 저장되었습니다: "%REPORT%"
if "%SILENT%"=="0" (
    start "" notepad.exe "%REPORT%" >nul 2>&1
    pause
)
popd >nul 2>&1
exit /b 0

:append_log
if not exist "%~1" exit /b 0
set "FOUND_LOG=1"
echo. >> "%REPORT%"
echo --- [로그 파일 발견: %~1] --- >> "%REPORT%"
type "%~1" >> "%REPORT%" 2>&1
exit /b 0
