# Resolume or wall-songs on the wall

wall-songs has the wall. Resolume songs is off by default (owner, 28.12.2026): it stays installed for some weeks as the way back and as a help while songs are prepared, and runs only when somebody needs it. Then both run side by side, whole, for as long as anybody wants. Which of them the wall shows is changed with one tap, on the first page or on `/live`, for the texts and for what is behind them together, and back again. Nothing has to be changed on the bridge PC or at the lights, not even once.

## How it works

`wall-songs-switch`, a program of its own beside the service, sends the two NDI sources that the wall and the lights take already, `Arena - TXT` and `Arena - BG`. They have no picture of their own: they tell whoever receives them where to take it (NDI routing), from Resolume or from wall-songs. For that Resolume sends under two other names, `Arena - Resolume TXT` and `Arena - Resolume BG`.

- The picture goes straight from Resolume or from wall-songs to the receiver, never through the switch. So it costs no time, and when the switch ends the receivers keep the picture that they have. After its return they follow it again.
- At a change nothing is lost and nothing is black. On the songs PC, with both programs at work, the longest time between two pictures over eight changes was 46 ms for the texts and 48 ms for what is behind them; without a change it is 17 ms. When the service of wall-songs is killed while Resolume runs, the wall has Resolume 0.2 s later, and wall-songs again within seconds ([below](#when-wall-songs-ends-or-hangs)); when the switch is, the picture that goes out stays (once with a hitch of less than a second), and its task starts the switch again.
- The closed NDI library now and then holds the sender of a stream for 2.5 seconds when the wall comes to it: five times in about 2700 changes on the songs PC (24.12.2026), always `BG`. The wall has Resolume again after half a second each time, and wall-songs ten seconds later. Nobody can see why from outside. A receiver that never leaves the stream does not prevent it, nor does keeping NDI out of the network of the sound (both tried). With our own library, which songs-snv uses, 600 changes had none ([`ndi.md`](ndi.md)). Resolume sends through the closed one, and its two streams stood for 2.5 seconds twice that evening too: the way back to Resolume can still meet it.
- NDI gives a name on one computer only once, to whoever is first; the second program gets no source at all (measured). Resolume had these two names before, so the switch must never be in its way. It makes each of its sources only when it sees Resolume under the other name, and gives them up 5 seconds after Resolume is gone. Resolume needs about 15 seconds to start, so it always finds its place free, under whichever names. The switch empties a source before it ends it: only then its receivers look for the name again and take Resolume directly. Of a source that just ends they keep the target, and they never came back to the plain name (measured).
- So while Resolume has the old names, or has them again, the wall takes it directly as before, and the page says that there is no switching. The texts and what is behind them each stand for themselves: when only one screen has its new name, the wall still has both.
- The one exception: Resolume had its new names when it was seen last. Then the sources are there without Resolume too, and point to wall-songs. Whoever wants to give Resolume its old names back takes `[wall]` out of the configuration first; otherwise it gets no source for them.
- **Nobody goes to a program that is off.** The wall goes to Resolume only when its pictures come. While they do not, because it is off, just starting or hanging, the wall is with wall-songs, whatever is chosen: over a break, an update, the end of the service and a restart of the PC. The switch itself sees to it, so it holds without the service too. As long as it cannot say whether pictures come, for the first seconds of a new stream, nothing moves.
- The two sources have their own two ports, 5990 and 5995, after every start. NDI deals out the first free one from 5961 up, and a receiver that has lost its source goes back to the port where it was: with the ports in another order it got the backgrounds for the texts. So the switch keeps the ports before its own busy for the moment in which it makes them, and the engine makes its sources before or after that moment. Only another program that makes a source in the very same milliseconds could still get one of the two; then the next port is taken. `Get-NetTCPConnection -OwningProcess (Get-Process wall-songs-switch).Id` says which ones they have.

What somebody chose is in `wall.json` and lasts over a restart. The wall gets wall-songs when

1. somebody chose it, and
2. both streams have gone out for 10 seconds without a break. A break is half a second without a picture. Without `[backgrounds]` only the stream of the texts counts, and what is behind them stays with Resolume.

While Resolume does not send, neither counts, because there is nobody else. While it sends, the wall has Resolume at the first break, when wall-songs is off, and when its service ends or does not answer for 2 seconds. When both are fulfilled again, wall-songs comes back by itself. Before the service ends in order, turns itself off or takes over other settings, it first lets the wall go to Resolume. Whoever ends it without asking says `POST /api/wall/leave` before, as the installer does: the wall then stays away for 10 seconds.

Under each of the two buttons the page says whether that program sends a picture. That Resolume is off is no trouble; it is one (`warn`) when somebody chose Resolume and the wall does not have it.

## When wall-songs ends or hangs

- **It has ended** and nobody asked for it: the switch knows at once and has Windows start its task, about ten times within 15 seconds, until the service is there. Should that not work, the task itself looks once a minute. While wall-songs is being installed its tasks are turned off, so nothing comes in between. On Linux systemd starts it after a second.
- **It hangs:** every thread that draws or sends a picture tells of each one. When one has told nothing for 4 seconds (30 seconds before its first picture), the program ends itself, and the switch has it started again. The log has the reason: `wall-songs begins anew, for these stand still: the drawing of the texts, the sending of TXT`; the first one is the cause. What waits for the graphics card or for a driver cannot be helped in any other way. A computer that stood still as a whole, or slept, is no such case.
- It ends itself at most three times within ten minutes (`ends.json`). When only the backgrounds hang after every start, the words should not go away with them again and again. After that the log says `it did not help to begin anew`, and only a restart of the computer may help.
- After the start the song goes on where AbleSet is.
- What the wall shows meanwhile, tried with a song on 2.1.2027 (Arena 7.28.1, our pictures over Spout): after a crash the last picture for a second, then black for two, then ours again; the right words were back after 3.7 s. In a hang of the texts the words stand and the background goes on for four seconds, then the same; the words were back after 7.3 s. Arena takes the source again by itself, nobody has to touch it.

## When Resolume on this PC is not for the songs

Only one Arena runs on a computer. On the songs PC that is the one of the LED wall since 31.12.2026 (zbynekdrlik/dcontroller#464), so the one with the songs cannot be opened beside it. This says so (zbynekdrlik/wall-songs#115):

```toml
[wall]
resolume = false
```

The wall is only for wall-songs then:

- The page says what is on the wall and has no buttons. `PUT /api/wall` refuses `resolume`, and what was chosen in `wall.json` before does not count, so the songs always change the lights.
- Nothing is switched in Presenter. It has the Arena of the wall under the name of the same computer, and that one has to keep its words.
- The two sources for the wall stay, with their names and ports. The switch waits for no Resolume: it makes them as soon as no other program on the computer has their names. While one has, wall-songs is not on the wall, and the page says so.
- `resolume_texts`, `resolume_background` and `start` are not used.

## The tap that starts Resolume

A tap on Resolume while it is off starts it, when `config.toml` says how:

```toml
[wall]
start = ["explorer.exe", 'C:\ProgramData\wall-songs\Resolume songs.lnk']
```

A program and what it is told, one text each. It is changed only in the file, never over the network. Through `explorer.exe`, because only then Resolume gets the rights and the priority of the desktop (zbynekdrlik/wall-songs#23). wall-songs stays on the wall until Resolume sends, and a second tap within a minute starts no second one. Without the line the page says that somebody has to open it at the computer. After its start Resolume sends empty pictures until the next song begins in Ableton.

Nobody closes it but a person: it asks whether to save, and while it runs beside wall-songs the page says that it takes its share of the computer.

What the page does with the texts (a phrase, black, a type of animation) changes only the picture of wall-songs. While the wall has Resolume, nobody sees it there, and the page says so.

### The words of Presenter

Some songs have their words in Resolume from Presenter, which writes them into it over the network. Presenter has this computer in `Nastavenia` > `Resolume`, where it can be switched off, and at SNV it is (31.12.2026): a Resolume that is off on purpose was a red line in Presenter and on the map of the rig. So wall-songs switches it on there as soon as pictures of Resolume come, whoever has started it and also while wall-songs is turned off, and off again when none have come for 30 seconds. The tap stays the only step.

- It finds the entry by its host: the name of this computer or one of its addresses, both from `[machine]` in `config.toml`. The address of Presenter is `[presenter] url`. With one of the two missing it does nothing. Of the entry only `isEnabled` changes.
- Presenter is told once at each change. What somebody switches there by hand afterwards stays until Resolume starts or ends again.
- When Presenter does not take it, or has no such entry or more than one, the page says so beside the two buttons as long as Resolume runs, `GET /api/status` has the reason in `wall.textless`, and it is tried again every 5 seconds. By hand it is `Nastavenia` > `Resolume` in Presenter.
- While the service itself does not run, nobody tells Presenter. The switch still gives the wall to a Resolume that runs, but its words are then switched on by hand.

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

The way back to a wall without any wall-songs: start Resolume and choose it on the page, delete `[wall]` with all its lines from `config.toml` and turn wall-songs off and on. The buttons are gone then, and the two sources stay with Resolume until it ends or gets other names. Then give its two screens any third name, wait 10 seconds, and give them the old ones: the switch has the old names until Resolume is gone from the new ones for 5 seconds, and NDI refuses a name that is taken. All of it has to happen while the switch runs, so before an uninstall and before going back to a version without it.

The service tells the switch the names, so what somebody writes into the file counts for both programs at the same time. When the file cannot be read at a start, the switch takes the names of the last time (`wall-names.json`), and the wall has Resolume if that sends. With another `[ndi] runtime` the switch ends, because a program cannot load a second one, and its task starts it within a minute.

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
| `waits` | `true`: the wall does not have what is chosen: wall-songs, whose streams have not gone out for long enough, or a Resolume that sends nothing |
| `shows` | where the two sources point now; `null` while there are not both of them |
| `resolume`, `ours` | whether pictures come from both streams of Resolume and from both of wall-songs; `null` while nobody can say. A Resolume that hangs keeps its sources, so the switch takes their pictures in the smallest size of NDI and says `false` when none has come for 3 seconds |
| `start` | how a Resolume that is off begins: `by-tap`, `by-hand` without `start` in the configuration, `now` in the minute after a tap |
| `direct` | `true`: another program on this PC has a name of the wall, so the wall takes that one directly and there is nothing to switch. It is Resolume, or with `resolume = false` something that does not belong there |
| `receivers` | how many take the texts and what is behind them from there, as NDI counts them: one on the same PC may count as two. `[0, 0]`: the wall does not use the switch |
| `error` | why there are no sources |
| `textless` | why Presenter does not write its texts into Resolume, while that runs |

The switch itself speaks with the service over the WebSocket `/api/wall/ws`, which is only for this PC, as `/api/wall/leave` is. Its log is `logs\switch.<date>.log`.
