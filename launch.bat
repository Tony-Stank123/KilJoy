@echo off
setlocal
cd /d "%~dp0"

if not exist "target\release\kiljoy.exe" (
    echo [KilJoy] Building release binary...
    cargo build --release || exit /b 1
)

rem kiljoy.exe always asks for administrator rights (needed for the HP BIOS interface).
start "" "target\release\kiljoy.exe"
