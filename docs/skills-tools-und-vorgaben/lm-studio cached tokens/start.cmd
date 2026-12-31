@echo off
rem Startet den lmstudio-cached-tokens Proxy, wenn er nicht schon laeuft.
setlocal
set "PORT=1235"
set "SCRIPT=%~dp0proxy.mjs"
set "NODE=node"
where node >nul 2>nul
if errorlevel 1 set "NODE=C:\Program Files\nodejs\node.exe"

powershell -NoProfile -Command "if (Get-NetTCPConnection -LocalPort %PORT% -State Listen -ErrorAction SilentlyContinue) { exit 1 } else { exit 0 }"
if errorlevel 1 (
  echo Proxy laeuft bereits auf Port %PORT%.
  exit /b 0
)

start "" /b "%NODE%" "%SCRIPT%"
echo Proxy gestartet auf Port %PORT%.
