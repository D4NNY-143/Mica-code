@echo off
setlocal
set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
cd /d "%ROOT%" || exit /b 1

if /i not "%PROCESSOR_ARCHITECTURE%"=="AMD64" (
    echo This bundle contains the windows-x86_64 runtime only.
    exit /b 2
)
if not defined CARGO set "CARGO=cargo"
if not defined VCVARS64 (
    echo Set VCVARS64 to the full path of your Visual Studio 2022 vcvars64.bat.
    exit /b 2
)
if not defined LIBCLANG_PATH (
    echo Set LIBCLANG_PATH to the directory containing libclang.dll.
    exit /b 2
)
if not exist "%VCVARS64%" (
    echo VCVARS64 does not exist: %VCVARS64%
    exit /b 2
)
if not exist "%LIBCLANG_PATH%\libclang.dll" (
    echo libclang.dll was not found in LIBCLANG_PATH.
    exit /b 2
)

call "%VCVARS64%" >nul
if errorlevel 1 exit /b 1
set "PATH=%LIBCLANG_PATH%;%PATH%"
set "CARGO_TARGET_DIR=%ROOT%\target"
set "DIST=%ROOT%\dist\windows-x86_64"
if exist "%DIST%" (
    echo Refusing to overwrite an existing dist directory: %DIST%
    exit /b 3
)

"%CARGO%" +stable-x86_64-pc-windows-msvc build --locked --offline --release --manifest-path "%ROOT%\Cargo.toml" -p mica-app --target x86_64-pc-windows-msvc
if errorlevel 1 exit /b 1

mkdir "%DIST%"
if errorlevel 1 exit /b 1
copy /y "%ROOT%\target\x86_64-pc-windows-msvc\release\mica-code.exe" "%DIST%\mica-code.exe" >nul
if errorlevel 1 exit /b 1
robocopy "%ROOT%\tools" "%DIST%\tools" /E /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 exit /b 1
robocopy "%ROOT%\assets" "%DIST%\assets" /E /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 exit /b 1
robocopy "%ROOT%\licenses" "%DIST%\licenses" /E /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 exit /b 1
copy /y "%ROOT%\README.md" "%DIST%\README.md" >nul
if errorlevel 1 exit /b 1
copy /y "%ROOT%\LICENSE" "%DIST%\LICENSE" >nul
if errorlevel 1 exit /b 1
copy /y "%ROOT%\THIRD_PARTY_NOTICES.md" "%DIST%\THIRD_PARTY_NOTICES.md" >nul
if errorlevel 1 exit /b 1

echo Build and staging completed: %DIST%
endlocal
