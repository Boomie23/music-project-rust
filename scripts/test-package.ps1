# Run against a trusted local Windows package made with package-windows.ps1.
# An optional reference WAV checks the release and packaged renders byte for byte.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Folder,
    [string]$Reference,
    [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'
if ($NoLaunch -and $Reference) { throw 'A reference WAV requires a render. Omit -NoLaunch to compare audio.' }
$root = (Resolve-Path -LiteralPath $Folder).Path
$binary = Join-Path $root 'Music-Project.exe'
$info = Get-Content -LiteralPath (Join-Path $root 'Build.txt')
if ($info.Count -ne 2 -or $info[0] -notmatch '^Music-Project-(\d+\.\d+\.\d+)-([a-f0-9]{10})(?:-local)?$') {
    throw 'Missing package version or revision.'
}
$version = $Matches[1]
$revision = $Matches[2]
$hash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
if ($info[1] -ne "SHA256 $hash") { throw 'The packaged executable differs from Build.txt.' }
if ($NoLaunch) {
    # The Rust BUILD constant includes both fields as a single UTF-8 string.
    $image = [Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($binary))
    if (!$image.Contains("Music Project $version · $revision")) {
        throw 'The embedded version or revision does not match Build.txt.'
    }
} else {
    $reported = & $binary --version | Out-String
    if ($LASTEXITCODE -ne 0 -or !$reported.Contains($version) -or !$reported.Contains($revision)) {
        throw 'The packaged executable reported a different version or revision.'
    }
}
$unexpected = Get-ChildItem -LiteralPath $root -Recurse | Where-Object {
    $_.Extension -in '.vst3','.clap','.dll','.music','.sound','.rack','.chain','.flp'
}
if ($unexpected) { throw 'Unexpected plug-in, library, preset or project inside the portable build.' }
foreach ($file in 'User-Guide.html','Shortcuts.html') {
    $html = Get-Content -LiteralPath (Join-Path $root $file) -Raw -Encoding utf8
    if (!$html.Contains('Ctrl+D · Windows Rack') -or !$html.Contains('Rhythm fill')) {
        throw "Missing Rhythm fill shortcut in $file"
    }
    if (!$html.Contains('Alt+H · Windows Piano Roll') -or !$html.Contains('Humanize')) {
        throw "Missing Humanize shortcut in $file"
    }
    if (!$html.Contains('Alt+T · Windows Playlist') -or !$html.Contains('Alt-click the ruler')) {
        throw "Missing tempo and time signature shortcut in $file"
    }
    if (!$html.Contains('T · Windows tempo editor') -or !$html.Contains('Tap tempo')) {
        throw "Missing tap tempo help in $file"
    }
    if (!$html.Contains('Alt+M · Windows Playlist') -or !$html.Contains('Alt+right-click the ruler')) {
        throw "Missing Playlist section shortcut in $file"
    }
    if (!$html.Contains('Ctrl+click a section') -or !$html.Contains('Alt+Left / Right · Windows Playlist')) {
        throw "Missing Playlist section navigation in $file"
    }
    if (!$html.Contains('Page Up / Page Down · Windows Playlist') -or !$html.Contains('Page Up / Page Down · Windows pattern list')) {
        throw "Missing lane or pattern navigation in $file"
    }
    foreach ($key in 'Ctrl+H','Ctrl+F8','Shift+F8','Ctrl+Alt+S','Ctrl+Shift+O','Ctrl+Shift+N','Ctrl+Shift+L','Alt+R · Windows Piano Roll','F11','F2 / F3 / F4','Ctrl+U / Ctrl+G','Ctrl+K','Alt+A','Alt+C','Alt+G','Ctrl+R · Windows','Ctrl+Alt+R','Alt+Z','Ctrl+wheel / Shift+wheel') {
        if (!$html.Contains($key)) { throw "Shortcut $key missing from $file" }
    }
    if ($file -eq 'User-Guide.html') {
        if (!$html.Contains('Reuse a mixer chain') -or !$html.Contains('Save chain') -or !$html.Contains('.chain')) {
            throw 'Missing built-in mixer chain help.'
        }
        foreach ($effect in 'Soft clipper','Auto pan','Phaser') {
            if (!$html.Contains($effect)) { throw "Missing mixer effect help for $effect." }
        }
        foreach ($voice in 'Bright Piano','Harp','Vibraphone','Clarinet','Soft Brass','Reese Bass') {
            if (!$html.Contains($voice)) { throw "Missing instrument help for $voice." }
        }
        if (!$html.Contains('Copy stats')) { throw 'Missing Windows audio report help.' }
        if (!$html.Contains('Longest interval') -or !$html.Contains('Prior work')) {
            throw 'Missing Windows callback timing help.'
        }
        foreach ($topic in 'Automate wet','Copy chain','Save rack','Route typing keys','Single / Layer / Split','Review matching file','Pin folder','Paint notes · Windows','Fit to length','Reverse audio','Automation bars · Windows','808 Kit','808 Sub','808 Punch','808 Dirt','Finger Bass','Muted Guitar','Tine Piano','Pulse Lead','Slide to next') {
            if (!$html.Contains($topic)) { throw "Missing help for $topic." }
        }
    }
}

if ($NoLaunch) {
    Write-Output "Verified embedded build $version ($revision), help and SHA256. No executable launched or audio rendered."
    return
}

# Place each smoke render outside the package. Existing projects stay untouched.
$output = Join-Path $PSScriptRoot '../target'
New-Item -ItemType Directory -Path $output -Force | Out-Null
$wave = Join-Path $output ("package-check-" + [guid]::NewGuid().ToString('N') + '.wav')
& $binary --render-demo $wave 2>&1 | Out-String | Write-Verbose
if ($LASTEXITCODE -ne 0) { throw 'Packaged demo render failed.' }
[byte[]]$data = Get-Content -LiteralPath $wave -AsByteStream -Raw
# Check the renderer's canonical PCM header before reading the samples.
if ($data.Length -lt 48 -or [Text.Encoding]::ASCII.GetString($data,0,4) -ne 'RIFF' -or
    [Text.Encoding]::ASCII.GetString($data,8,8) -ne 'WAVEfmt ' -or
    [BitConverter]::ToInt32($data,16) -ne 16 -or [BitConverter]::ToInt16($data,20) -ne 1 -or
    [BitConverter]::ToInt16($data,22) -ne 2 -or [BitConverter]::ToInt32($data,24) -ne 48000 -or
    [BitConverter]::ToInt16($data,34) -ne 16 -or [Text.Encoding]::ASCII.GetString($data,36,4) -ne 'data' -or
    [BitConverter]::ToInt32($data,40) -ne ($data.Length - 44) -or ($data.Length-44)%4 -ne 0) {
    throw 'Expected a complete 48 kHz stereo 16-bit PCM WAV.'
}
$frames = ($data.Length-44)/4
if ($frames -ne 667826) { throw "Unexpected demo length of $frames frames." }
$left = 0
$right = 0
for ($n = 44; $n -lt $data.Length; $n += 4) {
    $left = [Math]::Max($left,[Math]::Abs([int][BitConverter]::ToInt16($data,$n)))
    $right = [Math]::Max($right,[Math]::Abs([int][BitConverter]::ToInt16($data,($n+2))))
}
if ($left -eq 0 -or $right -eq 0 -or [Math]::Max($left,$right) -ge 32767) {
    throw "Silent or clipped demo channel ($left, $right)."
}
if ($Reference -and (Get-FileHash -LiteralPath $Reference).Hash -ne (Get-FileHash -LiteralPath $wave).Hash) {
    throw 'Packaged demo differs from the reference WAV.'
}
Write-Output "Verified $version ($revision), help, SHA256 and stereo render. $frames frames at 48 kHz. Peaks $left / $right."
Write-Output "Test render saved to $wave"
