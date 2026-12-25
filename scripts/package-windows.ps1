# Preserve earlier builds. Each package lives in a separate folder.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) {throw 'Could not read the Cargo package version.'}
    $version = ($metadata.packages | Where-Object name -eq 'music-project').version
    $revision = git rev-parse --short=10 HEAD
    if ($LASTEXITCODE) {throw 'Run this script from a Git checkout.'}
    $dirty = git status --porcelain
    if ($LASTEXITCODE) {throw 'Could not inspect local changes.'}
    $label = "Music-Project-$version-$revision"
    if ($dirty) { $label += '-local' }
    $folder = "target/$label"
    $number = 1
    while (Test-Path -LiteralPath $folder) {
        $number++
        $folder = "target/$label-$number"
    }
    cargo build --release --locked
    if ($LASTEXITCODE) {throw 'Release build failed.'}
    $binary = Join-Path $metadata.target_directory 'release/music-project.exe'
    $reported = & $binary --version | Out-String
    if ($LASTEXITCODE -or !$reported.Contains($version) -or !$reported.Contains($revision)) {
        throw 'Executable version and checkout do not match.'
    }
    New-Item -ItemType Directory -Path $folder | Out-Null
    $app = Join-Path $folder 'Music-Project.exe'
    Copy-Item -LiteralPath $binary -Destination $app
    Copy-Item -LiteralPath @('README.md','GUIDE.md','ROADMAP.md','LICENSE-REVIEW.md','CHANGELOG.md') -Destination $folder
    .\scripts\build-guide.ps1 -OutputDirectory $folder
    $hash = (Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
    @($label, "SHA256 $hash") | Set-Content -LiteralPath "$folder/Build.txt" -Encoding utf8
    if ($env:GITHUB_OUTPUT) {
        "folder=$folder" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
        "label=$label-Windows-x64" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
    }
    Write-Output "Windows package ready in $folder"
} finally {
    Pop-Location
}
