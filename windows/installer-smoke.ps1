#requires -Version 7
# Exercise a real install and removal on a disposable Windows test account.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Bundle,
    [Parameter(Mandatory)][string]$Setup
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'The installer test requires Windows.' }
$root = Join-Path $env:LOCALAPPDATA 'Programs\Drift Preview'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Drift Preview.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DriftPreview'
$uninstaller = Join-Path $root 'Uninstall.exe'
foreach ($entry in @($root, $link, $key)) {
    if (Test-Path -LiteralPath $entry) { throw "Existing installation. Use a clean test account. Found $entry" }
}
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Bundle).Path)
try {
    $install = Start-Process -FilePath $Setup -ArgumentList '/S' -PassThru -Wait
    if ($install.ExitCode -ne 0) { throw "Installer failed with exit code $($install.ExitCode)" }
    if (!(Test-Path -LiteralPath $link) -or (Get-ItemProperty -LiteralPath $key).InstallLocation -ne $root) {
        throw 'Installation did not create the expected shortcut and removal entry.'
    }
    foreach ($file in $zip.Entries) {
        if (!$file.FullName.StartsWith('Drift/')) { throw 'Unexpected archive layout.' }
        $target = Join-Path $root $file.FullName.Substring(6)
        $stream = $file.Open()
        try {
            $expected = (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash
            if ((Get-FileHash -Algorithm SHA256 -LiteralPath $target).Hash -ne $expected) {
                throw "The installer and portable ZIP differ at $target"
            }
        } finally { $stream.Dispose() }
    }
    $again = Start-Process -FilePath $Setup -ArgumentList '/S' -PassThru -Wait
    if (!$again.ExitCode) { throw 'Repeat installation should refuse to overwrite the existing folder.' }
    $extra = Join-Path $root "packs\$([guid]::NewGuid()).txt"
    [IO.File]::WriteAllText($extra, 'keep')
    $remove = Start-Process -FilePath $uninstaller -ArgumentList '/S' -PassThru -Wait
    if ($remove.ExitCode -ne 0) { throw "Uninstall failed with exit code $($remove.ExitCode)" }
    foreach ($entry in @($link, $key, $uninstaller, (Join-Path $root 'drift.exe'))) {
        if (Test-Path -LiteralPath $entry) { throw "Uninstall left $entry behind." }
    }
    if ([IO.File]::ReadAllText($extra) -ne 'keep') { throw 'Uninstall changed a user file.' }
    [IO.File]::Delete($extra)
    [IO.Directory]::Delete((Join-Path $root 'packs'))
    [IO.Directory]::Delete($root)
} finally { $zip.Dispose() }
