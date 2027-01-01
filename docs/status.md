# What wall-songs says about itself

`GET /api/status` on the port of the page (8940) answers in the form that every service of the rig has: dcontroller's `docs/rig-service-contract.md`, version 2. dcontroller reads it before an event. The page and the icon show the same judgement, which is made in one place, `crates/ws-api/src/troubles.rs`.

| Key | Value |
|---|---|
| `app`, `version`, `contract` | `wall-songs`, its version, `2` |
| `run_id` | another one after every start |
| `machine` | the part `[machine]` of `config.toml`; left out without it |
| `state`, `switchable` | `on` or `off`, and `true`: it can be turned off and on ([`settings.md`](settings.md)) |
| `health` | the weight of the worst trouble, `ok` without one |
| `problems` | every trouble in one Slovak sentence, the worst first |

The same comes every second over the websocket `/api/ws`, and at once when something changes on the wall or in the lights. All other keys are its own state (`engine`, `output`, `backgrounds`, `midi`, `sound`, `presenter`, `songs`, `event`, `https` for the page under its public name, [`https.md`](https.md), `wall` for what the wall shows, [`wall.md`](wall.md), and `lights` for the colour scene and the tempo of the lights, [`songs.md`](songs.md#the-lights-of-the-hall)). How the settings are read and changed is in [`settings.md`](settings.md).

## Troubles

While it is off, there is none: somebody wanted that.

| `health` | What is wrong |
|---|---|
| `bad` | nothing is drawn, also while it starts again after a failure |
| `bad` | it is drawn, but not sent, for example without the NDI runtime |
| `bad` | over the last 10 seconds fewer than 95 % of the set pictures went out (`output.rate`) |
| `bad` | the MIDI port of the notes is not there |
| `bad` | the computer that sends the notes is not connected |
| `warn` | it is just starting; that lasts at least the 10 seconds until the rate of the pictures is known |
| `warn` | somebody chose wall-songs for the wall and it is not fit for it, or the switch of the wall does not work ([`wall.md`](wall.md)) |
| `warn` | nothing goes out over Spout although `config.toml` asks for it, or fewer than 95 % of the pictures ([`spout.md`](spout.md)) |
| `warn` | nobody can say whether that computer is connected: somebody is, over that port, but the name cannot be looked up |
| `warn` | Presenter does not answer |
| `warn` | a song of the nearest event would have no text |
| `warn` | AbleSet does not say which songs the nearest event has, for example `the setlist has no songs` after it was started again. Without any song nobody knows where in a song it is, and the notes lead the texts. Not told while its computer is not connected |
| `warn` | the sung words that AbleSet gives have not been possible for two minutes ([`words.md`](words.md#the-words-in-the-bands-set)) |
| `warn` | the sound that drives the motions cannot come ([`sound.md`](sound.md)) |
| `warn` | somebody wants the real sound of the songs recorded, and it is not |
| `warn` | the songs should change the colours of the lights, and their service does not answer (BlinderKitten closed is no trouble, `lights.closed` says it) |

What a receiver of the stream loses on its side is not known here; NDI tells it only to the receiver.

## The computer that sends the notes

The MIDI port belongs to Bome Network on this PC and is there also when the computer with Ableton is off. So with

```toml
[midi]
from = "foh.example:37000"   # a name or an address
```

wall-songs looks every 2 seconds whether there is an open TCP connection between this PC and that one, with that port on either side; 37000 is the one of Bome Network. Without any connection over that port the computer is not connected, whether its name is known or not. That no note comes is no trouble. Without the key nobody looks, and neither with `listen = false`, which turns the notes off.

Versions before 0.1.5 do not know this key and `[machine]`, and refuse the whole file: write them after the install, and take them out before an older version is started again.

A computer that lost its power says no goodbye: its connection counts until Windows gives up on it.

## A broken `config.toml`

A file that cannot be read when the program starts is told as a picture that is not drawn. Once it can be read, the program ends by itself and its task starts it again within a minute, because only a start takes over everything that is in it, the port of the page too. A broken file cannot come from the page or from dcontroller: they are told what is wrong and nothing changes.
