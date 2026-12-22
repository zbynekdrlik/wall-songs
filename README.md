# wall-songs

LED-wall visuals for the live band during songs on the SNV **songs PC**: transitions, audio- and tempo-reactive effects, text effects and song lyrics. It replaces the Resolume set-up the team calls "resolume songs".

Today it is the foundation: a service draws the lyrics of one song (a built-in sample of a public-domain carol) and sends them as the NDI stream `TXT`, 1920 × 1080, 60 pictures a second, with a transparent background. Project rules for contributors and agents: `CLAUDE.md`.

## Install on Windows

1. Install [NDI 6 Runtime](https://ndi.video). Without it wall-songs draws, but sends nothing and says so.
2. Unpack the artefact `wall-songs-windows` of a green CI run and run `install.ps1` as administrator. It registers the engine and the icon next to the clock for the user who is logged on, waits until the engine draws, and starts the version before again when it does not.
3. The page is at `http://<the PC>:8940/`, the state for programs at `/api/status`.

Everything is in `C:\ProgramData\wall-songs`:

| What | Where |
|---|---|
| Configuration, every key explained | `config.toml` |
| Fonts for the styles (`.ttf`, `.otf`) | `fonts\` |
| Logs of the engine, the watchdog and the installer | `logs\` |
| The current version and the one before it | `app\<version>\` |

A change of the configuration, the song or the fonts is read when the engine starts. To go back a version, run `install.ps1 -Source C:\ProgramData\wall-songs\app\<version>`. `uninstall.ps1` stops everything and removes the tasks; the folder stays.

## Songs

How a song, its style and its motions are written: [`docs/songs.md`](docs/songs.md).

## A picture for a file

`wall-songs still --at 2.5 --out picture.png` draws the picture 2.5 seconds after the start of the song, with the same code as the stream.

## Licences

NDI® is a registered trademark of Vizrt NDI AB ([ndi.video](https://ndi.video)). The fonts Anton and Big Shoulders are under the SIL Open Font License, see `assets/fonts`.
