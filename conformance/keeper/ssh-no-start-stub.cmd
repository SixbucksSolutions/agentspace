@echo off
REM A stub for ssh (a program outside agentspace) used by the keeper conformance checks. See docs/conformance.md.
rem The stand-in for ssh.exe in conformance\keeper\test-holder-no-start.ps1, copied into a case's own folder and run as the holder.
rem Each start counts itself in count.txt and writes try-<n>.txt: yes when AGENTSPACE_NO_START is exactly 1 in its own
rem environment, and no otherwise. It never writes the value of that or of any variable. The file's creation time is the try's.
rem Then the files the case put beside it say what it does, and they stay until the case removes them:
rem   other.txt        It prints another error of ssh to stderr and ends with exit 255.
rem   refuse-slow.txt  It waits about 1 second, prints the words of a ProxyCommand that may not start the host and ends with 255.
rem   refuse.txt       The same, at once.
rem With none of them it stays alive, for about 10 minutes at the most, and takes one file the case put beside it:
rem   end.txt          It prints another error of ssh to stderr and ends with exit 255.
rem A case renames each file into place, so that none is read half written. Its arguments are on its own command line, which is how
rem a check finds it. It connects nowhere.
setlocal EnableDelayedExpansion
set ns=no
if "!AGENTSPACE_NO_START!"=="1" set ns=yes
endlocal & set ns=%ns%
setlocal DisableDelayedExpansion
set n=0
if exist "%~dp0count.txt" set /p n=<"%~dp0count.txt"
set /a n+=1
>"%~dp0count.txt" echo %n%
>"%~dp0try-%n%.txt" echo %ns%
if exist "%~dp0other.txt" goto :other
if exist "%~dp0refuse-slow.txt" goto :slow
if exist "%~dp0refuse.txt" goto :refuse
echo stub-started %*
set w=0
:alive
if exist "%~dp0end.txt" goto :end
set /a w+=1
if %w% GEQ 600 exit /b 1
ping -n 2 127.0.0.1 >nul
goto :alive

:end
del "%~dp0end.txt"
:other
1>&2 echo Connection reset by 192.0.2.1 port 22
exit /b 255

:slow
ping -n 2 127.0.0.1 >nul
:refuse
1>&2 echo agentspace: The host is not running, and this connection may not start it; no connection was opened.
exit /b 255
