@echo off
rem A stand-in for ssh (a program outside agentspace) used by conformance\keeper\test-unmet-keeper-idle.ps1. See docs/conformance.md.
rem It records each call's time and arguments to ssh-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints the remote command's output to stdout, where ssh prints it, and its own diagnostics to stderr, from files beside it named for the
rem host alias (the ninth word of the call, after the four -o pairs of keeper.md, Its programs), and exits with the code the case scripted in a file named the same way.
rem It records to no-start.txt, beside itself, only whether AGENTSPACE_NO_START is 1, is unset or is something else, never its value.
rem It hangs until go.txt is beside it when the case put a .hang file there for the call, and never without one.
setlocal DisableDelayedExpansion
set "nostart=other"
if not defined AGENTSPACE_NO_START set "nostart=unset"
if "%AGENTSPACE_NO_START%"=="1" set "nostart=1"
>>"%~dp0no-start.txt" echo ssh %nostart%
>>"%~dp0ssh-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo ssh %TIME% %*
if exist "%~dp0ssh-%~9.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
if exist "%~dp0ssh-%~9.err" type "%~dp0ssh-%~9.err" 1>&2
if exist "%~dp0ssh-%~9.out" type "%~dp0ssh-%~9.out"
set "code=0"
if exist "%~dp0ssh-%~9.exit" set /p code=<"%~dp0ssh-%~9.exit"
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
