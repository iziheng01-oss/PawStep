$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$target = Join-Path $PWD 'target/replay'
$files = 'src/controller.rs','src/clips.rs','src/rig.rs','src/pose.rs'
New-Item -ItemType Directory -Force "$target/base","$target/head" | Out-Null
git archive --format=zip --output="$target/base.zip" v0.4.1 -- $files
if ($LASTEXITCODE) { throw 'Missing v0.4.1 baseline' }
Expand-Archive -LiteralPath "$target/base.zip" -DestinationPath "$target/base" -Force
foreach ($label in 'base','head') {
    $dir = "$target/$label"
    $source = if ($label -eq 'base') { "$dir/src" } else { "$PWD/src" }
    foreach ($file in $files) { Copy-Item "$source/$(Split-Path $file -Leaf)" $dir -Force }
    Copy-Item "$PSScriptRoot/replay.rs" "$dir/main.rs" -Force
    rustc --edition 2021 "$dir/main.rs" -o "$dir/replay.exe"
    if ($LASTEXITCODE) { throw 'Replay build failed' }
    $frames = & "$dir/replay.exe"
    if ($LASTEXITCODE -or $frames.Count -ne 240) { throw 'Incomplete replay' }
    Set-Content "$dir/frames.txt" $frames -Encoding ascii
}
if ((Get-FileHash "$target/base/frames.txt").Hash -ne (Get-FileHash "$target/head/frames.txt").Hash) {
    throw 'Sensitive mode diverged from baseline'
}
Write-Output '240 frames identical to v0.4.1'
