@echo off
rem A stand-in for agentspace-operator (a program outside agentspace) used by conformance\keeper\test-unmet-keeper-idle.ps1. See docs/conformance.md.
rem It records each call's time and arguments to op-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints to stderr, where the real operator prints its report and its stop lines, and exits with the code the case scripted in a file beside it.
rem It records to no-start.txt, beside itself, only whether AGENTSPACE_NO_START is 1, is unset or is something else, never its value.
rem It hangs until go.txt is beside it when the case put a .hang file there for the call, and never without one.
rem As the real operator, it refuses a status -Host value that holds a period, as the name of a host off linux/arm64 does: one stderr line in
rem the real operator's words and exit 2, before any .hang file, .exit file or State line. The call is recorded as any other.
setlocal DisableDelayedExpansion
set "nostart=other"
if not defined AGENTSPACE_NO_START set "nostart=unset"
if "%AGENTSPACE_NO_START%"=="1" set "nostart=1"
>>"%~dp0no-start.txt" echo op %nostart%
>>"%~dp0op-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo op %TIME% %*
if /i "%~1"=="status" if /i "%~2"=="-All" goto :statusall
if /i "%~1"=="status" if /i "%~2"=="-Host" goto :statushost
if /i "%~1"=="down" goto :down
>&2 echo The stand-in was called with a command it does not know.
exit /b 97

:statusall
if exist "%~dp0status-all.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
if exist "%~dp0status-all.txt" type "%~dp0status-all.txt" 1>&2
set "code=0"
if exist "%~dp0status-all.exit" set /p code=<"%~dp0status-all.exit"
exit /b %code%

:statushost
set "hostarg=%~3"
if defined hostarg if not "%hostarg:.=%"=="%hostarg%" goto :dottedhost
if exist "%~dp0status-host-%~3.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
>&2 echo State     running
set "code=0"
if exist "%~dp0status-host-%~3.exit" set /p code=<"%~dp0status-host-%~3.exit"
exit /b %code%

:dottedhost
>&2 echo agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '%~3'.
exit /b 2

:down
>&2 echo Stopping the running hosts.
set "code=0"
if exist "%~dp0down.exit" set /p code=<"%~dp0down.exit"
exit /b %code%

:hang
rem Runs until go.txt is beside this file, or for at least 150 seconds, past every bound of keeper.md. Its caller holds held.txt open for it
rem and for each program it starts, so a case sees by that file alone whether any of them still runs.
set /a "left=150"
:hangagain
if exist "%~dp0go.txt" exit /b 0
if %left% leq 0 exit /b 0
set /a "left-=1"
"%SystemRoot%\System32\ping.exe" -n 2 127.0.0.1 >nul
goto :hangagain
