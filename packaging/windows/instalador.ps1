# Builds dist\NexRGB-<version>-windows-x64.exe. Needs Rust, the Visual Studio Build Tools (C++)
# and Inno Setup 6.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-Location (Join-Path $PSScriptRoot '..\..')

function Run([string]$exe) {
    & $exe @args
    if ($LASTEXITCODE -ne 0) { throw "$exe terminou com o código $LASTEXITCODE" }
}

$v = @{}
Get-Content packaging\versoes.env | Where-Object { $_ -match '^(\w+)=(.+)$' } | ForEach-Object { $v[$Matches[1]] = $Matches[2] }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

# Official OpenRGB, verified by its SHA-256.
New-Item -ItemType Directory -Force target\baixados, dist | Out-Null
$zip = "target\baixados\$($v.OPENRGB_WINDOWS)"
if (-not (Test-Path $zip)) {
    Run curl.exe -fsSL --retry 3 "$($v.OPENRGB_URL)/$($v.OPENRGB_WINDOWS)" -o $zip
}
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $v.OPENRGB_WINDOWS_SHA256) {
    Remove-Item $zip
    throw "SHA-256 não confere: $($v.OPENRGB_WINDOWS)"
}

# NexRGB.exe without depending on the Visual C++ runtime.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
Run cargo build --release --locked --target x86_64-pc-windows-msvc

$work = 'target\windows'
$stage = "$work\NexRGB"
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force $stage, "$stage\licencas" | Out-Null
Copy-Item target\x86_64-pc-windows-msvc\release\nexrgb.exe "$stage\NexRGB.exe"
Copy-Item packaging\nexrgb.ico $stage
Copy-Item packaging\licencas\* "$stage\licencas"
Expand-Archive $zip "$work\zip"
Move-Item "$work\zip\OpenRGB Windows 64-bit" "$stage\OpenRGB"

# OpenRGB needs the Visual C++ runtime, which the official zip does not include and many PCs do not have.
$needed = 'msvcp140.dll', 'msvcp140_1.dll', 'msvcp140_2.dll', 'msvcp140_codecvt_ids.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$crt = & $vswhere -all -products * -property installationPath |
    ForEach-Object { Get-ChildItem "$_\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue } |
    Where-Object { $d = $_.FullName; -not ($needed | Where-Object { -not (Test-Path "$d\$_") }) } |
    Sort-Object { [version](Get-Item "$($_.FullName)\vcruntime140.dll").VersionInfo.FileVersionRaw } |
    Select-Object -Last 1
if (-not $crt) { throw 'Não encontrei o runtime do Visual C++ nas Ferramentas de Build.' }
$needed | ForEach-Object { Copy-Item "$($crt.FullName)\$_" "$stage\OpenRGB" }

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) { $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
if (-not (Test-Path $iscc)) { throw 'Instale o Inno Setup 6: https://jrsoftware.org/isdl.php' }
Run $iscc /Qp "/DVersao=$version" "/DOrigem=$((Resolve-Path $stage).Path)" packaging\windows\nexrgb.iss
Write-Host "Pronto: dist\NexRGB-$version-windows-x64.exe"
