# wall-songs

LED-wall visuals for the live band during songs on the SNV **songs PC**: transitions, audio- and tempo-reactive effects, text effects and song lyrics. It replaces the Resolume set-up the team calls "resolume songs".

A service draws the lyrics, moved by the notes of Ableton, the slides of Presenter and the sound of the band, and sends them as the NDI stream `TXT`, 1920 × 1080, 60 pictures a second, with a transparent background. Project rules for contributors and agents: `CLAUDE.md`.

## Install on Windows

1. Install [NDI 6 Runtime](https://ndi.video). Without it wall-songs draws, but sends nothing and says so.
2. Unpack the artefact `wall-songs-windows` of a green CI run and run `install.ps1` as administrator. It registers the engine and the icon next to the clock for the user who is logged on, waits until the engine draws, and starts the version before again when it does not. The scripts are `wstack-install` of [wstack](https://github.com/zbynekdrlik/wstack), which explains what they do; what there is to install says [`installer/app.ps1`](installer/app.ps1).
3. The page is at `http://<the PC>:8940/`, the state for programs at `/api/status` ([`docs/status.md`](docs/status.md)). The settings can be changed and wall-songs turned off and on while it runs, from dcontroller too ([`docs/settings.md`](docs/settings.md)). After a logon the PC opens `/live` for the operator by itself, in a window in front of Resolume; who closes it gets it back from the icon. `/live` is for a tablet too: the texts of the song, and the types of animation ([`docs/notes.md`](docs/notes.md)), and with one tap the wall shows Resolume or wall-songs ([`docs/wall.md`](docs/wall.md)). With a name of the internet in `config.toml` the page is there over HTTPS too ([`docs/https.md`](docs/https.md)).

Everything is in `C:\ProgramData\wall-songs`:

| What | Where |
|---|---|
| Configuration, every key explained | `config.toml` |
| Fonts for the styles (`.ttf`, `.otf`) | `fonts\` |
| Logs of the programs and the installer | `logs\` |
| The current version and the one before it | `app\<version>\` |
| The program that listens to the band ([`docs/sound.md`](docs/sound.md)) | `ears\` |
| Outside of it, for each user: the log of the icon and what the browser of the operator's window keeps | `%LOCALAPPDATA%\wall-songs\` |
| The certificate of the public name and the token for it, sealed ([`docs/https.md`](docs/https.md)) | `tls\` |

What somebody writes into `config.toml` and new fonts are taken over when wall-songs starts or is turned off and on; changed songs, themes and decks are taken over while it runs. To go back a version, run the `install.ps1` in `C:\ProgramData\wall-songs\app\<version>`; a version from before the ears does not know the part `[sound]` of `config.toml`, so put a `#` before its lines first, one from before 0.1.6 does not know that wall-songs can be off ([`docs/settings.md`](docs/settings.md)), one from before 0.1.7 cannot read a song file with `led_by`, one from before 0.1.8 does not know `record` in `[sound]` and the part `[tls]`, and one from before 0.1.12 does not know `[wall]` and has no switch: give the two screens of Resolume their old names first and start it again, while the switch still runs, or the wall gets nothing from Resolume ([`docs/wall.md`](docs/wall.md)). A theme with `[wall]`, the size of the LED wall, is refused before 1.1.0, and `start` in `[wall]` of `config.toml` before 1.5.0, `[lights]` there as well as `lights` in the song files before 1.6.0, `[spout]` before 1.10.0, and `resolume` in `[wall]` before 1.10.1: take them away first. `uninstall.ps1` stops everything and removes the tasks; the folder stays. If the two screens of Resolume had been renamed, give them their old names before it, not after it, as `docs/wall.md` says.

## Install on Linux

1. The packages (names of Ubuntu and Debian): `libasound2`, `libgtk-3-0`, `libayatana-appindicator3-1`, `curl`, `python3`, and the Vulkan driver of the graphics card.
2. The library of [NDI 6](https://ndi.video) in `/usr/lib/ndi`. Without it wall-songs draws, but sends nothing and says so.
3. Unpack `wall-songs-linux.tar.gz` of a green CI run and run `sudo ./install.sh`. Everything runs for whoever calls `sudo`, or for the one in `--user`; the next installs keep that user. The rest is as on Windows: it waits until the engine draws, and starts the version before again when it does not.

| What | Where |
|---|---|
| Configuration, songs, themes, fonts, logs, certificate | `/var/lib/wall-songs`, the same files as on Windows |
| The programs of the current version and the one before it | `/opt/wall-songs/app/<version>`, `/opt/wall-songs/ears` |
| The services | `wall-songs`, `wall-songs-ears`, `wall-songs-switch`: they start with the computer, before anybody logs on, and again whenever they end |
| The icon, its log and what the browser of the operator's window keeps | started by each logon (`/etc/xdg/autostart`), `~/.local/share/wall-songs` |

`sudo /opt/wall-songs/app/<version>/install.sh` goes back a version, and `uninstall.sh` beside it takes everything away but `/var/lib/wall-songs`. An icon that runs during an update is replaced at the next logon.

To bring the folder of a Windows PC, copy it to `/var/lib/wall-songs` before the install, all but `app`, `ears`, `tls`, `ndi` and `*.ps1`, and give it to the user: `ears` has the name and the patches of the old Dante device, and what is in `tls` is sealed for the user of that PC, so the token of Cloudflare and the key of the AI are given again ([`docs/https.md`](docs/https.md)). The names in `config.toml` that belong to the PC, above all the network card of `[sound]`, are other ones on Linux.

## Songs

How a song, its style and its motions are written: [`docs/songs.md`](docs/songs.md).

Which library sends the pictures, and into which network: [`docs/ndi.md`](docs/ndi.md). The same pictures for a Resolume on this computer: [`docs/spout.md`](docs/spout.md).

The page `/prepare` shows a phrase as a film and its motions on a timeline, where a person moves them by hand. For the motions, the look of the letters and the backgrounds they can say how it should feel and choose from drafts of an AI: [`docs/prepare.md`](docs/prepare.md).

## The next event

With the addresses of AbleSet and Presenter in `config.toml` the page lists the songs that the band plays next, in their order, and says for each of them what would be on the wall. It is an alarm when a song has no text at all, when its file cannot be used, or when nobody can say because Presenter does not give its slides. The others are a hint for whoever prepares the songs: a song that has no animated text yet is shown from its slides, and one whose words differ from the slides may have a mistake on either side.

The event is what is switched on in AbleSet between `MODE GO LIVE 1 !!!` and `MODE REC STOP`. wall-songs only reads there and in Presenter; it never writes and never starts anything.

A song that nobody has prepared gets a ticket by itself. How it is worked: [`docs/new-song.md`](docs/new-song.md).

## Tools for an AI

An AI prepares the songs over the Model Context Protocol, at the same address as the page:

```sh
claude mcp add --transport http wall-songs http://<the PC>:8940/mcp
```

They have no login and write what the wall shows, so they answer only in the network of the site: under an address, a name without a dot, or one that ends in `.lan` or `.local`. Under a public name `/mcp` is not there.

| Tool | |
|---|---|
| `event` | The songs of the next event and what each of them lacks |
| `slides` | The slides of Presenter for a song of the event, the texts a new song file starts from |
| `songs`, `read_song` | The song files; `read_song` also gives the versions before |
| `guide` | How a song file is written, with an example and all motions |
| `draw_phrase`, `draw_row` | A phrase at one moment, or its motion as a row of pictures; also of a draft that is not saved |
| `write_song` | Saves a song that can be drawn |
| `loops`, `show_loops`, `draw_background` | What a background can be made of, and how it looks |
| `lights` | The colour scenes of the lights in the hall that can begin with a background |

A saved song is on the wall within seconds, also while it is being played. So the owner sees the pictures first. The version before stays beside it in `songs\` as `900.toml.<time>`; to go back, read it and write it again. There is no login, so everybody in the network of the PC can use the tools; web pages cannot, they are refused.

## Pictures for a file

`wall-songs still --at 2.5 --out picture.png` draws the picture 2.5 seconds after the start of the song, with the same code as the stream.

`wall-songs clip` draws a motion as numbered pictures, as it looks on a black wall:

```sh
wall-songs clip --phrase 5 --out pictures                      # one phrase of the song, alone
wall-songs clip --second 2 --out pictures                      # one of the second track
wall-songs clip --from 12 --to 20.5 --out pictures             # everything between two times
wall-songs clip --song 900.toml --phrase 5 --fps 10 --width 640 --out pictures
```

`--phrase` takes the number the phrase has in the song file, and the folder must be empty or new. Without `--song`, `--fps` and `--width` the clip is the song, the rate and the size of `config.toml`. The sound is a drum on every beat, as when the song plays by itself.

With `--out -` the pictures go to the standard output instead, raw (RGBA, 8 bits). For a video:

```sh
wall-songs clip --phrase 5 --width 1280 --fps 60 --out - |
  ffmpeg -f rawvideo -pixel_format rgba -video_size 1280x720 -framerate 60 -i - -pix_fmt yuv420p phrase-5.mp4
```

## Licences

NDI® is a registered trademark of Vizrt NDI AB ([ndi.video](https://ndi.video)). The fonts Anton and Big Shoulders are under the SIL Open Font License, see `assets/fonts`. The films of the page for preparation are written with [`jpeg-encoder`](https://github.com/vstroebel/jpeg-encoder): this software is based in part on the work of the Independent JPEG Group.
