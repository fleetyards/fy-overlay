@echo off
rem Runs the overlay in dev mode with the MSVC BuildTools environment.
rem Data: https://fleetyards.net/overlay, or FY_OVERLAY_DATA (URL or local folder) to override.
cd /d "%~dp0"
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
pnpm tauri dev %*
