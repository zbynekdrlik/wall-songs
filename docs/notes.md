# How Ableton leads the texts

Ableton sends the notes it has always sent to Arena. wall-songs listens to the same MIDI port, `Ableton-FOH`, and never sends anything there. Another port: `port` under `[midi]` in `config.toml`; the beginning of its name is enough. `wall-songs ports` lists the ports of the computer.

## What a note means

| Channel | Note n |
|---|---|
| 12 | The song in deck n + 2 |
| 10 | The song in deck n + 102 |
| 14 | Phrase n + 1 of the main track |
| 9 | Phrase n + 1 of the second track |
| 1 | Note 69: a tap of the tempo |

Channels count from 1, notes from 0. The number of a phrase is the `number` in its song file, so it is the column of Arena. Other channels are only recorded.

Note 99 on channels 14 and 9 is no phrase: in Arena it brings that track to the front. Ableton sends it with every phrase; here a phrase does that by itself.

Which song is in which deck is written in `decks.toml`, in the folder with `config.toml`:

```toml
6 = 900
7 = 901
```

- The note of a song shows nothing yet: the picture is empty until its first phrase. The same song again changes nothing.
- A phrase starts at the moment its note arrived. The same phrase again starts from its beginning.
- A phrase stays until the next one of its track, or as long as its `beats` say. When both tracks stand in the same place, a phrase also sends away the one of the other track.
- A phrase that the song does not have empties its own track, as an empty column does in Arena.
- A released key changes nothing.
- A deck without a song or without a usable file gives an empty picture; the page says why.
- Until the first note the `song` of `config.toml` plays by itself, both tracks at once.

All files in `songs` are on the graphics card from the start, so a change of the song costs no picture. A broken file is named on the page and the others play. Changed songs, themes and `decks.toml` are taken over within about two seconds.

## The tempo

At the start of a song Ableton taps its tempo, eight times, one tap a beat, the same way as for Arena. From the fourth tap on the song goes by it: when the band plays 131 beats a minute and the song file says 128, the motions, the beats and the lengths of the phrases run that much faster. The taps give the tempo to a few hundredths of a beat a minute. Half and double taps mean the same tempo.

Without taps the song goes by the `bpm` of its file. The page shows which of the two it is, and says when they are more than three percent apart.

## A run without Ableton

`wall-songs replay notes.txt` plays notes from a file instead of the port. `wall-songs still --notes notes.txt --at 5.5 --out picture.png` draws one moment of it, and `wall-songs clip --notes notes.txt --from 0 --to 60 --out pictures` a stretch, from song to song as on the wall.

All three take the sound of the run as well, `--sound band.wav`; the motions then follow it as they do live. It is a WAV file with 32 000 samples a second or more, 16, 24 or 32 bits, any number of channels. Without it they follow a made-up drum on the beats.

Notes and sound start together: second 0 of the WAV is second 0 of the notes, for notes with dates that is the first note. When the recording of the sound began earlier, write its moment before the first note, as a key that is released: `2026-12-22T18:02:05.3Z 16 0 0`. The run then begins there. With `clip --phrase` the phrase starts with the file.

```text
# A line is a time and a note; what follows # is a remark.
0       deck 6      # the song in deck 6
4.5     main 1      # phrase 1 of the main track, 4.5 seconds after the start
1:07.5  second 2    # after a minute and 7.5 seconds
```

The complete example is [`assets/sample/notes.txt`](../assets/sample/notes.txt).

Every note that arrives is recorded in `logs/notes.<date>.txt`, with the full date and as it came: channel, number, velocity; velocity 0 is a released key. After a restart in the middle of a song the service reads there what was on: the song, its tempo and its phrases go on as if it had not been away, when the last note is not older than ten minutes.

```text
2026-12-22T18:02:11.1045123Z 12 4 100  # deck 6
2026-12-22T18:02:14.6045123Z 14 0 90  # main 1
2026-12-22T18:02:14.9045123Z 14 0 0
```

Such a file plays the same way and gives the same pictures; it starts at its first note, so cut out the part you want to see. Both ways of writing a note work with both kinds of time, but one file has one kind of time.
