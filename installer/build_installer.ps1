$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    # Ensure fxc.exe & rc.exe are on PATH if Windows SDK is installed on D: or C:
    $sdkCandidates = @(
        "D:\Windows Kits\10\bin\10.0.26100.0\x64",
        "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64"
    )
    foreach ($sdk in $sdkCandidates) {
        if ((Test-Path (Join-Path $sdk "fxc.exe")) -and ($env:PATH -notlike "*$sdk*")) {
            $env:PATH = "$sdk;" + $env:PATH
        }
    }

    Write-Host "==> Building Release binary (scribolt.exe)..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $isccCandidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    )
    $iscc = $isccCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $iscc) {
        $cmd = Get-Command iscc -ErrorAction SilentlyContinue
        if ($cmd) { $iscc = $cmd.Source }
    }
    if (-not $iscc) {
        throw "Inno Setup 6 (ISCC.exe) not found. Install via: winget install -e --id JRSoftware.InnoSetup"
    }

    Write-Host "==> Compiling Inno Setup installer..." -ForegroundColor Cyan
    & $iscc (Join-Path $PSScriptRoot "scribolt.iss")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "==> Done! Output in dist\:" -ForegroundColor Green
    Get-ChildItem (Join-Path $repoRoot "dist") | Format-Table Name, Length, LastWriteTime -AutoSize
} finally {
    Pop-Location
}
