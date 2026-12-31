# Settings, off and on

What dcontroller does with every service of the rig, by its `docs/rig-service-contract.md`, version 2. It works the same from a command line on a computer of the local network. An answer with a number from 400 on says why in `{"error": "..."}`, the key first.

This is for programs. A page in a browser can only turn it on, because any page of the internet could be led here: a request that names an `Origin` gets 403 for everything else.

| Request | Answer |
|---|---|
| `GET /api/config` | the settings as JSON, with every key, and their `ETag` |
| `PUT /api/config` | the settings as they are now |
| `GET /api/schema` | what they are called, what they may be, and which can only be read |
| `GET /api/sources` | what there is to choose from: the MIDI ports and the themes; in `errors` which list could not be made and why |
| `PUT /api/state` | the state, as from `GET /api/status` |
| `PUT /api/recording` | until when the real sound of the songs is recorded, in seconds since 1970 ([`sound.md`](sound.md#the-real-sound-of-the-songs)) |

What the wall shows is chosen with `PUT /api/wall` ([`wall.md`](wall.md)).

## Change a setting

```sh
curl -si http://songs:8940/api/config > now          # the ETag is among the first lines
curl -s  http://songs:8940/api/config > config.json  # change what you want in it
curl -s  -X PUT -H 'If-Match: "<the ETag>"' -d @config.json http://songs:8940/api/config
```

- The whole configuration goes back, not a part: a missing key is refused, so that nothing is reset by a mistake.
- `If-Match` names the settings that were read. When somebody has changed them meanwhile, also in the file, the answer is 412: read them again. Without it 428.
- It lands in `config.toml`, where only the changed values are touched; the remarks and the order stay. Only a list that changes is written anew, and the remarks inside it go. The log says who changed what.
- The picture starts again with the new settings, which takes a second or two of the wall. A change of `sound` or `machine` alone does not touch the picture.
- When it does not start again, the answer is 500 and the new settings are in the file. It is tried again every 5 seconds until it works or somebody turns it off, and the page says why it does not.
- `[backgrounds]` is the second stream, with what is behind the texts: `name` of its NDI source and `folders` with the loops and photos. Without a folder there is no second stream. The files are found by their names in all the folders and those inside them; each is looked at once, for the pictures on the page.
- `[spout]` sends the same two pictures to a Resolume on this computer ([`spout.md`](spout.md)). `null` in its place turns it off.
- `port`, `tls`, `ndi.runtime`, `wall.start`, `backgrounds.folders` and `ai.address` are changed only in the file: the first two would take the page away, the next two are programs that are run, the fifth leads anywhere on the computer, and the key of the AI goes to the last. `song` and `theme` are files in the folder of wall-songs.

A change that somebody writes into the file by hand is taken over when wall-songs is turned off and on, or with the next change over the network; `port` and `tls` when the program starts.

The installer gives the users of the PC the right to change `config.toml`, because the service has no administrator rights. When an administrator puts another file in its place, that right can be gone and a change gets 500; the next `install.ps1` gives it again.

## Off and on

```sh
curl -s -X PUT -d '{"state": "off"}' http://songs:8940/api/state
curl -s -X PUT -d '{"state": "on"}'  http://songs:8940/api/state
```

Off gives everything back: the graphics card, the NDI stream, the MIDI port, the connections to AbleSet and Presenter, and the Dante device. Only the page and this stay. It is for a test that needs the card, not for an event, so the page has no button for it; it has one for on.

- It is off until somebody turns it on, also after a restart of the program or the computer, and an update leaves it so. It is kept in `state.json` beside `config.toml`; without the file it is on.
- The answer comes when it is done, after a picture that an AI may be drawing just then. Only the Dante device goes a second or two later: it belongs to a program of its own, which looks once a second. While one change is being made, another one gets 409.
- On with a `config.toml` that cannot be read is refused with the reason, and it stays off.
- While it is off, an AI is told so when it asks for a picture, the event or the list of songs: it draws on the same card, and nobody follows the event.
- The page for preparation still opens and saves songs then; its film waits until somebody turns it on.
- `wall-songs replay` plays also in a folder that is off.
- Versions before 0.1.6 do not know off. After a way back to one of them it draws, and the next update finds `state.json` and is off as before: turn it on before you go back.
