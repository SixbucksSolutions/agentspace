@echo off
REM A stub for ssh (a program outside agentspace) used by the keeper conformance checks. See docs/conformance.md.
rem The stand-in for ssh.exe in conformance\keeper\test-unmet-holder-refused.ps1, copied into a case's own folder and run as the holder.
rem It prints one line, then looks once a second, for about 10 minutes at the most, for a file the case put beside it, and takes each once:
rem   note.txt   It prints that file to stderr, where real ssh prints its errors, and goes on waiting.
rem   flood.txt  It prints big.txt, which the case wrote, to stdout, so that its own log grows past 1 MiB, and goes on waiting.
rem   say.txt    It prints that file to stderr and ends with exit 255, as ssh does for an error of its own.
rem A case renames each file into place, so that none is read half written, and a taken file is deleted, so that the next holder of the same
rem case waits. Its arguments are on its own command line, which is how a check finds it. It connects nowhere.
setlocal DisableDelayedExpansion
echo stub-started %*
set n=0
:wait
if exist "%~dp0note.txt" goto :note
if exist "%~dp0flood.txt" goto :flood
if exist "%~dp0say.txt" goto :say
set /a n+=1
if %n% GEQ 600 exit /b 1
ping -n 2 127.0.0.1 >nul
goto :wait

:note
type "%~dp0note.txt" 1>&2
del "%~dp0note.txt"
goto :wait

:flood
del "%~dp0flood.txt"
type "%~dp0big.txt"
goto :wait

:say
type "%~dp0say.txt" 1>&2
del "%~dp0say.txt"
exit /b 255
