@echo off
set "EXE_PATH=%~1"
if "%EXE_PATH%"=="" (
    echo Error: No executable path provided
    exit /b 1
)

for %%i in ("%EXE_PATH%") do set "EXE_DIR=%%~dpi"
set "PATH=%EXE_DIR%deps;%PATH%"
cd /d "%EXE_DIR%"
"%EXE_PATH%"