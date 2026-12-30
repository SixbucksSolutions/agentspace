@echo off
rem A stand-in for the lease CLI, agentspace (a program outside agentspace), used by conformance\keeper\test-unmet-keeper-idle.ps1 and test-unmet-keeper-waiting.ps1. See docs/conformance.md.
rem It records each call's time and arguments to lease-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints the lease document to stdout, where the real program prints it, and exits with the code the case scripted for that lease in a file beside it.
rem It records to no-start.txt, beside itself, only whether AGENTSPACE_NO_START is 1, is unset or is something else, never its value.
rem It hangs until go.txt is beside it when the case put a .hang file there for the call, and never without one.
rem A lease get is recorded to get-calls.txt alone, not to lease-calls.txt or order.txt, since the keeper asks it beside the check that releases.
rem It prints get-<id>.err to stderr and then a pending lease document to stdout, and exits with the code in get-<id>.exit.
setlocal DisableDelayedExpansion
if /i "%~1"=="lease" if /i "%~2"=="get" goto :get
set "nostart=other"
if not defined AGENTSPACE_NO_START set "nostart=unset"
if "%AGENTSPACE_NO_START%"=="1" set "nostart=1"
>>"%~dp0no-start.txt" echo cli %nostart%
>>"%~dp0lease-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo cli %TIME% %*
if /i "%~1"=="lease" if /i "%~2"=="release" goto :release
>&2 echo The stand-in was called with a command it does not know.
exit /b 97

:get
>>"%~dp0get-calls.txt" echo %TIME% %*
if exist "%~dp0get-%~3.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
if exist "%~dp0get-%~3.err" type "%~dp0get-%~3.err" 1>&2
echo {"id":"%~3","state":"pending","project":"p"}
set "code=0"
if exist "%~dp0get-%~3.exit" set /p code=<"%~dp0get-%~3.exit"
exit /b %code%

:release
if exist "%~dp0release-%~3.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
echo {"id":"%~3","state":"released","project":"swimcoach"}
set "code=0"
if exist "%~dp0release-%~3.exit" set /p code=<"%~dp0release-%~3.exit"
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
