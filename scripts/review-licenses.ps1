# Produce a local review inventory without modifying dependencies or downloading anything.
param([switch]$Linux)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $triple = if ($Linux) { 'x86_64-unknown-linux-gnu' } else { 'x86_64-pc-windows-gnu' }
    $raw = cargo metadata --format-version 1 --locked --offline --filter-platform $triple
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed. Restore dependencies and retry.' }
    $metadata = ($raw -join [Environment]::NewLine) | ConvertFrom-Json
    $resolved = @($metadata.resolve.nodes | ForEach-Object { $_.id })
    $inventory = foreach ($package in $metadata.packages) {
        if ($package.id -notin $resolved -or $package.id -eq $metadata.resolve.root) { continue }
        $folder = Split-Path -Parent $package.manifest_path
        $notices = @(Get-ChildItem -LiteralPath $folder -File -Recurse | Where-Object {
            $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|UNLICENSE|OFL|UFL)' -or
                $_.Name -match 'license\.txt$' -or
                ($package.name -eq 'epaint_default_fonts' -and $_.Extension -eq '.txt')
        } | ForEach-Object { $_.FullName.Substring($folder.Length + 1) } | Sort-Object)
        [PSCustomObject]@{
            Package = $package.name
            Version = $package.version
            License = $package.license
            LicenseFile = $package.license_file
            NoticeCandidates = $notices -join ' | '
            Source = $package.repository
        }
    }
    $out = Join-Path $PSScriptRoot '..\target'
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    $name = if ($Linux) { 'linux-license-review.csv' } else { 'windows-license-review.csv' }
    $path = Join-Path $out $name
    $csvOptions = @{}
    if ($PSVersionTable.PSVersion.Major -lt 6) { $csvOptions.NoTypeInformation = $true }
    $inventory | Sort-Object Package, Version | Export-Csv -LiteralPath $path -Encoding UTF8 @csvOptions
    Write-Output "Reviewed metadata for $($inventory.Count) resolved dependencies on $triple."
    Write-Output "Inventory saved to $path"
    $inventory | Where-Object { !$_.License -or !$_.NoticeCandidates } |
        Format-Table Package,Version,License,LicenseFile
} finally {
    Pop-Location
}
