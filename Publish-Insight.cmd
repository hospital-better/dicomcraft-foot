@echo off
setlocal
cd /d "%~dp0"
set "base=f6b73591d754b9a4422fcc084d9f37309121a184"
set "revision=50a8fe656add9cb9b84a9f48426f60bd0f6a6945"
set "repo=https://github.com/hospital-better/dicomcraft-foot.git"
if defined GIT_INDEX_FILE goto failed
if defined GIT_DIR goto failed
if defined GIT_WORK_TREE goto failed
if not exist ".git\HEAD" goto failed
if not exist "Foot-Insight.bundle" goto failed
for /f %%A in ('git symbolic-ref --short HEAD') do set "currentbranch=%%A"
if not "%currentbranch%"=="main" goto failed
for /f %%A in ('git rev-parse HEAD') do set "headsha=%%A"
for /f "delims=" %%A in ('git remote get-url --push origin') do set "remoteurl=%%A"
if not "%remoteurl%"=="%repo%" goto failed
if "%headsha%"=="%revision%" goto publish
if not "%headsha%"=="%base%" goto failed
git diff --cached --quiet || goto failed
git bundle verify ".\Foot-Insight.bundle" || goto failed
git bundle unbundle ".\Foot-Insight.bundle" || goto failed
git merge-base --is-ancestor "%base%" "%revision%" || goto failed
if not exist "target" mkdir target
set "GIT_INDEX_FILE=%CD%\target\verify-foot-%revision%.index"
git read-tree "%revision%" || goto failed
git diff --quiet -- || goto failed
set "GIT_INDEX_FILE="
git diff --cached --quiet || goto failed
git update-ref -m "Fast-forward reviewed Foot Insight changes" refs/heads/main "%revision%" "%base%" || goto failed
git read-tree "%revision%" || goto failed
:publish
git push -u origin main || goto failed
git status --short --branch
echo Published %revision% to %repo%
pause
exit /b 0
:failed
echo Update incomplete. Check permissions, local edits and origin. No force push was used.
pause
exit /b 1
