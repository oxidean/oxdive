# Oxkite installer — fetches the release zip and installs the binary.
#   irm https://github.com/oxidean/oxkite/releases/latest/download/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$repo = 'oxidean/oxkite'
$ver = $env:OXKITE_VERSION
$target = 'x86_64-pc-windows-msvc'

# Assets are versioned — resolve the latest tag to build a real URL.
if (-not $ver) {
  $rel = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
  $ver = $rel.tag_name -replace '^v',''
}
$url = "https://github.com/$repo/releases/download/v$ver/oxkite-$ver-$target.zip"

$tmp = New-Item -ItemType Directory -Force -Path (Join-Path $env:TEMP "oxkite-install")
$zip = Join-Path $tmp 'oxkite.zip'
Write-Host "downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip
Expand-Archive -Path $zip -DestinationPath $tmp -Force

$prefix = if ($env:OXKITE_PREFIX) { $env:OXKITE_PREFIX } else { Join-Path $env:LOCALAPPDATA 'Programs\oxkite' }
New-Item -ItemType Directory -Force -Path $prefix | Out-Null
Copy-Item (Join-Path $tmp 'oxkite.exe') (Join-Path $prefix 'oxkite.exe') -Force

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($userPath -notlike "*$prefix*") {
  [Environment]::SetEnvironmentVariable('Path', "$userPath;$prefix", 'User')
  Write-Host "added $prefix to user PATH (restart your terminal)"
}
Write-Host "installed $prefix\oxkite.exe — run 'oxkite doctor' to check permissions"
