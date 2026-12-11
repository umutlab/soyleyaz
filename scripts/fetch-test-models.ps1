# Downloads the small pinned models used by the ignored tests (about 33 MB).
$ErrorActionPreference = 'Stop'
$dir = Join-Path $PSScriptRoot '..\src-tauri\target\test-models'
New-Item -ItemType Directory -Force $dir | Out-Null

$models = @(
    @{ File = 'ggml-tiny-q5_1.bin'
       Url = 'https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin'
       Sha256 = '818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7' },
    @{ File = 'ggml-silero-v5.1.2.bin'
       Url = 'https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin'
       Sha256 = '29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf' }
)

foreach ($m in $models) {
    $path = Join-Path $dir $m.File
    if (-not (Test-Path $path)) {
        curl.exe -fsSL --proto '=https' -o $path $m.Url
        if ($LASTEXITCODE -ne 0) { throw "download failed: $($m.File)" }
    }
    if ((Get-FileHash $path -Algorithm SHA256).Hash -ne $m.Sha256) {
        Remove-Item $path
        throw "checksum mismatch: $($m.File)"
    }
}
Write-Host "test models ready in $dir"
