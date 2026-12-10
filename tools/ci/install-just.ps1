# Installs just on a runner of Windows: it fetches the zip of the release, holds it to its SHA-256,
# unpacks it with PowerShell and puts it on the path of the later steps of the job.
#
# The workflows install just through taiki-e/install-action on Linux and macOS. On Windows that
# action unpacks a zip with the unzip of Git for Windows, and the Windows images from 20261207.335.1
# on hold no unzip (actions/runner-images#15504). This script needs nothing from the image but
# PowerShell. A test of the scripts holds every `just@` of the workflows to the version named here.
#
# Run: pwsh tools/ci/install-just.ps1. Outside a runner it unpacks into the system's temporary
# folder and leaves the path as it is.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$version = '1.59.0'
# The SHA-256 of just-<version>-x86_64-pc-windows-msvc.zip, as the release of just lists it.
$sha256 = '9c5463e2d0974e31bee71346aa5cbf19167de1585a4abc1bae7b3b04604ea9c0'

if ($env:RUNNER_ARCH -and $env:RUNNER_ARCH -ne 'X64') {
  throw "this script names the zip of just for X64, and the runner is $env:RUNNER_ARCH"
}
$name = "just-$version-x86_64-pc-windows-msvc.zip"
$temp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [System.IO.Path]::GetTempPath() }
$zip = Join-Path $temp $name
$folder = Join-Path $temp "just-$version"

Invoke-WebRequest -Uri "https://github.com/casey/just/releases/download/$version/$name" -OutFile $zip -MaximumRetryCount 3 -RetryIntervalSec 5
$found = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
if ($found -ne $sha256) {
  throw "$name has the SHA-256 $found, where this script names $sha256"
}
Expand-Archive -LiteralPath $zip -DestinationPath $folder -Force
$just = Join-Path $folder 'just.exe'
$said = & $just --version
if ($said -ne "just $version") {
  throw "$just says '$said', where this script installs just $version"
}
if ($env:GITHUB_PATH) {
  Add-Content -LiteralPath $env:GITHUB_PATH -Value $folder
}
Write-Output "$said installed at $just"
