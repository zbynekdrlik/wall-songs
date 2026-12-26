# Resolume or wall-songs on the wall

Both programs run on the songs PC side by side, whole, for as long as anybody wants. Which of them the wall shows is changed with one tap, on the first page or on `/live`, for the texts and for what is behind them together, and back again. Nothing has to be changed on the bridge PC or at the lights, not even once.

## How it works

`wall-songs-switch`, a program of its own beside the service, sends the two NDI sources that the wall and the lights take already, `Arena - TXT` and `Arena - BG`. They have no picture of their own: they tell whoever receives them where to take it (NDI routing), from Resolume or from wall-songs. For that Resolume sends under two other names, `Arena - Resolume TXT` and `Arena - Resolume BG`.

- The picture goes straight from Resolume or from wall-songs to the receiver, never through the switch. So it costs no time, and when the switch ends the receivers keep the picture that they have. After its return they follow it again.
- At a change nothing is lost and nothing is black. On the songs PC, with both programs at work, the longest time between two pictures over eight changes was 46 ms for the texts and 48 ms for what is behind them; without a change it is 17 ms. When the service of wall-songs is killed, the wall has Resolume 0.2 s later, and wall-songs again within a minute; when the switch is, the picture that goes out stays (once with a hitch of less than a second), and the watchdog starts the switch again.
- The closed NDI library now and then holds the sender of a stream for 2.5 seconds when the wall comes to it: five times in about 2700 changes on the songs PC (24.12.2026), always `BG`. The wall has Resolume again after half a second each time, and wall-songs ten seconds later. Nobody can see why from outside. A receiver that never leaves the stream does not prevent it, nor does keeping NDI out of the network of the sound (both tried). With our own library, which songs-snv uses, 600 changes had none ([`ndi.md`](ndi.md)). Resolume sends through the closed one, and its two streams stood for 2.5 seconds twice that evening too: the way back to Resolume can still meet it.
- NDI gives a name on one computer only once, to whoever is first; the second program gets no source at all (measured). Resolume had these two names before, so the switch must never be in its way. It makes each of its sources only when it sees Resolume under the other name, and gives them up 5 seconds after Resolume is gone. Resolume needs about 15 seconds to start, so it always finds its place free, under whichever names. The switch empties a source before it ends it: only then its receivers look for the name again and take Resolume directly. Of a source that just ends they keep the target, and they never came back to the plain name (measured).
- So while Resolume has the old names, or has them again, the wall takes it directly as before, and the page says that there is no switching. The texts and what is behind them each stand for themselves: when only one screen has its new name, the wall still has both.
- The one exception: wall-songs is on the wall, or somebody chose it and Resolume had its new names when it was seen last. Then the sources are there without Resolume too. Whoever gives Resolume its old names back meanwhile has to choose Resolume on the page first; otherwise it gets no source until it is started once more.
- While Resolume does not run, the receivers keep the last picture, with the switch and without it.
- The two sources have their own two ports, 5990 and 5995, after every start. NDI deals out the first free one from 5961 up, and a receiver that has lost its source goes back to the port where it was: with the ports in another order it got the backgrounds for the texts. So the switch keeps the ports before its own busy for the moment in which it makes them, and the engine makes its sources before or after that moment. Only another program that makes a source in the very same milliseconds could still get one of the two; then the next port is taken. `Get-NetTCPConnection -OwningProcess (Get-Process wall-songs-switch).Id` says which ones they have.

What somebody chose is in `wall.json` and lasts over a restart. The wall gets wall-songs when

1. somebody chose it, and
2. both streams have gone out for 10 seconds without a break. A break is half a second without a picture. Without `[backgrounds]` only the stream of the texts counts, and what is behind them stays with Resolume.

At the first break, when wall-songs is off, when its service ends or does not answer for 2 seconds, the wall has Resolume. When both are fulfilled again, wall-songs comes back by itself. Before the service ends in order, turns itself off or takes over other settings, it first lets the wall go to Resolume. Whoever ends it without asking says `POST /api/wall/leave` before, as the installer does: the wall then stays away for 10 seconds.

Under each of the two buttons the page says whether that program sends a picture, so nobody taps a dark wall. When Resolume does not, that is a trouble (`warn`) of the whole wall-songs, because then there is nothing to go back to.

What the page does with the texts (a phrase, black, a type of animation) changes only the picture of wall-songs. While the wall has Resolume, nobody sees it there, and the page says so.

