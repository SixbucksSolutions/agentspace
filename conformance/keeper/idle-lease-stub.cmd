@echo off
rem A stand-in for the lease CLI, agentspace (a program outside agentspace), used by conformance\keeper\test-unmet-keeper-idle.ps1. See docs/conformance.md.
rem It records each call's time and arguments to lease-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints the lease document to stdout, where the real program prints it, and exits with the code the case scripted for that lease in a file beside it.
setlocal DisableDelayedExpansion
>>"%~dp0lease-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo cli %TIME% %*
if /i "%~1"=="lease" if /i "%~2"=="release" goto :release
>&2 echo The stand-in was called with a command it does not know.
exit /b 97

:release
echo {"id":"%~3","state":"released","project":"swimcoach"}
set "code=0"
if exist "%~dp0release-%~3.exit" set /p code=<"%~dp0release-%~3.exit"
exit /b %code%
