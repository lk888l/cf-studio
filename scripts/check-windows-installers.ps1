# Read and extract the installer payloads without executing either installer.
$ErrorActionPreference = 'Stop'
$bundleDir = Join-Path $PSScriptRoot '..\src-tauri\target\x86_64-pc-windows-msvc\release\bundle'
$msi = Get-Item (Join-Path $bundleDir 'msi/*.msi')
$nsis = Get-Item (Join-Path $bundleDir 'nsis/*-setup.exe')
$appName = 'wl1-studio.exe'

# The MSI cabinet stores files by their File table key, not their installed name.
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($msi.FullName, 0)
if ($database.SummaryInformation(0).Property(7) -notmatch '^x64;') { throw 'Expected an x64 MSI.' }
$view = $database.OpenView('SELECT File, FileName FROM File')
$view.Execute()
$msiFileId = $null
while ($record = $view.Fetch()) {
    if (($record.StringData(2) -split '\|')[-1] -eq $appName) {
        $msiFileId = $record.StringData(1)
        break
    }
}
if (!$msiFileId) { throw "Missing $appName in the MSI File table." }

$scratch = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
try {
    foreach ($package in @(@($msi, $msiFileId), @($nsis, $appName))) {
        $archive, $entry = $package
        & 7z.exe e -y "-o$($scratch.FullName)" -r $archive.FullName $entry
        if ($LASTEXITCODE -ne 0) { throw "Could not extract $entry from $($archive.Name)." }
        $extracted = Join-Path $scratch.FullName $entry
        $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($extracted))
        try {
            # DOS header e_lfanew points to the PE signature and COFF machine type.
            $reader.BaseStream.Position = 0x3c
            $reader.BaseStream.Position = $reader.ReadInt32()
            if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
                throw "Expected an x64 PE executable inside $($archive.Name)."
            }
        } finally {
            $reader.Dispose()
        }
        Remove-Item -LiteralPath $extracted
        Write-Output "Verified $appName (x64) inside $($archive.Name)."
    }
} finally {
    Get-ChildItem -LiteralPath $scratch.FullName -File | ForEach-Object { Remove-Item -LiteralPath $_.FullName }
    $scratch.Delete()
}
