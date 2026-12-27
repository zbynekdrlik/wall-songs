#!/usr/bin/env python3
"""Lays the singing of a song beside its notes, as a recording that the timing by the singing hears.

    voice.py <address> <song> <first beat> <folder> <voice.flac> [<voice.flac> ...]

The song has to have been played while wall-songs was on: the file gets the moment of that time. The
voices are sound files from the band's Ableton that all begin at <first beat> of the song.
"""

import datetime
import json
import subprocess
import sys
import urllib.request

RATE = 96_000
# So much silence is there before the first beat.
BEFORE_S = 3


def name_of(zero_us):
    """A recording is called by the moment of its first sample."""
    begin = datetime.datetime(1970, 1, 1) + datetime.timedelta(microseconds=zero_us - BEFORE_S * 1_000_000)
    return begin.strftime("%Y-%m-%dT%H-%M-%S.%fZ") + ".wav"


def filters(count, first_beat, last_beat, bpm):
    """All voices at once, each as loud as the others, at their place in the song."""
    late = round((BEFORE_S + first_beat * 60 / bpm) * RATE)
    whole = round((BEFORE_S + last_beat * 60 / bpm + 2) * RATE)
    even = "highpass=f=110,acompressor=threshold=0.03:ratio=4:attack=5:release=150:makeup=4"
    voices = ";".join(f"[{i}]aresample={RATE},aformat=channel_layouts=mono,{even}[v{i}]" for i in range(count))
    mixed = "".join(f"[v{i}]" for i in range(count)) + f"amix=inputs={count}:normalize=0"
    loud = "volume=0.55,alimiter=limit=0.6:level=0"
    return f"{voices};{mixed},{loud},adelay={late}S:all=1,apad=whole_len={whole},atrim=end_sample={whole}"


def main(address, song, first_beat, folder, *voices):
    with urllib.request.urlopen(f"{address}/api/prepare/songs/{song}/course", timeout=60) as answer:
        heard = json.load(answer)["heard"]
    if heard is None:
        sys.exit(f"song {song} was not played lately, so there is no moment for its singing")
    file = f"{folder}/{name_of(heard['zero'])}"
    sounds = [part for voice in voices for part in ("-i", voice)]
    how = filters(len(voices), float(first_beat), heard["to"], heard["bpm"])
    command = ["ffmpeg", "-nostdin", "-v", "error", "-n", *sounds, "-filter_complex", how]
    subprocess.run([*command, "-ar", str(RATE), "-ac", "2", "-c:a", "pcm_s24le", file], check=True)
    print(file)


if __name__ == "__main__":
    if len(sys.argv) < 6:
        sys.exit(__doc__)
    main(sys.argv[1].rstrip("/"), *sys.argv[2:])
