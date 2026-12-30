<#
Builds the release into dist: hyalo.exe, which is everything in one file. In dist\extras: hyaloctl.exe on its own, a zip
that works without installing, and SHA256SUMS.txt.

    powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $env:HYALO_TEST_SERVER = $null
    cargo build --release --locked -p smooth-ctl
    if ($LASTEXITCODE) { throw 'hyaloctl did not build' }
    $env:HYALO_CTL = Join-Path $root 'target\release\hyaloctl.exe'
    cargo build --release --locked -p smooth-shell
    if ($LASTEXITCODE) { throw 'hyalo did not build' }

    $dist = New-Item -ItemType Directory -Force dist
    $extras = New-Item -ItemType Directory -Force dist\extras
    $zip = "hyalo-$version-portable.zip"
    Get-ChildItem $dist, $extras -File | Where-Object { $_.Name -match '^(hyalo(ctl)?\.exe|hyalo-.+-portable\.zip|SHA256SUMS\.txt)$' } | Remove-Item
    Copy-Item target\release\hyalo.exe $dist
    Copy-Item target\release\hyaloctl.exe $extras
    Compress-Archive -Path dist\hyalo.exe, dist\extras\hyaloctl.exe, LICENSE, CREDITS.md, crates\compose\fonts\OFL-Michroma.txt -DestinationPath (Join-Path $extras $zip)
    $sums = foreach ($f in 'dist\hyalo.exe', 'dist\extras\hyaloctl.exe', "dist\extras\$zip") { '{0}  {1}' -f (Get-FileHash $f -Algorithm SHA256).Hash.ToLower(), (Split-Path $f -Leaf) }
    [IO.File]::WriteAllText((Join-Path $extras 'SHA256SUMS.txt'), ($sums -join "`n") + "`n")
    Get-ChildItem $dist, $extras -File | Select-Object Name, Length
    $sums
} finally {
    $env:HYALO_CTL = $null
    Pop-Location
}
