# Synthesises the 16 kHz test clip with a built-in Windows voice.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$out = Join-Path $PSScriptRoot '..\src-tauri\tests\fixtures\sample.wav'
$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
$turkish = $synth.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Culture.Name -eq 'tr-TR' } | Select-Object -First 1
if ($turkish) {
    $synth.SelectVoice($turkish.VoiceInfo.Name)
    $text = 'Merhaba. Bugün hava çok güzel, dışarı çıkalım mı?'
} else {
    $text = 'Hello. The weather is very nice today, shall we go outside?'
}
$format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
$synth.SetOutputToWaveFile($out, $format)
$synth.Speak($text)
$synth.Dispose()
Write-Host "$($synth.Voice.Culture) -> $out"