## Turn it on

Once, on the songs PC. Resolume does not have to be closed for it.

1. In the running Resolume, `Output` > `Advanced`: a double click on the name of the screen `TXT`, then `Resolume TXT` and Enter; the same for `BG` with `Resolume BG`. Then `Save & Close`, which writes the preset `SONGS NDI`.
2. In `config.toml`, then turn wall-songs off and on:

```toml
[wall]
texts = "Arena - TXT"                       # these two are what the wall takes
background = "Arena - BG"
resolume_texts = "Arena - Resolume TXT"     # these two are what Resolume sends
resolume_background = "Arena - Resolume BG"
```

All four have these values without a line, so `[wall]` alone is enough. Without `[wall]` there are no such sources and no buttons.

Resolume sends under the new name at once (songs-snv, 24.12.2026): the switch had the old name within 2 seconds, and within 5 seconds everybody who had taken it from Resolume, the wall and the lights, took it from the switch, without a touch on their side. The small receivers with which the switch watches whether Resolume sends pictures cost Resolume nothing that could be measured: 250 % of one core with them, 248 % without, 59.7 and 59.8 pictures a second.

The way back to a wall without any wall-songs: choose Resolume on the page and give the two screens their old names. When Resolume runs on meanwhile, a third name comes in between: the switch has the old names until Resolume is gone from the new ones for 5 seconds, and NDI refuses a name that is taken. So any other name first, then wait until `shows` in `GET /api/status` is `null`, then the old one. All of it has to happen while the switch runs, so before an uninstall and before going back to a version without it. To take the buttons away as well, delete `[wall]` with all its lines and turn wall-songs off and on; when that comes first, the two sources stay with Resolume until it ends.

The service tells the switch the names, so what somebody writes into the file counts for both programs at the same time. When the file cannot be read at a start, the switch takes the names of the last time (`wall-names.json`), and the wall has Resolume. With another `[ndi] runtime` the switch ends, because a program cannot load a second one, and the watchdog starts it within a minute.

## When the wall moves unevenly

Look at the bridge PC first: which program is in front there. Any window in front of its Resolume, also a small one that hides nothing, makes that Resolume late with its pictures, as soon as it receives the two sources from the songs PC. Measured on the wall by wall-bridge on 25.12.2026 (zbynekdrlik/wall-songs#34); the remedy lives in zbynekdrlik/wall-bridge#55. Pictures out of step in 10 seconds, of 300:

| The wall's two sources | Resolume of the bridge PC in front | something else in front |
|---|---|---|
| none | 0 | 0 |
| Resolume songs | 0 to 1 | 6 to 8 |
| wall-songs | 0 to 1 | 12 to 14 |

- The library makes no difference, neither does the start of a program on the songs PC.
- `fps = 30` in `config.toml` gives nothing that anybody could see, for letters that move in half as many steps. Since version 1.0.1 of wall-bridge evens out the late pictures, the wall is alike at both rates: 1.3 pictures out of step in 10 seconds at 60 a second and 1.2 at 30, 0.5 with nothing from the songs PC (26.12.2026, twelve rows with songs, zbynekdrlik/songplayer#272).
- The backgrounds go out without alpha (`RGBX`), as those of Resolume do; a receiver has less to unpack.

## For programs

`PUT /api/wall` with `{"show": "wall-songs"}` or `{"show": "resolume"}` does the same as the tap. It answers with the part `wall` of `GET /api/status`:

| Key | Value |
|---|---|
| `wish` | what somebody chose |
| `waits` | `true`: chosen is wall-songs, but its streams have not gone out for long enough |
| `shows` | where the two sources point now; `null` while there are not both of them |
| `resolume`, `ours` | whether pictures come from both streams of Resolume and from both of wall-songs; `null` while nobody can say. A Resolume that hangs keeps its sources, so the switch takes their pictures in the smallest size of NDI and says `false` when none has come for 3 seconds |
| `direct` | `true`: Resolume has a name of the wall, so the wall takes it directly and there is nothing to switch |
| `receivers` | how many take the texts and what is behind them from there, as NDI counts them: one on the same PC may count as two. `[0, 0]`: the wall does not use the switch |
| `error` | why there are no sources |

The switch itself speaks with the service over the WebSocket `/api/wall/ws`, which is only for this PC, as `/api/wall/leave` is. Its log is `logs\switch.<date>.log`.
