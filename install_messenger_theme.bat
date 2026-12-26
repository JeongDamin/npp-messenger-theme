@echo off
setlocal EnableExtensions DisableDelayedExpansion
chcp 65001 >nul 2>&1
pushd "%~dp0" >nul 2>&1

set "SCRIPT_DIR=%~dp0"
set "SILENT=0"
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
if not defined CUSTOM_DIR set "CUSTOM_DIR=%~1"
shift
goto :parse_args
:args_done

echo ============================================================================
echo  [Notepad++ 사내메신저 실시간 강조 테마 v4.2.5 - 무의존성 Native Rust 플러그인]
echo ============================================================================
echo.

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
if "%SILENT%"=="1" (
    echo [오류] Notepad++ 설치 폴더를 찾을 수 없습니다. 첫 번째 인자로 경로를 지정하세요.
    popd >nul 2>&1
    exit /b 2
)
echo [안내] 기본 설치 경로에서 Notepad++를 찾지 못했습니다 (다운로드/포터블 폴더 등).
set "USER_NPP="
set /p "USER_NPP=notepad++.exe가 들어 있는 폴더 경로를 붙여넣고 Enter를 누르세요: "
if defined USER_NPP set "USER_NPP=%USER_NPP:"=%"
:strip_user_bs
if not defined USER_NPP goto :check_user_dir
if not "%USER_NPP:~-1%"=="\" goto :check_user_dir
set "USER_NPP=%USER_NPP:~0,-1%"
goto :strip_user_bs
:check_user_dir
if exist "%USER_NPP%\notepad++.exe" set "NPP_DIR=%USER_NPP%"
if defined NPP_DIR goto :got_npp_dir
echo [오류] 입력하신 경로에 notepad++.exe가 없습니다: %USER_NPP%
pause
popd >nul 2>&1
exit /b 2

:got_npp_dir
set "ALT_NPP="
call :check_alt "%ProgramFiles%\Notepad++"
if not defined ALT_NPP if defined ProgramFiles(x86) call :check_alt "%ProgramFiles(x86)%\Notepad++"
if not defined ALT_NPP goto :after_alt_notice
echo [안내] 다른 Notepad++ 설치 경로도 함께 감지되었습니다 (포터블/설치형 공존):
echo        - 현재 설치 대상: %NPP_DIR%
echo        - 추가 감지 경로: %ALT_NPP%
echo        (포터블 폴더에 설치하려면 해당 포터블 폴더 안에 압축을 풀거나 경로를 인자로 넘기세요.)
echo.
:after_alt_notice

set "NPP_EXE=%NPP_DIR%\notepad++.exe"
set "ARCH="
for /F "usebackq delims=" %%M in (`powershell -NoProfile -NonInteractive -Command "$p=$env:NPP_EXE; $b=[IO.File]::ReadAllBytes($p); $o=[BitConverter]::ToInt32($b,60); $m=[BitConverter]::ToUInt16($b,$o+4); if($m -eq 34404){'x64'}elseif($m -eq 332){'x86'}else{'unknown'}" 2^>nul`) do (
    set "ARCH=%%M"
)

if "%ARCH%"=="x64" goto :arch_done
if "%ARCH%"=="x86" goto :arch_done
certutil -dump "%NPP_EXE%" 2>nul | findstr /I "8664" >nul 2>&1
if not errorlevel 1 set "ARCH=x64"
if "%ARCH%"=="x64" goto :arch_done
certutil -dump "%NPP_EXE%" 2>nul | findstr /I "014c" >nul 2>&1
if not errorlevel 1 set "ARCH=x86"
if "%ARCH%"=="x86" goto :arch_done

echo [경고] PowerShell/certutil 실행이 제한되어 PE 헤더 자동 판별을 생략하고 경로/OS 기준으로 추정합니다.
echo        (64비트 Windows에서 32비트 포터블 Notepad++를 쓰시는 경우 반드시 x86\MessengerTheme.dll을 사용해야 합니다!)
echo "%NPP_DIR%" | find /I "(x86)" >nul
if not errorlevel 1 (
    set "ARCH=x86"
    goto :arch_done
)
if /I "%PROCESSOR_ARCHITECTURE%"=="x86" (
    if not defined PROCESSOR_ARCHITEW6432 (
        set "ARCH=x86"
    ) else (
        set "ARCH=x64"
    )
) else (
    set "ARCH=x64"
)
:arch_done

