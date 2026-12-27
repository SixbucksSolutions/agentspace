@echo off
rem A stand-in for the AWS CLI (a program outside agentspace) used by conformance\keeper\test-unmet-keeper-sign-in.ps1. See docs/conformance.md.
rem It records each call's time and raw arguments to aws-calls.txt beside itself, and answers from files beside it. It reaches nothing:
rem   source-<profile>.txt  what `configure get source_profile --profile <profile>` prints; with no file it exits 255, as the AWS CLI does.
rem   region-<profile>.txt  what `configure get region --profile <profile>` prints; region-default.txt with no --profile. No file: exit 255.
rem   list.json             what `signin list-sessions` prints to stdout; list.err to stderr; list.exit its exit code, 0 with no file.
rem It hangs at signin list-sessions until go.txt is beside it when the case put list.hang there, and never without one.
setlocal DisableDelayedExpansion
>>"%~dp0aws-calls.txt" echo %TIME% %*
if /i "%~1"=="configure" if /i "%~3"=="source_profile" goto :source
if /i "%~1"=="configure" if /i "%~3"=="region" goto :region
if /i "%~1"=="signin" if /i "%~2"=="list-sessions" goto :list
>&2 echo The stand-in was called with a command it does not know.
exit /b 97

:source
if not exist "%~dp0source-%~5.txt" exit /b 255
type "%~dp0source-%~5.txt"
exit /b 0

:region
set "of=default"
if /i "%~4"=="--profile" set "of=%~5"
if not exist "%~dp0region-%of%.txt" exit /b 255
type "%~dp0region-%of%.txt"
exit /b 0

:list
if exist "%~dp0list.hang" if not exist "%~dp0go.txt" call :hang 2>"%~dp0held.txt"
if exist "%~dp0list.err" type "%~dp0list.err" 1>&2
if exist "%~dp0list.json" type "%~dp0list.json"
set "code=0"
if exist "%~dp0list.exit" set /p code=<"%~dp0list.exit"
exit /b %code%

:hang
rem Runs until go.txt is beside this file, or for at least 150 seconds, past the read's limit of 60. Its caller holds held.txt open for it
rem and for each program it starts, so a case sees by that file alone whether any of them still runs.
set /a "left=150"
:hangagain
if exist "%~dp0go.txt" exit /b 0
if %left% leq 0 exit /b 0
set /a "left-=1"
"%SystemRoot%\System32\ping.exe" -n 2 127.0.0.1 >nul
goto :hangagain
