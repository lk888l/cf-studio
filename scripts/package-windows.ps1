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
            $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            "$hash  $($file.Directory.Name)/$($file.Name)"
        }
    }
    [System.IO.File]::WriteAllLines($checksumFile, [string[]]$checksums)
    Write-Output "Windows installers and SHA256SUMS are ready in $bundleDir."
} finally {
    Pop-Location
}
