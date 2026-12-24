# Resolume or wall-songs on the wall

Both programs run on the songs PC side by side, whole, for as long as anybody wants. Which of them the wall shows is changed with one tap, on the first page or on `/live`, for the texts and for what is behind them together, and back again. Nothing has to be changed on the bridge PC or at the lights, not even once.

## How it works

`wall-songs-switch`, a program of its own beside the service, sends the two NDI sources that the wall and the lights take already, `Arena - TXT` and `Arena - BG`. They have no picture of their own: they tell whoever receives them where to take it (NDI routing), from Resolume or from wall-songs. For that Resolume sends under two other names, `Arena - Resolume TXT` and `Arena - Resolume BG`.

- The picture goes straight from Resolume or from wall-songs to the receiver, never through the switch. So it costs no time, and when the switch ends the receivers keep the picture that they have. After its return they follow it again.
- At a change nothing is lost and nothing is black. On the songs PC, with both programs at work, the longest time between two pictures over eight changes was 46 ms for the texts and 48 ms for what is behind them; without a change it is 17 ms. When the service of wall-songs is killed, the wall has Resolume 0.2 s later; when the switch is, nothing is seen.
- Before the program knows where to point, it makes no source. A receiver would get an empty picture.
- While somebody else sends under one of its two names, it makes no source either. So when Resolume still has its old names, or gets them back, the wall takes Resolume directly as before, and the page says that there is no switching yet.
- The two sources have their own two ports, 5990 and 5995, after every start. NDI deals out the first free one from 5961 up, and a receiver that has lost its source goes back to the port where it was: with the ports in another order it got the backgrounds for the texts. So the switch keeps the ports before its own busy for the moment in which it makes them, and the engine makes its sources before or after that moment. Only another program that makes a source in the very same milliseconds could still get one of the two; then the next port is taken. `Get-NetTCPConnection -OwningProcess (Get-Process wall-songs-switch).Id` says which ones they have.

What somebody chose is in `wall.json` and lasts over a restart. The wall gets wall-songs when

1. somebody chose it, and
2. both streams have gone out for 10 seconds without a break. A break is half a second without a picture. Without `[backgrounds]` only the stream of the texts counts, and what is behind them stays with Resolume.

At the first break, when wall-songs is off, when its service ends or does not answer for 2 seconds, the wall has Resolume. When both are fulfilled again, wall-songs comes back by itself. Before the service ends in order, turns itself off or takes over other settings, it first lets the wall go to Resolume. Whoever ends it without asking says `POST /api/wall/leave` before, as the installer does: the wall then stays away for 10 seconds.

Under each of the two buttons the page says whether that program sends a picture, so nobody taps a dark wall. When Resolume does not, that is a trouble (`warn`) of the whole wall-songs, because then there is nothing to go back to.

What the page does with the texts (a phrase, black, a type of animation) changes only the picture of wall-songs. While the wall has Resolume, nobody sees it there, and the page says so.

## Turn it on

Once, on the songs PC:

1. In Resolume, `Output` > `Advanced`: the screen `TXT` gets the name `Resolume TXT`, the screen `BG` the name `Resolume BG`.
2. In `config.toml`, then turn wall-songs off and on:

```toml
[wall]
texts = "Arena - TXT"                       # these two are what the wall takes
background = "Arena - BG"
resolume_texts = "Arena - Resolume TXT"     # these two are what Resolume sends
resolume_background = "Arena - Resolume BG"
```

All four have these values without a line, so `[wall]` alone is enough. Without `[wall]` there are no such sources and no buttons.

The way back to a wall without any wall-songs is the same in the other order: put a `#` before `[wall]`, turn wall-songs off and on, and give the two screens their old names.

The service tells the switch the names, so what somebody writes into the file counts for both programs at the same time. When the file cannot be read at a start, the switch takes the names of the last time (`wall-names.json`), and the wall has Resolume.

## For programs

`PUT /api/wall` with `{"show": "wall-songs"}` or `{"show": "resolume"}` does the same as the tap. It answers with the part `wall` of `GET /api/status`:

| Key | Value |
|---|---|
| `wish` | what somebody chose |
| `waits` | `true`: chosen is wall-songs, but its streams have not gone out for long enough |
| `shows` | where the two sources point now; `null` while the switch does not run or cannot make them |
| `resolume`, `ours` | whether both streams of Resolume and both of wall-songs go out; `null` while nobody can say |
| `direct` | `true`: Resolume still has the names of the wall, so the wall takes it directly and there is nothing to switch |
| `receivers` | how many take the texts and what is behind them from there, as NDI counts them: one on the same PC may count as two. `[0, 0]`: the wall does not use the switch |
| `error` | why there are no sources |

The switch itself speaks with the service over the WebSocket `/api/wall/ws`, which is only for this PC, as `/api/wall/leave` is. Its log is `logs\switch.<date>.log`.
