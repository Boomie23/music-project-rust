# Produce offline, printable Windows help from the same text as the F1 window.
param([string]$OutputDirectory = 'target')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$destination = Join-Path $root $OutputDirectory
if (!(Test-Path -LiteralPath $destination -PathType Container)) {
    New-Item -ItemType Directory -Path $destination | Out-Null
}
function ConvertTo-GuideText([string]$Value) {
    $Value.Replace('&','&amp;').Replace('<','&lt;').Replace('>','&gt;').Replace('"','&quot;')
}
$sections = [ordered]@{}
foreach ($line in Get-Content -LiteralPath (Join-Path $root 'GUIDE.md') -Encoding utf8) {
    if ($line -match '^## (.+)$') {
        $title = $Matches[1]
        $slug = $title.ToLowerInvariant() -replace '[^a-z0-9]+','-'
        $sections[$slug] = @{ Title = (ConvertTo-GuideText $title); Items = @() }
    } elseif ($line -match '^\*\*(.+?)\*\* (.+)$') {
        $name = ConvertTo-GuideText $Matches[1]
        $body = ConvertTo-GuideText $Matches[2]
        $sections[$slug].Items += "<div><dt>$name</dt><dd>$body</dd></div>"
    } elseif ($line -and !$line.StartsWith('# ')) {
        throw "Unexpected guide format in $line"
    }
}
if (!$sections['shortcuts'].Items.Count) { throw 'Missing shortcut list' }
$style = @'
* { box-sizing:border-box }
body { margin:0; color:#192638; background:#f7f7f4; font:16px/1.5 "Segoe UI",sans-serif }
header { background:#151d29; color:#fff; border-top:5px solid #ffa263 }
header div,main { max-width:1100px; margin:auto; padding:24px 32px }
header strong { color:#ffb37c; font-size:14px; letter-spacing:2px }
h1 { margin:6px 0 0; font-size:32px; line-height:1.15 }
h2 { margin:0 0 16px; font-size:25px; letter-spacing:-.4px }
main { display:grid; grid-template-columns:210px minmax(0,1fr); gap:32px }
nav { align-self:start; position:sticky; top:20px }
a { color:#224e70; text-underline-offset:3px }
nav a { display:block; margin-bottom:11px; font-weight:600 }
nav .card { margin-top:24px; border-top:1px solid #cdd4db; padding-top:16px }
section { scroll-margin-top:16px; background:white; padding:24px; margin-bottom:20px; border-radius:12px; border:1px solid #dfe3e7 }
section:target { border-color:#cd7237 }
dl { margin:0 }
dl div { margin:0; padding:12px 0; display:grid; grid-template-columns:30% 1fr; gap:18px; border-top:1px solid #e4e6ea; break-inside:avoid }
dt { font-weight:650; color:#904117 }
dd { margin:0 }
.single main { display:block; max-width:900px }
.single nav { position:static; display:flex; gap:20px; align-items:baseline; margin-bottom:12px }
.single h2 { display:none }
.single dt { font:600 15px/1.5 Consolas,monospace }
@media screen and (max-width:740px) {
 main,dl div { display:block }
 nav { position:static; margin-bottom:18px }
 nav a { display:inline-block; margin-right:12px }
 header div,main { padding:18px }
 section { padding:16px }
}
@page { margin:13mm }
@media print {
 body, .single dt { background:white; color:#111; font-size:10pt; line-height:1.26 }
 header { background:white; color:#111; border-top:0; border-bottom:2px solid #384657; padding-bottom:7pt; margin-bottom:9pt }
 header strong { font-size:9pt; color:#904117 }
 h1 { font-size:19pt }
 h2 { font-size:15pt; margin-bottom:8pt }
 header div,main,.single main,section { padding:0; margin:0; border:0; display:block; max-width:none }
 nav,.single nav {display:none}
 section { break-before:page }
 section:first-child { break-before:auto }
 dl div { padding:5pt 0; grid-template-columns:33% 1fr; gap:10pt }
}
'@
foreach ($mode in 'guide','shortcuts') {
    $class = 'full'
    $file = 'User-Guide.html'
    $heading = 'Windows user guide'
    $links = @()
    $pages = @()
    foreach ($id in $sections.Keys) {
        if ($mode -eq 'shortcuts' -and $id -ne 'shortcuts') { continue }
        $title = $sections[$id].Title
        $links += "<a href='#$id'>$title</a>"
        $items = $sections[$id].Items -join "`n"
        $pages += "<section id='$id'><h2>$title</h2><dl>$items</dl></section>"
    }
    if ($mode -eq 'shortcuts') {
        $class = 'single'
        $file = 'Shortcuts.html'
        $heading = 'Keyboard shortcuts'
        $links = @("<a href='User-Guide.html'>Full guide</a>",'<span>Use Ctrl+P in your browser to print this page.</span>')
    } else {
        $links += "<a class='card' href='Shortcuts.html'>Printable shortcuts</a>"
    }
    $html = @"
<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>$heading · Music Project</title><style>$style</style></head>
<body class="$class"><header><div><strong>MUSIC PROJECT</strong><h1>$heading</h1></div></header>
<main><nav aria-label="Guide links">$($links -join "`n")</nav><article>$($pages -join "`n")</article></main>
</body></html>
"@
    Set-Content -LiteralPath (Join-Path $destination $file) -Value $html -Encoding utf8
    Write-Output "Wrote $file"
}
