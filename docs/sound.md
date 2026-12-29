# The sound of the band

The motions follow the track that the band has in Ableton for driving visuals (`AUDIO FFT`, `FFT
RESOLUME L/R` in the Dante network): there it chooses which clip drives them, and cuts and shapes it,
so that things move only where it wants. In a song without a clip on it the drums drive them (`DRUMS
IEM L/R`); [how that is chosen](#the-bands-own-track) is below. A program of its own,
`wall-songs-ears`, is a Dante device on the songs PC: it receives both, makes values out of the one
that drives (how strong the low,
middle and high tones are, the hits of the kick and the snare, the mood) and tells the service
about 375 times a second. The sound of the drums itself never leaves it; the sound of the hall does
only while somebody [records](#the-real-sound-of-the-songs) it or [listens](#listening-from-anywhere).

It is a program of its own because the Dante network lets programs in by their whole path. It stays
at `<root>\ears\wall-songs-ears.exe` in every version, while the service has a folder per version.
Only administrators can write beside it. An update replaces the file, so the ears start again
together with the picture.

## Configuration

`config.toml`, taken over without a restart of the ears:

```toml
[sound]
device = "wall-songs"
interface = "Dante"
channels = ["L", "R"]
rate = 96000
```

| Key | Meaning |
|---|---|
| `device` | the name of the device in the Dante network |
| `interface` | the network card of the Dante network, by its name in the system or by its address |
| `channels` | the names of the receiving channels; what they receive is patched in Dante Controller |
| `own` | the names of more receiving channels, for [the band's own track](#the-bands-own-track); without them the drums always drive |
| `early_ms` | how much earlier that track comes than the band is heard, up to 1000; without it they come together |
| `record` | the names of more receiving channels, for the real sound of the songs ([below](#the-real-sound-of-the-songs)); without them nothing is recorded |
| `rate` | the samples a second of the Dante network |
| `slot` | the set of ports, when it is agreed with the other Dante devices of the computer; without it the first free one, which the device then keeps |

Without `[sound]` there is no sound and the page says so. The patch and everything else that Dante
Controller tells the device is kept in `<root>\ears\state` and survives an update. The set of ports is
kept there too, in the file that ends with `.slot`: whichever Dante device of the computer starts
first, each gets its own again.

A receiving channel keeps the name with which it was made, also when `config.toml` gives it another one
(zbynekdrlik/dstack#718). When its old name goes to another channel, the device does not start and the page
says `the same name as channel 1`. Then change the name in the line `rx` of `<root>\ears\state\dante.toml`;
the ears try again every few seconds, and the patches stay.

While wall-songs is off ([`settings.md`](settings.md)), the ears give the device back: it is not in the
Dante network, and nothing of the network card is held. They themselves go on running and make it
again, with the same patch, when wall-songs is turned on.

The port of the loopback on which the service takes the values is the `port` of the page, which both
programs read. The service reads it only at its start, so after a change of `port` start it again.

When `config.toml` cannot be read, a device that runs goes on with what it was told before; the log
of the ears says what is wrong.

## The band's own track

`own = ["FFT L", "FFT R"]` in `[sound]` gives the device two channels more for it. A silence there does
not say that the drums should drive: the band cuts its clips so that things stand still where it
wants. So it goes by the song:

- In a song in which the track had a sound when it was played last, the track drives from the first
  beat to the last, its silence too. Those songs are in `<root>\own.json`; wall-songs writes it.
- In any other song the drums drive until the track has its first sound, and from then on the track
  does. After a second of sound the song is in the file.
- A song that was played for a minute or more without a sound on the track is taken out again. So when
  the band deletes a clip, play the song once: that one time nothing moves in it.
- When nobody sends the track, the drums drive. When nobody knows the song, because AbleSet does not
  answer, what drives goes on, and after a minute of silence on the track the drums do.

What drives takes the place of the drums in front of everything else, over 0.15 s, so the values, the
recordings and the films made of them always have the same sound. The page says which of the two it is
(`sound.own` in `GET /api/status`).

The clips on `AUDIO FFT` lie 177 ms before the same drums are heard (owner, 23.12.2026,
zbynekdrlik/fohmixer#308), so every motion would come before the beat. `early_ms = 177` lets the track
wait right where it comes in.

- When the wall shows a picture later than the hall hears the band, a smaller number makes up for it.
  With the drums that is not possible: they come together with the band.
- The channels of `own` come after all others, so those that are patched already stay. The device
  starts again after a change of `[sound]` and keeps its patches.
- A version before 1.8.0 does not know `own` and refuses the whole `[sound]`: take the line away
  before going back, and `early_ms` with it.

## The real sound of the songs

A film of a song needs what the hall hears, not the drums alone. With `record = ["PA 0DB L", "PA 0DB R"]` in `[sound]` the same
device has two channels more, for the mix of the hall (`REPRO 0dB`). Nothing moves by them. They are written into a file
only for as long as somebody asks:

```sh
curl -s -X PUT -d '{"minutes": 40}' http://songs:8940/api/recording   # from now on, at most 720
curl -s -X PUT -d '{"minutes": 0}'  http://songs:8940/api/recording   # enough
```

- It ends by itself when the time is over. Asked again meanwhile, only the end moves; the file goes on. It is kept in
  `recording.json`, so it goes on also after a restart of the ears, in a new file.
- The files are `<root>\recordings\<moment>.wav`, 24 bit, at the rate of the network, and beside each `<moment>.motions.wav`
  with the sound that drives the motions. With the band's own track there is `<moment>.drums.wav` as well, the drums in one
  channel. All of them have the same moment at the same place, to a few milliseconds, so
  `wall-songs clip` draws the picture of that time again from `logs/notes.<date>.txt` and the second one; how they are laid
  together is in [`notes.md`](notes.md#a-run-without-ableton-and-presenter). The moment in the name is that of the
  first sample, in UTC by the clock of the PC, as in `logs/notes.<date>.txt`: a film and its sound are laid together by it. After
  an hour a new file goes on without a hole.
- An hour of four channels at 96 kHz has 4 GB, with the drums 5. Nobody deletes the files; when less than 20 GB of the disk are free, it stops.
- `sound.recording` in `GET /api/status`: whether anybody sends the sound (`connected`), until when it is wanted, the
  `file` that is written, and the `error` when there is none. The page warns when it is wanted and does not go.
- Before `record` is taken away again, or an older version is installed, its channels have to be unpatched in Dante
  Controller: a device with a patch on a channel that it no longer has does not start, and then the motions stop as well.
- When the disk or the Dante device cannot follow, the lost part is silence, so that everything after it stays in its place, and the log says so.
- When somebody sets the clock of the PC, another file begins within ten seconds, because the notes have the new time from then on. Files of a version before 1.3.1 know neither: in the one of 24.12.2026 the sound is 0.2 s early after 01:48:31 UTC, and 1.2 s after 02:00:11.
- A page in a browser cannot ask for a recording, nor get the files: they are for the band only and never go into the
  repository. `/prepare` plays the few seconds of one phrase from them, so that a person hears whether its motions fit
  ([`prepare.md`](prepare.md#the-sound-of-a-phrase)); the question has to be JSON, which a browser does not
  let a page of another web site send.
- For that page the files of a moment and `logs/notes.<date>.txt` of its day belong together: keep their names.

## Whether the hall heard the band

The recorded channel is what goes to the speakers of the hall. While the hall is closed that is other music or nothing, and
the band can play in Ableton all the same: the notes, AbleSet and the drums (`<moment>.drums.wav`, without it
`<moment>.motions.wav`) are right then, the hall is not. So before a recording is taken as the sound of a song, its hall is
compared with its drums: at a hit of a drum the high tones (3 to 12 kHz) get louder within a few milliseconds, and where the band is heard they do it in both files at
the same moments. The hall may be up to 60 ms ahead of the drums and 160 ms behind them.

| | How well they go together |
|---|---|
| 22 recordings of the band, 24. and 28.12.2026 | 0.26 to 0.7 |
| 16 of other music, 28.12.2026 | 0.05 at most |

Under 0.12 it is other music. Twelve pieces of six seconds all over the song are compared; that takes about a second for a
song, once after a start of the service, and the log says what came out (`the hall was compared with the drums`).

- The newest recording with the band is taken. Without one, the newest of which nobody can tell, because nobody plays the
  drums in the song. Without that, one with other music: the picture still moves by its drums, there is no sound, and the
  page says why.
- A file without `<moment>.motions.wav` beside it was laid there by a person, like the voices alone (`scripts/voice.py`), and always counts.

## Listening from anywhere

Who tunes a song from home hears the hall by `Počúvať sálu` on `/live`. It is the sound of the two channels in
`record`, so without them the page says that there is nothing to hear. Nothing of it is written on the disk.

- A browser plays it only on the address with HTTPS ([`https.md`](https.md)); on the plain one the page tells the right one.
- While a page listens, the service asks the ears again every second. They make packets of Opus, 20 ms each,
  and stop three seconds after the last question. When nobody listens, nothing is done.
- The sound comes a moment later than in the hall, and the picture above it goes its own way: motions are judged on
  the timeline of the song ([`prepare.md`](prepare.md)), where one clock leads both.
- Only our own pages get it, as with everything that they follow live.

## What the page says

| `sound.state` in `GET /api/status` | Meaning |
|---|---|
| `unset` | no `[sound]` in the configuration |
| `missing` | the ears do not run; the watchdog starts them within a minute |
| `foreign` | the ears are of another version than the service: install again |
| `waiting` | the network card is not there, or the device is just starting |
| `refused` | the Dante network does not let the program in: its path is not on the list (error 10013). It is tried again every 5 seconds, so it goes on by itself once the path is there |
| `failed` | the device does not start, or something else has the port of the loopback; with the reason. It is tried again |
| `unconnected` | the device runs, but no channel is patched |
| `hearing` | the band is heard; `level` says how strong it is now |
| `file`, `madeup` | a replay with and without a file of sound (`docs/notes.md`) |

Silence is no trouble, however long: songs have long parts without drums, and on a track of its own
the band leaves empty what should not move. The page says how strong the sound is.

Late packets of our device in dcontroller, while the sound card of the same PC has none, mean that
something took the processor from the ears, not that the network was late. Every program of ours has
the normal priority. `wall-songs` puts its own back every second, because the MIDI library of Windows
raises it with the port on a PC without MMCSS (zbynekdrlik/wall-songs#26); the log then says
`the priority of the program is put back`.

Only one of them runs at a time: a second one would be another device with the same name, so it
ends at once and says why in the log.

## The moment of a value

Every value carries the moment when its sound was played, so that a hit begins in the picture where
it is by then. The device counts back the way through the Dante network, about 15 ms with the latency
it has by itself, and more when Dante Controller or the sender of the sound asks for more.

## What the mood does when the band stops

`mood` goes with the last second or two, so a stop of the band takes it down. When there is nothing
at all in the stop (under -54 dB), the mood waits for up to 2 seconds. When something rings on, it
does not wait: in the first real song it went from 0.74 to 0.53 in a stop of 0.7 s before a chorus,
and was back 2 seconds later.

## What the drums are told by

`crates/ws-sound/src/drums.rs` has the rules. What they cannot do: a drum machine's snare half
as high as the bass drum that hits with it, or less, is not told. A snare right after a loud crash
cymbal can be missed. The first sound of strings or of a voice after silence can be taken for a hit,
a crash together with a bass drum for a snare. How well they do shows

```sh
cargo run --release -p ws-sound --example measure                      # made-up music
cargo run --release -p ws-sound --example measure -- song.wav song.txt # a recording
```

`song.txt` is the list of what is really in the recording, made without this program: a line
`kick 27.45` or `snare 62.87` for every hit, in seconds, and a line `part 31 56 verse 1` for every
part whose values are wanted. Without the list the hits that were heard are printed. Recordings of the
band and their lists never go into the repository.

The log of the ears is `logs/ears.<date>.log`.
