@echo off
setlocal EnableExtensions DisableDelayedExpansion
chcp 65001 >nul 2>&1
pushd "%~dp0" >nul 2>&1

set "SILENT=0"
set "PURGE_CFG=0"
set "CUSTOM_DIR="

:parse_args
if "%~1"=="" goto :args_done
if /I "%~1"=="/silent" (
    set "SILENT=1"
    shift
    goto :parse_args
)
if /I "%~1"=="/S" (
    set "SILENT=1"
    shift
    goto :parse_args
)
if /I "%~1"=="/purge" (
    set "PURGE_CFG=1"
    shift
    goto :parse_args
)
if not defined CUSTOM_DIR set "CUSTOM_DIR=%~1"
shift
goto :parse_args
:args_done

set "NPP_DIR="
if not defined CUSTOM_DIR goto :after_custom
:strip_custom_bs
if not defined CUSTOM_DIR goto :after_custom
if not "%CUSTOM_DIR:~-1%"=="\" goto :check_custom_dir
set "CUSTOM_DIR=%CUSTOM_DIR:~0,-1%"
goto :strip_custom_bs
:check_custom_dir
if exist "%CUSTOM_DIR%\notepad++.exe" set "NPP_DIR=%CUSTOM_DIR%"
:after_custom

if not defined NPP_DIR if exist "%~dp0notepad++.exe" (
    for %%I in ("%~dp0.") do set "NPP_DIR=%%~fI"
)
if not defined NPP_DIR if exist "%~dp0..\notepad++.exe" (
    for %%I in ("%~dp0..") do set "NPP_DIR=%%~fI"
)
if not defined NPP_DIR call :try_reg "HKLM\SOFTWARE\Notepad++"
if not defined NPP_DIR call :try_reg "HKLM\SOFTWARE\WOW6432Node\Notepad++"
if not defined NPP_DIR call :try_reg "HKCU\SOFTWARE\Notepad++"
if not defined NPP_DIR call :try_dir "%ProgramFiles%\Notepad++"
if not defined NPP_DIR if defined ProgramFiles(x86) call :try_dir "%ProgramFiles(x86)%\Notepad++"
if not defined NPP_DIR call :try_dir "%LocalAppData%\Programs\Notepad++"

if defined NPP_DIR goto :got_npp_dir
echo [오류] Notepad++ 설치 경로를 찾을 수 없습니다.
if "%SILENT%"=="0" pause
popd >nul 2>&1
exit /b 2

:got_npp_dir
set "DEST_DIR=%NPP_DIR%\plugins\MessengerTheme"
set "DEST_DLL=%DEST_DIR%\MessengerTheme.dll"
set "FLAT_DLL=%NPP_DIR%\plugins\MessengerTheme.dll"

if defined APPDATA (
    if exist "%APPDATA%\Notepad++\plugins\MessengerTheme.dll" del /F /Q "%APPDATA%\Notepad++\plugins\MessengerTheme.dll" >nul 2>&1
    if exist "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme.dll" del /F /Q "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme.dll" >nul 2>&1
    if exist "%APPDATA%\Notepad++\plugins\MessengerTheme" rmdir "%APPDATA%\Notepad++\plugins\MessengerTheme" >nul 2>&1
)

if exist "%FLAT_DLL%" del /F /Q "%FLAT_DLL%" >nul 2>&1
if not exist "%DEST_DLL%" goto :after_del_dll
del /F /Q "%DEST_DLL%" >nul 2>&1
if not exist "%DEST_DLL%" if not exist "%FLAT_DLL%" goto :after_del_dll
echo [제거 실패] Notepad++를 먼저 종료하거나 관리자 권한으로 다시 실행해 주세요.
if "%SILENT%"=="0" pause
popd >nul 2>&1
exit /b 5
:after_del_dll

if exist "%DEST_DIR%" rmdir "%DEST_DIR%" >nul 2>&1

if not "%PURGE_CFG%"=="1" goto :done_uninst
if exist "%APPDATA%\Notepad++\plugins\Config\MessengerTheme.ini" (
    del /F /Q "%APPDATA%\Notepad++\plugins\Config\MessengerTheme.ini" >nul 2>&1
)
if exist "%NPP_DIR%\plugins\Config\MessengerTheme.ini" (
    del /F /Q "%NPP_DIR%\plugins\Config\MessengerTheme.ini" >nul 2>&1
)
:done_uninst

echo [제거 완료] MessengerTheme.dll 플러그인이 깔끔하게 제거되었습니다.
if "%SILENT%"=="0" pause
popd >nul 2>&1
exit /b 0

:try_reg
if defined NPP_DIR exit /b 0
for /F "tokens=2,*" %%P in ('reg query "%~1" /ve 2^>nul ^| findstr /I "REG_"') do call :try_dir "%%~Q"
exit /b 0

:try_dir
if defined NPP_DIR exit /b 0
set "CAND_DIR=%~1"
:strip_cand_bs
if not defined CAND_DIR exit /b 0
if not "%CAND_DIR:~-1%"=="\" goto :check_cand_exe
set "CAND_DIR=%CAND_DIR:~0,-1%"
goto :strip_cand_bs
:check_cand_exe
if exist "%CAND_DIR%\notepad++.exe" set "NPP_DIR=%CAND_DIR%"
exit /b 0
