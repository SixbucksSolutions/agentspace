@echo off
rem A stand-in for agentspace-operator (a program outside agentspace) used by conformance\keeper\test-unmet-keeper-idle.ps1. See docs/conformance.md.
rem It records each call's time and arguments to op-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints to stderr, where the real operator prints its report and its stop lines, and exits with the code the case scripted in a file beside it.
setlocal DisableDelayedExpansion
>>"%~dp0op-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo op %TIME% %*
if /i "%~1"=="status" if /i "%~2"=="-All" goto :statusall
if /i "%~1"=="status" if /i "%~2"=="-Host" goto :statushost
if /i "%~1"=="down" goto :down
>&2 echo The stand-in was called with a command it does not know.
exit /b 97

:statusall
if exist "%~dp0status-all.txt" type "%~dp0status-all.txt" 1>&2
set "code=0"
if exist "%~dp0status-all.exit" set /p code=<"%~dp0status-all.exit"
exit /b %code%

:statushost
>&2 echo State     running
set "code=0"
if exist "%~dp0status-host-%~3.exit" set /p code=<"%~dp0status-host-%~3.exit"
exit /b %code%

:down
>&2 echo Stopping the running hosts.
set "code=0"
if exist "%~dp0down.exit" set /p code=<"%~dp0down.exit"
exit /b %code%
