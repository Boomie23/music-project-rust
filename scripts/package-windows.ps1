# Preserve earlier builds. Each package lives in a separate folder.
param([switch]$Archive, [switch]$NoLaunch)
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
    while ((Test-Path -LiteralPath $folder) -or
           ($Archive -and ((Test-Path -LiteralPath @(
               "$folder-Windows-x64.zip", "$folder-Windows-x64.zip.sha256",
               "$folder-check", "$folder-reference.wav"
           )) -contains $true))) {
        $number++
        $folder = "target/$label-$number"
    }
    cargo build --release --locked
    if ($LASTEXITCODE) {throw 'Release build failed.'}
    $binary = Join-Path $metadata.target_directory 'release/music-project.exe'
    if (!$NoLaunch) {
        $reported = & $binary --version | Out-String
        if ($LASTEXITCODE -or !$reported.Contains($version) -or !$reported.Contains($revision)) {
            throw 'Executable version and checkout do not match.'
        }
    }
    New-Item -ItemType Directory -Path $folder | Out-Null
    $app = Join-Path $folder 'Music-Project.exe'
    Copy-Item -LiteralPath $binary -Destination $app
    Copy-Item -LiteralPath @('README.md','GUIDE.md','ROADMAP.md','LICENSE-REVIEW.md','CHANGELOG.md') -Destination $folder
    .\scripts\build-guide.ps1 -OutputDirectory $folder
    $hash = (Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
    @($label, "SHA256 $hash") | Set-Content -LiteralPath "$folder/Build.txt" -Encoding utf8
    if ($NoLaunch) {
        .\scripts\test-package.ps1 -Folder $folder -NoLaunch
    }
    if ($Archive) {
        $checks = @{ NoLaunch = $NoLaunch }
        if (!$NoLaunch) {
            $reference = "$folder-reference.wav"
            & $binary --render-demo $reference
            if ($LASTEXITCODE) {throw 'Could not render the Windows reference.'}
            $checks.Reference = $reference
            .\scripts\test-package.ps1 -Folder $folder @checks
        }
        $expected = 'Build.txt','CHANGELOG.md','GUIDE.md','LICENSE-REVIEW.md','Music-Project.exe','README.md','ROADMAP.md','Shortcuts.html','User-Guide.html'
        if (Compare-Object $expected (Get-ChildItem -LiteralPath $folder -Force).Name) {
            throw 'Unexpected Windows package contents.'
        }
        $zip = "$folder-Windows-x64.zip"
        $check = "$folder-check"
        Compress-Archive -LiteralPath $folder -DestinationPath $zip -CompressionLevel Optimal
        Expand-Archive -LiteralPath $zip -DestinationPath $check
        $extracted = Join-Path $check (Split-Path -Leaf $folder)
        if (Compare-Object $expected (Get-ChildItem -LiteralPath $extracted -Force).Name) {
            throw 'The extracted ZIP does not match the Windows package.'
        }
        foreach ($file in $expected) {
            $source = (Get-FileHash -LiteralPath (Join-Path $folder $file)).Hash
            $copy = (Get-FileHash -LiteralPath (Join-Path $extracted $file)).Hash
            if ($source -ne $copy) { throw "The ZIP changed $file." }
        }
        .\scripts\test-package.ps1 -Folder $extracted @checks
        $digest = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $(Split-Path -Leaf $zip)" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
        Write-Output "Verified Windows ZIP and SHA256 in $zip and $zip.sha256"
    }
    if ($env:GITHUB_OUTPUT) {
        "folder=$folder" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
        "label=$label-Windows-x64" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
    }
    Write-Output "Windows package ready in $folder"
} finally {
    Pop-Location
}
