[CmdletBinding()]
param([string]$NativeEnvironment,[string]$Helper,[switch]$SkipTests)
$ErrorActionPreference='Stop'
$taskProject=Split-Path $PSScriptRoot -Parent
if($NativeEnvironment){. $NativeEnvironment}
Push-Location -LiteralPath $taskProject
try {
    $env:CARGO_TARGET_DIR=Join-Path $taskProject '.build\target'
    $env:TEMP=Join-Path $taskProject '.build\temp'; $env:TMP=$env:TEMP
    New-Item -ItemType Directory -Force $env:TEMP | Out-Null
    $env:CARGO_ENCODED_RUSTFLAGS=''
    if(!$SkipTests){
        cargo test --locked -p favorite-gif-folders
        if($LASTEXITCODE -ne 0){throw 'Collection tests failed'}
    }
    cargo build --locked --release --target wasm32-unknown-unknown -p favorite-gif-folders
    if($LASTEXITCODE -ne 0){throw 'Wasm build failed; install the wasm32-unknown-unknown Rust target'}
    Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'wasm32-unknown-unknown\release\favorite_gif_folders.wasm') -Destination 'plugin.wasm'
    if($Helper){
        node scripts\smoke-runtime.cjs $Helper
        if($LASTEXITCODE -ne 0){throw 'Real-helper integration tests failed'}
    }
    $taskManifest=Get-Content -LiteralPath 'yapfast-plugin.json' -Raw | ConvertFrom-Json
    New-Item -ItemType Directory -Force 'dist' | Out-Null
    $taskFiles=@('yapfast-plugin.json','plugin.wasm','assets/icon.png','assets/icon.svg','LICENSE','NOTICE.md','README.md')
    $taskSums=foreach($taskFile in $taskFiles){((Get-FileHash -LiteralPath $taskFile -Algorithm SHA256).Hash.ToLowerInvariant())+'  '+$taskFile}
    $taskSums | Set-Content -LiteralPath 'SHA256SUMS.txt' -Encoding ascii
    $taskZip=Join-Path $taskProject ('dist\Favorite-GIF-Folders-'+$taskManifest.version+'.zip')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $taskStream=[System.IO.File]::Create($taskZip)
    $taskArchive=[System.IO.Compression.ZipArchive]::new($taskStream,[System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach($taskFile in ($taskFiles+@('SHA256SUMS.txt'))){
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskArchive,(Join-Path $taskProject $taskFile),$taskFile,[System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
        }
    }finally{$taskArchive.Dispose();$taskStream.Dispose()}
    Write-Output ('Built '+$taskZip)
}finally{Pop-Location}
