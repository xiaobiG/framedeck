param([switch]$Large)
. "$PSScriptRoot/env.ps1"
New-Item -Force -ItemType Directory .deps | Out-Null
$avc = '.deps/S0-4K-AVC.mp4'
$hevc = '.deps/S0-4K-HEVC.mp4'
$largeFile = '.deps/S0-4K-large.mp4'
if (!(Test-Path $avc)) {
    ffmpeg -nostdin -v error -f lavfi -i "testsrc2=size=3840x2160:rate=30:duration=14" -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=14" -c:v h264_nvenc -preset p3 -g 60 -bf 2 -b:v 22M -c:a aac -movflags +faststart -n $avc
    Assert-FrameDeckCommand '4K H.264'
}
if (!(Test-Path $hevc)) {
    ffmpeg -nostdin -v error -f lavfi -i "smptehdbars=size=3840x2160:rate=30:duration=14" -c:v hevc_nvenc -preset p3 -g 60 -bf 2 -b:v 10M -tag:v hvc1 -an -movflags +faststart -n $hevc
    Assert-FrameDeckCommand '4K HEVC'
}
if ($Large -and !(Test-Path $largeFile)) {
    ffmpeg -nostdin -v error -stream_loop 193 -i $avc -map 0:v:0 -c copy -an -n $largeFile
    Assert-FrameDeckCommand 'Large 4K test file'
}
