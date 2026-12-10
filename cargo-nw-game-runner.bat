@echo off
:: Custom runner for nw-game on Windows: copies binary to payload/ and runs it
:: This makes cargo run/cargo test produce a complete payload folder with binary + assets

set "EXE_PATH=%~1"
set "SCRIPT_DIR=%~dp0"
if "%EXE_PATH%"=="" (
    echo Error: No executable path provided
    exit /b 1
)

:: Get profile directory (debug or release) from the executable path
for /f "delims=" %%i in ("%EXE_PATH%") do set "EXE_DIR=%%~dpi"
set "PROFILE_DIR=%EXE_DIR%..\"

:: Copy executable to payload directory
set "PAYLOAD_DIR=%PROFILE_DIR%payload"
if not exist "%PAYLOAD_DIR%" mkdir "%PAYLOAD_DIR%"
copy "%EXE_PATH%" "%PAYLOAD_DIR%\" >nul 2>&1

:: Change to payload directory and run the executable
cd /d "%PAYLOAD_DIR%"
start "" "nw-game.exe"