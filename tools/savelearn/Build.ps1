param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$tool = Join-Path $Destination 'SaveLearn.exe'
$src = Join-Path $PSScriptRoot 'SaveLearn.cs'
& $csc /nologo /target:winexe /platform:x64 /codepage:65001 /optimize+ "/out:$tool" /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /r:System.Core.dll /r:System.IO.Compression.dll $src
if ($LASTEXITCODE -ne 0) { throw 'SaveLearn compilation failed' }
$check = Start-Process -FilePath $tool -ArgumentList '--self-test' -PassThru
if (-not $check.WaitForExit(60000)) {
    $check.Kill()
    throw 'SaveLearn self-test timeout'
}
if ($check.ExitCode -ne 0) { throw "SaveLearn test failed ($($check.ExitCode))" }
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $Destination 'SaveLearn.txt')
