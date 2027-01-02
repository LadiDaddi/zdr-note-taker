#!/usr/bin/env bash
# macOS and Linux version of test-real-models.ps1. Downloads the pinned models, makes a two-voice
# recording with computer voices, and runs the app's real path on it: checksum, transcribe, label
# speakers, redact, then dictate into a real text box. All names and numbers are made up.
# Linux needs flite, an X11 display and python3-gi.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
models=${E2E_MODELS:-${TMPDIR:-/tmp}/zan-models}
speech=$models/parakeet/parakeet-tdt-0.6b-v3-int8
safety=$models/safety
mkdir -p "$speech" "$safety"
hf=https://huggingface.co
bucket=$hf/buckets/zackriya/parakeet-tdt-0.6b-v3-onnx-bucket/resolve
pii=$hf/Horizon-Labs/pii-redactor-small/resolve/d68e6d89698de9bd91c1dadc49d16479024b7213
get() { [ -s "$1" ] || curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$1" "$2"; }
get "$speech/encoder-model.int8.onnx" "$bucket/encoder-model.int8.onnx"
get "$speech/decoder_joint-model.int8.onnx" "$bucket/decoder_joint-model.int8.onnx"
get "$speech/nemo128.onnx" "$bucket/nemo128.onnx"
get "$speech/vocab.txt" "$bucket/vocab.txt"
get "$safety/nemotron-3-diarization.onnx" "$hf/altunenes/parakeet-rs/resolve/6dc29320cd91b7f89552bd27cf2042faebc65f70/nemotron-3-diarization/nemotron3_diar_v3.onnx"
get "$safety/pii-redactor-small.onnx" "$pii/onnx/model_quantized.onnx"
get "$safety/pii-redactor-small-tokenizer.json" "$pii/tokenizer.json"
get "$safety/granite-4.2-3b-Q4_K_M.gguf" "$hf/ibm-granite/granite-4.2-3b-GGUF/resolve/c40945d71cd90f249a56985e8155551a9188dc30/granite-4.2-3b-Q4_K_M.gguf"

say_line() { # voice (man or woman), number, words
    if [ "$(uname)" = Darwin ]; then
        [ "$1" = man ] && voice=Daniel || voice=Samantha
        say -v "$voice" --file-format=WAVE --data-format=LEI16@16000 -o "$models/line$2.wav" "$3"
    else
        [ "$1" = man ] && voice=rms || voice=slt
        flite -voice "$voice" -o "$models/line$2.wav" -t "$3"
    fi
}
say_line man 1 'Good morning. This is the budget meeting. My name is Robert Miller, and we need to choose a vendor by Friday.'
say_line woman 2 'Thank you. The training budget is twelve thousand dollars. You can reach me at 2 0 2, 5 5 5, 0 1 4 7.'
say_line man 3 'I will send the schedule to the finance team next Tuesday, after the data migration is finished.'
say_line woman 4 'Please email it to sarah dot jones at example dot com. We can settle the last question next week.'
python3 - "$models" <<'PY'
import struct, sys
folder = sys.argv[1]
def pcm(path):  # macOS pads the header, which the wave module does not read
    data = open(path, 'rb').read(); at = 12; rate = 0
    while True:
        name, size = data[at:at + 4], struct.unpack('<I', data[at + 4:at + 8])[0]
        if name == b'fmt ': rate = struct.unpack('<I', data[at + 12:at + 16])[0]
        if name == b'data': return rate, data[at + 8:]
        at += 8 + size + size % 2
lines = [pcm(f'{folder}/line{n}.wav') for n in range(1, 5)]
rate = lines[0][0]; gap = b'\0\0' * (rate // 2)
body = gap.join(d[:len(d) // 2 * 2] for _, d in lines) + gap
open(f'{folder}/two-voices.wav', 'wb').write(b'RIFF' + struct.pack('<I', 36 + len(body)) + b'WAVEfmt ' + struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(body)) + body)
PY

export E2E_MODELS=$models E2E_WAV=$models/two-voices.wav
library=libonnxruntime.so; [ "$(uname)" = Darwin ] && library=libonnxruntime.dylib
export ORT_DYLIB_PATH=$repo/frontend/src-tauri/binaries/onnxruntime/$library
cd "$repo"
failed=
for test in real_answers real_follow_ups real_first_conversation real_items real_unseen real_end_to_end typing_reaches_a_real_text_box_unchanged real_dictation; do
    cargo test --release --lib --locked -p zdr-note-taker "$test" -- --ignored --nocapture || failed="$failed $test"
done
# Run them all first, so one build shows every failure.
[ -z "$failed" ] || { echo "Tests failed:$failed"; exit 1; }
