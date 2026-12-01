@echo off
rem A stand-in for ssh (a program outside agentspace) used by conformance\keeper\test-unmet-keeper-idle.ps1. See docs/conformance.md.
rem It records each call's time and arguments to ssh-calls.txt, and to order.txt, which the other two stand-ins share, both beside itself.
rem It prints the remote command's output to stdout, where ssh prints it, and its own diagnostics to stderr, from files beside it named for the
rem host alias (the seventh word of the call), and exits with the code the case scripted in a file named the same way.
setlocal DisableDelayedExpansion
>>"%~dp0ssh-calls.txt" echo %TIME% %*
>>"%~dp0order.txt" echo ssh %TIME% %*
if exist "%~dp0ssh-%~7.err" type "%~dp0ssh-%~7.err" 1>&2
if exist "%~dp0ssh-%~7.out" type "%~dp0ssh-%~7.out"
set "code=0"
if exist "%~dp0ssh-%~7.exit" set /p code=<"%~dp0ssh-%~7.exit"
exit /b %code%
