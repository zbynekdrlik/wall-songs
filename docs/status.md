# What wall-songs says about itself

`GET /api/status` on the port of the page (8940) answers in the form that every service of the rig has: dcontroller's `docs/rig-service-contract.md`, version 2. dcontroller reads it before an event. The page and the icon show the same judgement, which is made in one place, `crates/ws-api/src/troubles.rs`.

| Key | Value |
|---|---|
| `app`, `version`, `contract` | `wall-songs`, its version, `2` |
| `run_id` | another one after every start |
| `machine` | the part `[machine]` of `config.toml`; left out without it |
| `state`, `switchable` | always `on` and `false`: it draws as long as it runs |
| `health` | the weight of the worst trouble, `ok` without one |
| `problems` | every trouble in one Slovak sentence, the worst first |

All other keys are its own state (`engine`, `output`, `midi`, `sound`, `presenter`, `songs`, `event`). The settings, the schema and the sources of the contract are not there yet.

## Troubles

| `health` | What is wrong |
|---|---|
| `bad` | nothing is drawn |
| `bad` | it is drawn, but not sent, for example without the NDI runtime |
| `bad` | over the last 10 seconds fewer than 95 % of the set pictures went out (`output.rate`) |
| `bad` | the MIDI port of the notes is not there |
| `bad` | the computer that sends the notes is not connected |
| `warn` | it is just starting |
| `warn` | nobody can say whether that computer is connected, for example because its name is not known |
| `warn` | Presenter does not answer |
| `warn` | a song of the nearest event would have no text |
| `warn` | the band is not heard ([`sound.md`](sound.md)) |

What a receiver of the stream loses on its side is not known here; NDI tells it only to the receiver.

## The computer that sends the notes

The MIDI port belongs to Bome Network on this PC and is there also when the computer with Ableton is off. So with

```toml
[midi]
from = "foh.example:37000"
```

wall-songs looks every 2 seconds whether there is an open TCP connection between this PC and that one, with that port on either side; 37000 is the one of Bome Network. That no note comes is no trouble. Without the key nobody looks.

A computer that lost its power says no goodbye: its connection counts until Windows gives up on it.
