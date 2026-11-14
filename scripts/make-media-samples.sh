#!/usr/bin/env bash
# Generate a small media library with ffmpeg (test patterns and tones, no
# downloads) for trying media directories (doc 19):
#   scripts/make-media-samples.sh <folder>   # e.g. data/workspaces/<slug>/Media
# Makes Films/, TV/, Music/ and Clips/; mark each as a media directory from
# the folder's menu, or with `--mark` to write the markers too.
set -euo pipefail
out="${1:?usage: $0 <folder> [--mark]}"
mark="${2:-}"
mkdir -p "$out"
cd "$out"
q=(-v error -y -nostdin)
vid() { # vid <file> <seconds> <pattern> [extra ffmpeg args…]
  local f="$1" s="$2" pat="$3"; shift 3
  [ -e "$f" ] && return
  mkdir -p "$(dirname "$f")"
  ffmpeg "${q[@]}" -f lavfi -i "$pat=size=1280x720:rate=25:duration=$s" -f lavfi -i "sine=frequency=330:duration=$s" \
    -shortest "$@" "$f"
  echo "add   $f"
}
img() { # img <file> <color> <text>
  local f="$1"; [ -e "$f" ] && return
  mkdir -p "$(dirname "$f")"
  ffmpeg "${q[@]}" -f lavfi -i "color=c=$2:size=400x600" -vf "drawtext=text='$3':fontcolor=white:fontsize=40:x=(w-tw)/2:y=(h-th)/2" -frames:v 1 "$f" 2>/dev/null \
    || ffmpeg "${q[@]}" -f lavfi -i "color=c=$2:size=400x600" -frames:v 1 "$f"
  echo "add   $f"
}

# Films: one per folder with sidecars, and loose files named like releases.
# Two audio languages and English subtitles inside the file, Italian ones next to it.
nd="Films/Night Drive (2021)/Night.Drive.2021.1080p.WEB.mkv"
if [ ! -e "$nd" ]; then
  mkdir -p "$(dirname "$nd")"
  srt=$(mktemp --suffix=.srt)
  printf '1\n00:00:00,500 --> 00:00:05,000\nThe city never sleeps.\n\n2\n00:00:05,500 --> 00:00:11,000\n<i>Neither do I.</i>\n' > "$srt"
  ffmpeg "${q[@]}" -f lavfi -i "testsrc2=size=1280x720:rate=25:duration=12" -f lavfi -i "sine=frequency=330:duration=12" \
    -f lavfi -i "sine=frequency=550:duration=12" -i "$srt" -map 0 -map 1 -map 2 -map 3 \
    -c:v libx264 -pix_fmt yuv420p -c:a aac -c:s srt \
    -metadata:s:a:0 language=eng -metadata:s:a:1 language=ita -metadata:s:a:1 title="Italiano" \
    -metadata:s:s:0 language=eng -disposition:a:0 default "$nd"
  rm -f "$srt"
  echo "add   $nd"
fi
it="Films/Night Drive (2021)/Night.Drive.2021.1080p.WEB.it.srt"
[ -e "$it" ] || { printf '1\n00:00:00,500 --> 00:00:11,000\nLa citt\xe0 non dorme mai.\n' > "$it"; echo "add   $it"; }
img "Films/Night Drive (2021)/poster.jpg" midnightblue "Night Drive"
img "Films/Night Drive (2021)/fanart.jpg" black " "
[ -e "Films/Night Drive (2021)/movie.nfo" ] || cat > "Films/Night Drive (2021)/movie.nfo" <<'NFO'
<movie>
  <title>Night Drive</title>
  <year>2021</year>
  <plot>A driver, a city, and one long night. (A test pattern, really.)</plot>
  <genre>Thriller</genre>
</movie>
NFO
vid "Films/Loose/Sunrise.1927.DVDRip.avi" 10 smptebars -c:v mpeg4 -q:v 5 -c:a mp3
vid "Films/Loose/Colour Field (2019).mp4" 8 rgbtestsrc -c:v libx264 -pix_fmt yuv420p -c:a aac
img "Films/Loose/Colour Field (2019)-poster.jpg" darkred "Colour Field"

# TV: show / season / episodes.
for e in 1 2 3; do
  vid "TV/Test Card/Season 1/Test.Card.S01E0$e.Episode.$e.mp4" 6 testsrc -c:v libx264 -pix_fmt yuv420p -c:a aac
done
vid "TV/Test Card/Season 2/Test.Card.S02E01.Return.mp4" 6 testsrc2 -c:v libx264 -pix_fmt yuv420p -c:a aac
img "TV/Test Card/poster.jpg" darkgreen "Test Card"

# Music: tagged tracks with an embedded cover; one album by folder only.
cover=$(mktemp --suffix=.jpg); img_tmp() { ffmpeg "${q[@]}" -f lavfi -i "color=c=purple:size=500x500" -frames:v 1 "$cover"; }; img_tmp
track() { # track <file> <freq> <title> <n> <album> <artist> <codec args…>
  local f="$1" fr="$2" title="$3" n="$4" album="$5" artist="$6"; shift 6
  [ -e "$f" ] && return
  mkdir -p "$(dirname "$f")"
  ffmpeg "${q[@]}" -f lavfi -i "sine=frequency=$fr:duration=8" -i "$cover" -map 0 -map 1 -disposition:v attached_pic \
    -metadata title="$title" -metadata track="$n" -metadata album="$album" -metadata artist="$artist" \
    -metadata album_artist="$artist" -metadata date=2020 -metadata genre=Ambient "$@" "$f"
  echo "add   $f"
}
track "Music/The Oscillators/Waveforms (2020)/01 - Sine.mp3" 220 "Sine" 1 "Waveforms" "The Oscillators" -c:a libmp3lame -c:v mjpeg
track "Music/The Oscillators/Waveforms (2020)/02 - Higher.mp3" 440 "Higher" 2 "Waveforms" "The Oscillators" -c:a libmp3lame -c:v mjpeg
track "Music/The Oscillators/Waveforms (2020)/03 - Highest.mp3" 880 "Highest" 3 "Waveforms" "The Oscillators" -c:a libmp3lame -c:v mjpeg
rm -f "$cover"
lrc="Music/The Oscillators/Waveforms (2020)/01 - Sine.lrc"
[ -e "$lrc" ] || { printf '[ar:The Oscillators]\n[ti:Sine]\n[00:00.50] One pure tone\n[00:03.00] Rising and falling\n[00:06.00] Then silence\n' > "$lrc"; echo "add   $lrc"; }
for n in 1 2; do
  f="Music/Field Recordings/Untitled Tapes/0$n - Tape $n.flac"
  [ -e "$f" ] || { mkdir -p "$(dirname "$f")"; ffmpeg "${q[@]}" -f lavfi -i "anoisesrc=d=6:c=pink:a=0.2" "$f"; echo "add   $f"; }
done

# Clips: date-first short videos.
vid "Clips/Garden/2026-05-01 Bees.mp4" 5 smptehdbars -c:v libx264 -pix_fmt yuv420p -c:a aac -metadata creation_time=2026-05-01T10:00:00Z
vid "Clips/2026-06-12 Fireworks.mp4" 5 pal100bars -c:v libx264 -pix_fmt yuv420p -c:a aac -metadata creation_time=2026-06-12T22:00:00Z

if [ "$mark" = --mark ]; then
  for d in Films:movies TV:tv Music:music Clips:videos; do
    f="${d%%:*}/.stilla-media.toml"
    [ -e "$f" ] || { printf 'kind = "%s"\n' "${d##*:}" > "$f"; echo "add   $f"; }
  done
fi
echo done
