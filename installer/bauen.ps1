# Baut target\installer\Syntax-Setup.exe. Braucht Inno Setup 6: winget install JRSoftware.InnoSetup
$ErrorActionPreference = 'Stop'
$wurzel = Split-Path $PSScriptRoot
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 fehlt: winget install JRSoftware.InnoSetup' }

# Eigener Zielordner: diese Flags sollen den normalen Build nicht jedes Mal neu bauen lassen.
# --remap-path-prefix: sonst stehen Pfade mit dem Windows-Benutzernamen in der .exe
$env:CARGO_TARGET_DIR = "$wurzel\target\installer"
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$wurzel=syntax", "--remap-path-prefix=$env:USERPROFILE=~", '-Clink-arg=/PDBALTPATH:%_PDB%') -join [char]0x1f
try {
    cargo build --release --manifest-path "$wurzel\Cargo.toml"
    if ($LASTEXITCODE) { throw 'cargo build ist gescheitert' }
} finally {
    Remove-Item Env:CARGO_TARGET_DIR, Env:CARGO_ENCODED_RUSTFLAGS
}
foreach ($exe in 'syntax.exe', 'syntax-check.exe') {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$wurzel\target\installer\release\$exe"))
    if ($text -match "Users[\\/]+$([regex]::Escape($env:USERNAME))") { throw "$exe enthält noch einen Pfad mit deinem Benutzernamen" }
}
& $iscc /Qp "$PSScriptRoot\syntax.iss"
if ($LASTEXITCODE) { throw 'Inno Setup ist gescheitert' }

# Danach fragt der Updater: gehört zusammen mit dem Installer auf die Website
$setup = "$wurzel\target\installer\Syntax-Setup.exe"
$version = [regex]::Match((Get-Content "$wurzel\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$sha = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$wurzel\target\installer\version.json", "{`"version`":`"$version`",`"sha256`":`"$sha`"}`n")
"Fertig: $setup ($version)"