set "SRC_DLL=%SCRIPT_DIR%%ARCH%\MessengerTheme.dll"
if exist "%SRC_DLL%" goto :src_ok
echo [오류] 플러그인 원본 파일을 찾을 수 없습니다: %SRC_DLL%
if "%SILENT%"=="0" pause
popd >nul 2>&1
exit /b 3
:src_ok

:: AppData\Roaming\Notepad++\plugins 에 구버전 중복 DLL이 남아 있으면 v7.3.2 등이 우선 로드하므로 자동 정리
if defined APPDATA (
    if exist "%APPDATA%\Notepad++\plugins\MessengerTheme.dll" (
        echo [정리] AppData 내 구버전 중복 DLL 제거: "%APPDATA%\Notepad++\plugins\MessengerTheme.dll"
        del /F /Q "%APPDATA%\Notepad++\plugins\MessengerTheme.dll" >nul 2>&1
    )
    if exist "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme.dll" (
        echo [정리] AppData 내 구버전 중복 DLL 제거: "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme.dll"
        del /F /Q "%APPDATA%\Notepad++\plugins\MessengerTheme\MessengerTheme.dll" >nul 2>&1
        rmdir "%APPDATA%\Notepad++\plugins\MessengerTheme" >nul 2>&1
    )
)

set "LEGACY_FLAT=0"
if exist "%NPP_DIR%\plugins\mimeTools.dll" set "LEGACY_FLAT=1"
if exist "%NPP_DIR%\plugins\NppConverter.dll" set "LEGACY_FLAT=1"
if exist "%NPP_DIR%\plugins\NppExport.dll" set "LEGACY_FLAT=1"
if exist "%NPP_DIR%\SciLexer.dll" if not exist "%NPP_DIR%\plugins\mimeTools\mimeTools.dll" set "LEGACY_FLAT=1"

if "%LEGACY_FLAT%"=="1" (
    set "DEST_DIR=%NPP_DIR%\plugins"
    set "DEST_DLL=%NPP_DIR%\plugins\MessengerTheme.dll"
    if exist "%NPP_DIR%\plugins\MessengerTheme\MessengerTheme.dll" del /F /Q "%NPP_DIR%\plugins\MessengerTheme\MessengerTheme.dll" >nul 2>&1
    if exist "%NPP_DIR%\plugins\MessengerTheme" rmdir "%NPP_DIR%\plugins\MessengerTheme" >nul 2>&1
) else (
    set "DEST_DIR=%NPP_DIR%\plugins\MessengerTheme"
    set "DEST_DLL=%NPP_DIR%\plugins\MessengerTheme\MessengerTheme.dll"
    if exist "%NPP_DIR%\plugins\MessengerTheme.dll" del /F /Q "%NPP_DIR%\plugins\MessengerTheme.dll" >nul 2>&1
)

if not exist "%DEST_DIR%" mkdir "%DEST_DIR%" 2>nul

copy /Y "%SRC_DLL%" "%DEST_DLL%" >nul 2>&1
if not errorlevel 1 goto :copy_ok
echo [설치 실패] "%DEST_DLL%" 파일에 쓸 수 없습니다.
echo   1) 실행 중인 Notepad++를 모두 종료한 뒤 다시 실행해 보세요.
echo   2) C:\Program Files 경로에 설치된 경우, 이 배치 파일을 우클릭하여
echo      [관리자 권한으로 실행(Run as administrator)]으로 실행해 주세요.
if "%SILENT%"=="0" pause
popd >nul 2>&1
exit /b 5
:copy_ok

del /F /Q "%DEST_DLL%:Zone.Identifier" >nul 2>&1

echo [설치 완료 - v4.2.5]
echo   - 대상 Notepad++ : %NPP_EXE% (감지 아키텍처: %ARCH%)
echo   - 설치된 플러그인: %DEST_DLL%
echo   - 진단 로그 위치 : %DEST_DIR%\MessengerTheme_trace.log (읽기 전용 폴더인 경우 %%TEMP%%\MessengerTheme_trace.log)
echo   - 기본 단축키    : 왼쪽 Ctrl + Alt + 1 ~ 6
echo.
echo 이제 Notepad++를 실행(또는 재시작)한 뒤 .txt 탭에서 바로 사용하세요!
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

:check_alt
set "ALT_CAND=%~1"
if not defined ALT_CAND exit /b 0
if not exist "%ALT_CAND%\notepad++.exe" exit /b 0
if /I not "%NPP_DIR%"=="%ALT_CAND%" set "ALT_NPP=%ALT_CAND%"
exit /b 0
