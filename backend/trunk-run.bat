@echo off
REM trunk-run.bat — 自动寻找可用端口（8080 起），然后启动 trunk serve
REM 用法：trunk-run [trunk 命令，默认 serve]
setlocal enabledelayedexpansion

set BASE_PORT=8080
set MAX_PORT=8107
set CMD=serve

if not "%~1"=="" set CMD=%~1

for /L %%p in (%BASE_PORT%, 1, %MAX_PORT%) do (
    netstat -ano | findstr ":%%p " | findstr LISTENING >nul
    if errorlevel 1 (
        echo [trunk-run] port %%p available — starting trunk %CMD%
        trunk %CMD% --port %%p
        exit /b
    )
)
echo [trunk-run] no port available in %BASE_PORT%-%MAX_PORT%
exit /b 1
