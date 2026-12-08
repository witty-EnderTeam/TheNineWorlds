@echo off
REM Custom runner for nw-game: copies the executable to payload/ then runs it.
REM Invoked via .cargo/config.toml [target.x86_64-pc-windows-msvc] runner

setlocal enabledelayedexpansion

REM Arguments: %1 = path to the built executable, %2... = args to pass through
REM Cargo wraps the path in single quotes: 'target\debug\nw-game.exe'
if "%~1"=="" (
    echo ERROR: No executable path provided to runner
    exit /b 1
)

REM Remove surrounding single quotes if present
set "EXE_PATH=%~1"
set "EXE_PATH=!EXE_PATH:'=!"
shift

REM Build EXE_ARGS from remaining arguments
set "EXE_ARGS="
:loop_args
if "%~1"=="" goto :args_done
set "EXE_ARGS=!EXE_ARGS! %~1"
shift
goto :loop_args
:args_done

REM Determine profile from executable path (contains \debug\ or \release\)
set "PROFILE=debug"
echo !EXE_PATH! | findstr /I "\\release\\" >nul 2>&1 && set "PROFILE=release"

REM Build payload directory: target/<profile>/payload
set "PAYLOAD_DIR=target\!PROFILE!\payload"

REM Ensure payload directory exists
if not exist "!PAYLOAD_DIR!" mkdir "!PAYLOAD_DIR!"

REM Copy executable to payload
copy /Y "!EXE_PATH!" "!PAYLOAD_DIR!\" >nul
if errorlevel 1 (
    echo WARNING: Failed to copy executable to !PAYLOAD_DIR!
) else (
    for %%A in ("!EXE_PATH!") do echo Copied %%~nxA to !PAYLOAD_DIR!
)

REM Execute from payload directory
cd /d "!PAYLOAD_DIR!"
for %%A in ("!EXE_PATH!") do "%%~nxA"!EXE_ARGS!