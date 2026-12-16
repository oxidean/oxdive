# Oxdive installer — fetches the release zip and installs the binary.
#   irm https://github.com/oxidean/oxdive/releases/latest/download/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$repo = 'oxidean/oxdive'
$ver = $env:OXDIVE_VERSION
$target = 'x86_64-pc-windows-msvc'

# Assets are versioned — resolve the latest tag to build a real URL.
if (-not $ver) {
  $rel = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
  $ver = $rel.tag_name -replace '^v',''
}
$url = "https://github.com/$repo/releases/download/v$ver/oxdive-$ver-$target.zip"

$tmp = New-Item -ItemType Directory -Force -Path (Join-Path $env:TEMP "oxdive-install")
$zip = Join-Path $tmp 'oxdive.zip'
Write-Host "downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip
Expand-Archive -Path $zip -DestinationPath $tmp -Force

$prefix = if ($env:OXDIVE_PREFIX) { $env:OXDIVE_PREFIX } else { Join-Path $env:LOCALAPPDATA 'Programs\oxdive' }
New-Item -ItemType Directory -Force -Path $prefix | Out-Null
Copy-Item (Join-Path $tmp 'oxdive.exe') (Join-Path $prefix 'oxdive.exe') -Force

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($userPath -notlike "*$prefix*") {
  [Environment]::SetEnvironmentVariable('Path', "$userPath;$prefix", 'User')
  Write-Host "added $prefix to user PATH (restart your terminal)"
}
Write-Host "installed $prefix\oxdive.exe — run 'oxdive doctor' to check permissions"
