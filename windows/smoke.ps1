#requires -Version 7
# Run the same Rust tests against an isolated copy of the portable ZIP.
[CmdletBinding()]
param(
    [string]$Bundle,
    [string]$Tests = (Join-Path $PSScriptRoot 'drift-tests.exe')
)
$ErrorActionPreference = 'Stop'
if (!$Bundle) {
    $archives = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'Drift-*-windows-x64.zip' -File)
    if ($archives.Count -ne 1) { throw 'Specify one portable ZIP with -Bundle.' }
    $Bundle = $archives[0].FullName
}
$archive = (Resolve-Path -LiteralPath $Bundle).Path
$runner = (Resolve-Path -LiteralPath $Tests).Path
$sums = Join-Path $PSScriptRoot 'SHA256SUMS'
if (Test-Path -LiteralPath $sums) {
    $manifest = Get-Content -LiteralPath $sums
    foreach ($file in @($archive, $runner)) {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
        if ($manifest -notcontains "$hash  $([IO.Path]::GetFileName($file))") {
            throw "Checksum mismatch for $file"
        }
    }
}
$root = Join-Path ([IO.Path]::GetTempPath()) ("Drift preview " + [guid]::NewGuid())
try {
    Expand-Archive -LiteralPath $archive -DestinationPath $root
    $start = [Diagnostics.ProcessStartInfo]::new($runner)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $root
    foreach ($key in @($start.Environment.Keys)) {
        if ($key -like 'GIT_*' -or $key -like 'DRIFT_*') {
            [void]$start.Environment.Remove($key)
        }
    }
    $start.Environment['DRIFT_TEST_BUNDLE'] = Join-Path $root 'Drift'
    $start.Environment['GIT_CONFIG_NOSYSTEM'] = '1'
    $start.Environment['GIT_CONFIG_GLOBAL'] = Join-Path $root 'empty.gitconfig'
    $start.Environment['LOCALAPPDATA'] = Join-Path $root 'state'
    [void][IO.Directory]::CreateDirectory($start.Environment['LOCALAPPDATA'])
    $start.Arguments = '--test-threads=1 --nocapture --include-ignored'
    $process = [Diagnostics.Process]::Start($start)
    try {
        if (!$process.WaitForExit(480000)) {
            $process.Kill($true)
            $process.WaitForExit()
            throw 'Windows tests timed out.'
        }
        if ($process.ExitCode -ne 0) { throw "Windows tests failed with exit code $($process.ExitCode)" }
    } finally {
        $process.Dispose()
    }
} finally {
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
