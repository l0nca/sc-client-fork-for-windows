@echo off
setlocal
set "brave=%ProgramFiles%\BraveSoftware\Brave-Browser\Application\brave.exe"
if not exist "%brave%" set "brave=%ProgramFiles(x86)%\BraveSoftware\Brave-Browser\Application\brave.exe"
if not exist "%brave%" set "brave=%LocalAppData%\BraveSoftware\Brave-Browser\Application\brave.exe"
if not exist "%brave%" (
  echo Brave was not found in its standard installation directories.
  exit /b 1
)
if /i "%~1"=="--check" (
  echo Brave is available: "%brave%"
  exit /b 0
)
start "" "%brave%" "https://soundcloud.com/"
