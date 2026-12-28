$ErrorActionPreference = "Stop"
Push-Location (Join-Path $PSScriptRoot "..")
try {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
    cargo build --locked --release --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed." }
    $stage = Join-Path $target "Nihime"
    New-Item -ItemType Directory -Force -Path $stage,"dist" | Out-Null
    Copy-Item (Join-Path $target "release\nihime.exe") (Join-Path $stage "Nihime.exe")
    Copy-Item "packaging\windows\FileTypes.ps1","LICENSE","assets\*OFL.txt" -Destination $stage
    $hostTriple = (rustc -vV | Select-String '^host: ').Line.Substring(6)
    python scripts/notices.py $hostTriple | Set-Content -Encoding utf8 (Join-Path $stage "THIRD_PARTY_NOTICES.txt")
    if ($LASTEXITCODE -ne 0) { throw "License collection failed." }
    $archive = "dist\Nihime-Windows-$env:PROCESSOR_ARCHITECTURE.zip"
    $files = @("Nihime.exe","FileTypes.ps1","LICENSE","THIRD_PARTY_NOTICES.txt") + @(Get-ChildItem "assets\*OFL.txt" -Name)
    $paths = $files | ForEach-Object { Join-Path $stage $_ }
    Compress-Archive -LiteralPath $paths -DestinationPath $archive -Force
} finally {
    Pop-Location
}
