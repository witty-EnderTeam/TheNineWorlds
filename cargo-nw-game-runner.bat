@echo off
REM Custom runner for nw-game: copies the executable to payload/ then runs it.
REM Invoked via .cargo/config.toml [target.x86_64-pc-windows-msvc] runner

setlocal enabledelayedexpansion

REM Arguments: %1 = path to the built executable, %2... = args to pass through
if "%~1"=="" (
    echo ERROR: No executable path provided to runner
    exit /b 1
)

set "EXE_PATH=%~1"
shift
set "EXE_ARGS=%*"

REM Determine profile from executable path (contains \debug\ or \release\)
set "PROFILE=debug"
echo %EXE_PATH% | findstr /I "\\release\\" >nul 2>&1 && set "PROFILE=release"

REM Build payload directory: target/<profile>/payload
set "PAYLOAD_DIR=target\%PROFILE%\payload"

REM Ensure payload directory exists
if not exist "%PAYLOAD_DIR%" mkdir "%PAYLOAD_DIR%"

REM Copy executable to payload
copy /Y "%EXE_PATH%" "%PAYLOAD_DIR%\" >nul
if errorlevel 1 (
    echo WARNING: Failed to copy executable to %PAYLOAD_DIR%
) else (
    echo Copied %~nx1 to %PAYLOAD_DIR%
)

REM Execute from payload directory
cd /d "%PAYLOAD_DIR%"
"%~nx1" %EXE_ARGS%