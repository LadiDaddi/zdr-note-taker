# Downloads the four pinned models, makes a two-voice test recording with Windows' own voices,
# and runs the app's real path on it: checksum, transcribe, label speakers, redact.
# Then it dictates the same speech into a real Windows text box.
# All names and numbers are made up. The app checks every model's SHA-256.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$models = Join-Path ([IO.Path]::GetTempPath()) 'zan-models'
$speech = "$models\parakeet\parakeet-tdt-0.6b-v3-int8"
$safety = "$models\safety"
New-Item -ItemType Directory -Force $speech, $safety | Out-Null
$hf = 'https://huggingface.co'
$bucket = "$hf/buckets/zackriya/parakeet-tdt-0.6b-v3-onnx-bucket/resolve"
$pii = "$hf/Horizon-Labs/pii-redactor-small/resolve/d68e6d89698de9bd91c1dadc49d16479024b7213"
$files = [ordered]@{
    "$speech\encoder-model.int8.onnx"           = "$bucket/encoder-model.int8.onnx"
    "$speech\decoder_joint-model.int8.onnx"     = "$bucket/decoder_joint-model.int8.onnx"
    "$speech\nemo128.onnx"                      = "$bucket/nemo128.onnx"
    "$speech\vocab.txt"                         = "$bucket/vocab.txt"
    "$safety\nemotron-3-diarization.onnx"       = "$hf/altunenes/parakeet-rs/resolve/6dc29320cd91b7f89552bd27cf2042faebc65f70/nemotron-3-diarization/nemotron3_diar_v3.onnx"
    "$safety\pii-redactor-small.onnx"           = "$pii/onnx/model_quantized.onnx"
    "$safety\pii-redactor-small-tokenizer.json" = "$pii/tokenizer.json"
    "$safety\granite-4.2-3b-Q4_K_M.gguf"            = "$hf/ibm-granite/granite-4.2-3b-GGUF/resolve/c40945d71cd90f249a56985e8155551a9188dc30/granite-4.2-3b-Q4_K_M.gguf"
}
foreach ($file in $files.Keys) {
    if (-not (Test-Path $file)) {
        curl.exe --fail --silent --show-error --location --retry 5 --retry-all-errors --output $file $files[$file]
        if ($LASTEXITCODE -ne 0) { throw "Download failed: $file" }
    }
}

$wav = "$models\two-voices.wav"
Add-Type -AssemblyName System.Speech
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
$names = $voice.GetInstalledVoices() | ForEach-Object { $_.VoiceInfo }
$man = ($names | Where-Object Gender -eq 'Male' | Select-Object -First 1).Name
$woman = ($names | Where-Object Gender -eq 'Female' | Select-Object -First 1).Name
if (-not $man -or -not $woman) { throw "Two Windows voices are needed. Found: $($names.Name -join ', ')" }
$format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
$voice.SetOutputToWaveFile($wav, $format)
$lines = @(
    @($man, 'Good morning. This is the budget meeting. My name is Robert Miller, and we need to choose a vendor by Friday.'),
    @($woman, 'Thank you. The training budget is twelve thousand dollars. You can reach me at 2 0 2, 5 5 5, 0 1 4 7.'),
    @($man, 'I will send the schedule to the finance team next Tuesday, after the data migration is finished.'),
    @($woman, 'Please email it to sarah dot jones at example dot com. We can settle the last question next week.')
)
foreach ($line in $lines) { $voice.SelectVoice($line[0]); $voice.Speak($line[1]) }
$voice.Dispose()

$env:E2E_MODELS = $models
$env:E2E_WAV = $wav
$env:ORT_DYLIB_PATH = "$repo\frontend\src-tauri\binaries\onnxruntime\onnxruntime.dll"
Push-Location $repo
try {
    # Same target and flags as the installer, so this tests the code that ships.
    $env:RUSTFLAGS = '-C target-cpu=x86-64-v2 -C control-flow-guard -C target-feature=+crt-static'
    cargo test --release --target x86_64-pc-windows-msvc --lib --locked -p zdr-note-taker real_end_to_end -- --ignored --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Real model test failed' }
    $failed = @()
    foreach ($test in 'real_answers', 'real_follow_ups', 'real_first_conversation', 'real_items', 'real_unseen', 'typing_reaches_a_real_text_box_unchanged', 'real_dictation') {
        cargo test --release --target x86_64-pc-windows-msvc --lib --locked -p zdr-note-taker $test -- --ignored --nocapture
        if ($LASTEXITCODE -ne 0) {
            $failed += $test
            # A failed test leaves the model running, which locks files the next one needs.
            Get-Process llama-server -ErrorAction SilentlyContinue | Stop-Process -Force
        }
    }
    # Run them all first, so one build shows every failure.
    if ($failed) { throw "Tests failed: $($failed -join ', ')" }
} finally { Pop-Location }
