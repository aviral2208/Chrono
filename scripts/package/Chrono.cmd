@echo off
setlocal
if not exist "%~dp0bin\screentime-app.exe" goto missing
if not exist "%~dp0bin\screentime-daemon.exe" goto missing
if not exist "%~dp0Data\" mkdir "%~dp0Data"
if not exist "%~dp0Data\" goto unwritable
start "" "%~dp0bin\screentime-app.exe" --db "%~dp0Data\screentime.db"
exit /b
:missing
echo Extract the entire Chrono ZIP before starting. Both executables are required.
pause
exit /b 1
:unwritable
echo Move Chrono to a folder you can write to and try again.
pause
exit /b 1
