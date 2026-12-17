@echo off
setlocal
cd /d "%~dp0"
set "repo=https://github.com/hospital-better/dicomcraft-foot.git"
set "revision=7b4f8d78b0ad5e742d620e84dc9806c93ef87ac6"
if not exist "dicomcraft-foot.bundle" goto failed
if not exist ".git\HEAD" git init
if errorlevel 1 goto failed
git remote get-url origin >nul 2>&1
if errorlevel 1 git remote add origin "%repo%"
if errorlevel 1 goto failed
for /f "delims=" %%A in ('git remote get-url --push origin') do if /I not "%%A"=="%repo%" goto failed
git rev-parse --verify HEAD >nul 2>&1
if not errorlevel 1 goto existing
if exist ".git\index" goto failed
git fetch ".\dicomcraft-foot.bundle" refs/heads/main
if errorlevel 1 goto failed
git cat-file -e "%revision%^{commit}"
if errorlevel 1 goto failed
git branch main "%revision%"
if errorlevel 1 goto failed
git symbolic-ref HEAD refs/heads/main
if errorlevel 1 goto failed
git read-tree main
if errorlevel 1 goto failed
:existing
for /f %%A in ('git rev-parse refs/heads/main') do if not "%%A"=="%revision%" goto failed
git push -u origin main
if errorlevel 1 goto failed
echo Uploaded to %repo%
pause
exit /b 0
:failed
echo Upload incomplete. Check GitHub access and repository status. No force push was used.
pause
exit /b 1
