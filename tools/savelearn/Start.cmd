@echo off
setlocal
cd /d "%~dp0"
set "CSC=%SystemRoot%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" (
 echo Windows .NET Framework 4.x compiler not found. See README.txt
 pause
 exit /b 1
)
"%CSC%" /nologo /target:winexe /platform:x64 /codepage:65001 /optimize+ /out:SaveLearn.exe /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /r:System.Core.dll /r:System.IO.Compression.dll SaveLearn.cs
if errorlevel 1 (
 echo Could not compile. Extract the entire ZIP to a writable folder first.
 pause
 exit /b 1
)
start "" "%~dp0SaveLearn.exe"
