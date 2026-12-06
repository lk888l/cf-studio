$ErrorActionPreference = 'Stop'
$projectRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$target = 'x86_64-pc-windows-msvc'
$env:CARGO_TARGET_DIR = Join-Path $projectRoot 'src-tauri\target'
$bundleDir = Join-Path $env:CARGO_TARGET_DIR "$target\release\bundle"
$checksumFile = Join-Path $bundleDir 'SHA256SUMS'
$installers = @('msi/*.msi', 'nsis/*-setup.exe')

Push-Location -LiteralPath $projectRoot
try {
    # A previous local build may have used a different product version.
    foreach ($pattern in $installers) {
        Get-ChildItem -Path (Join-Path $bundleDir $pattern) -File -ErrorAction SilentlyContinue |
            ForEach-Object { Remove-Item -LiteralPath $_.FullName }
    }
    if (Test-Path -LiteralPath $checksumFile) { Remove-Item -LiteralPath $checksumFile }

    npm.cmd run tauri -- build --ci --no-sign --target $target --bundles msi,nsis -- --locked
    if ($LASTEXITCODE -ne 0) { throw "Tauri build failed with exit code $LASTEXITCODE." }

    $checksums = foreach ($pattern in $installers) {
        $files = @(Get-ChildItem -Path (Join-Path $bundleDir $pattern) -File)
        if ($files.Count -eq 0) { throw "Missing Windows installer matching $pattern." }
        foreach ($file in $files) {
            if ($file.Length -eq 0) { throw "Empty Windows installer: $($file.FullName)" }
            $sha256 = [Security.Cryptography.SHA256]::Create()
            $stream = $file.OpenRead()
            try {
                $hash = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
            } finally {
                $stream.Dispose()
                $sha256.Dispose()
            }
            "$hash  $($file.Directory.Name)/$($file.Name)"
        }
    }
    # GNU sha256sum treats carriage returns as part of the filename.
    [System.IO.File]::WriteAllText($checksumFile, ($checksums -join "`n") + "`n")
    Write-Output "Windows installers and SHA256SUMS are ready in $bundleDir."
} finally {
    Pop-Location
}
