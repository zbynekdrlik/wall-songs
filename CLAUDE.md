# wall-songs — Project Instructions

## What this project is
wall-songs makes the LED wall visuals for the live band during songs on the SNV **songs PC** (a separate Windows computer; its own Resolume, "resolume songs", is off by default).

Scope (owner, 21.11.2026): visuals on the LED wall during songs, with transitions, reactions to audio and tempo, text effects and the song lyrics.

Vision (owner, 24.11.2026, zbynekdrlik/wall-songs#1): a state-of-the-art, **AI-first** solution optimised for our goal: high-quality dynamic visuals tied to the song and its dynamics, which ANY operator can run without special skills. Resolume has a million manual features nobody can learn, and its results are poor against what we want.

Owner decisions of 24.11.2026 (all on zbynekdrlik/wall-songs#1):
- The value is made in PREPARATION, not live. First focus: lyric texts with dynamic effects tied to the song's dynamics, position, tempo and sound.
- TWO kinds of text, both first-class (owner, 22.12.2026): (1) text from Presenter, taken as a whole, with one type of animation applied; (2) animated texts tuned in great detail, stored in wall-songs per song and phrase, as the lyric clips are in resolume songs today. Never propose replacing (2) by automatic styling of (1).
- The songs of the nearest event in AbleSet must ALWAYS be prepared (owner, 22.12.2026). Take the songs and their order from there; never ask him which song.
- Style is separate from content: a change of the event or wall style is made once and applies to every song.
- Authoring is MCP / AI-first, not a complicated operator UI.
- The engine runs without any UI connected; the UI is a web page.
- Multiplatform, Windows first. The PC moves to Linux once wall-songs has replaced Resolume there. Rust is preferred where a good option exists.
- 22.12.2026: he paused the project because it did not feel like a real replacement of Resolume songs. Lead with a concrete proposal he can see, not with technology questions.

## What it is NOT (owner corrections, 21.11. and 24.11.2026)
- Not another Resolume and not a feature-for-feature replacement of it: no decks / layers / clips / parameter panels, no migration of the old composition. Never frame a design question as "which Resolume mode first".
- Output is NDI streams to resolume bridge, which drives the LED wall, and since 1.10.0 the same pictures over Spout for a Resolume on the same computer (`docs/spout.md`, off until `[spout]` is in `config.toml`).
- Not songplayer. songplayer is only a CG player of YouTube videos.
- Not the other Resolume ("resolume bridge") on the SNV bridge PC, which wall-bridge may replace later. Sermon visuals stay on that other Resolume.
- wall-bridge is the sibling LED-wall project; the two stay separate projects.

## Stack

House stack (`~/.claude/rules/house-stack.md`, zbynekdrlik/airuleset#1333): read it before choosing any technology. Another technology only with an owner-approved `<!-- airuleset:stack-exception <what> — <owner ref> -->` here, one per technology.

| Layer | Applies when | Technology |
|---|---|---|
| Workspace | every app | the current row of `~/.claude/rules/house-stack.md` |
| Service | an app that runs as a service or serves a UI / API (not a CLI or library) | the current row of `~/.claude/rules/house-stack.md` |
| Web UI | an app with a UI | the current row of `~/.claude/rules/house-stack.md` |
| Tray | a desktop app (Windows or Linux) | the current row of `~/.claude/rules/house-stack.md` |
| Graphics engine | a Windows app that renders video | the current row of `~/.claude/rules/house-stack.md` |
| Windows build | a Windows app | the current row of `~/.claude/rules/house-stack.md` |
| Install | a Windows desktop app with a UI or video | the current row of `~/.claude/rules/house-stack.md` |

wall-songs: EVERY row applies (a Windows desktop app with a UI that renders video for the LED wall). Owner 21.11.2026: "musi to byt podobny projekt ako ine nase rust projekty, web rozhranie, ikonka dole v tray, vykony nizkolatencny graficky engine", and the stack "musi byt stale otvoreny aby sa rozvijal k lepsim verziam": a clearly better option for a layer goes through the rule's Stack evolution section (proposal with evidence, the owner decides), never a silent switch and never a silent weaker choice. Use each row's CURRENT version from the rule, never a reference project's older pin.

Approved deviation: the graphics engine is wgpu, because Direct3D 11 does not exist on Linux, the final platform (design version 2 on #1).
<!-- airuleset:stack-exception wgpu — zbynekdrlik/wall-songs#1 -->

## Facts about the site (read 22.12.2026)
- Song number is the key everywhere: Resolume deck `NNN` = Presenter library `NEW LEVEL` song `NNN ...` = AbleSet song `NNN ...`.
- AbleSet serves the setlist with every song's sections (`children`: name, start in beats, duration) at `GET /api/setlist` on its host; the numeric tempo is often 0 there, the song name carries it (`{A 127 4/4}`).
- The event in AbleSet = the entries with `internalMeta.skipped == false` in the top block of the setlist, from `MODE GO LIVE 1 !!!` to `MODE REC STOP`. The operator leaves songs out by that flag, they stay in the block. Every other song of the set follows the block. There is no event date in the API.
- Playing or not, tempo and position in AbleSet: `GET /api/global/status`.
- Each song has its own font in Arena today, so style has three levels: event theme, song style, lock on one phrase.
- Ableton triggers Arena by MIDI notes (Arena preset `Nl songs`, port `Ableton-FOH`): the song on channel 12 (note n = deck n+2 in deck order) and channel 10 (note n = deck n+102); the phrase = column n+1 on channel 14 (text layers 8 and 9 of the UI) and channel 9 (text layer 10). Backgrounds: channel 13; layer 7: channel 15.
- The tuned lyric clips are shorter phrases than Presenter's slides (song 143: 33 clips, 18 different slides).
- The lights (BlinderKitten, same PC) take colour from the NDI source `SONGS-SNV (Arena - BG)`: replacing that source needs their change too.
- Sound (owner, 23.12.2026, #8): the band's own track for driving visuals in Ableton (`AUDIO FFT`, on Dante `FFT RESOLUME L/R`) drives the motions, where the band chooses, cuts and shapes what moves. It has no clips for most songs yet, and in those the drums group (`DRUMS IEM L/R`) does (#88). Silence is never a fault. Recordings for the owner get the real sound of the song (`REPRO 0dB` = `PA 0DB L/R`, #14), never the drums alone. Arena takes `FFT RESOLUME` from dasio, our Dante sound card on that PC; wall-songs has its own device with `dlink` (zbynekdrlik/dstack), in a program of its own, `wall-songs-ears` (`docs/sound.md`).
- The Dante network of the songs PC is closed: only programs on dstack's list may use it, by their whole path (zbynekdrlik/dstack#629), others get error 10013. That is why the ears stay at `<root>\ears\` in every version. Names and patches of Dante devices come from dcontroller, never from here.
- The owner calls it an MVP: a small first version on the final stack.

## Other projects on the songs PC
- **Playing a song in Ableton outside an event:** ask the fohmixer session over peer, every time (owner, 22.12.2026). It guards the hall. Never start it from here and never ask the owner. wall-songs only reads AbleSet (`GET`) and Ableton. Whatever would play or change something there first takes the lock `band-live` of dcontroller (`POST https://dcontroller.newlevel.media/api/locks/take`, the contract is in `docs/work-locks.md` of zbynekdrlik/dcontroller), reads it before each step and gives it back at the end, also after a failure. The sound engineer comes first. No answer is never "free" (owner, 28.12.2026, #80).
- **The Arena that runs on songs-snv is the one of the LED wall** (31.12.2026, zbynekdrlik/dcontroller#464). The session `resolume` keeps it: don't touch it. Only one Arena runs there, so Resolume songs cannot be opened beside it, and `[wall] resolume = false` tells wall-songs so (#115). The wall shows wall-songs only while that Arena stands in its scene `Chvaly` (`ytfast` is SongPlayer's and lies over the songs; dcontroller switches it): `cargo run --release -p ws-ndi --example watch -- "Arena - bridge" 1 wall.png` shows what really goes to the wall. What follows about Resolume songs holds when that Arena is gone.
- **songs-snv with Resolume songs is ours** (owner, 24.12.2026, #23): save, restart and change it from here. wall-bridge and songplayer look after the PC of Resolume bridge only. It is **off by default** (owner, 28.12.2026, #68) and runs only as the way back or while songs are prepared; it no longer starts with the PC. Start it only by its shortcut `C:\ProgramData\wall-songs\Resolume songs.lnk` through `explorer.exe` (the tap on Resolume does that): started from the shell of remoteos it gets the realtime class, and closing it then hung all of Windows for ten minutes. Started like that it never hung Windows, but once in eight closes its process stayed without a window: when `NL Songs composition.avc` has the time of the close, end it with `Stop-Process -Force` (25.12.2026, zbynekdrlik/dasio#351). Before dasio 1.0.23 an end of Resolume, above all one by force, can leave Windows unable to start or end any program: dasio's sound thread and the ending Resolume wait for each other (28.12.2026, same ticket). Then end `dasio-songs-snv.exe` with `KillProcess` of the fleet, which starts no program; dasio is back after 4 s, no restart is needed. Its question at the close (`Quit`, `Save & Quit`) takes no key from a script, but a `Click` of the fleet at the place that `Snapshot` shows for the button (behind another window it is not seen: `SetWindowPos` with topmost brings `Quit!` up, 31.12.2026); Ctrl+S with its window in front saves. After a start it sends empty pictures until the next song begins in Ableton. To the owner a PC always has its name.
- **Before a restart, a driver, a Windows setting, an install or a measurement on that PC:** tell the dasio session. It keeps the PC's Windows settings and sets changed ones back within 10 minutes. Whether a song plays says only `isPlaying` of AbleSet: wall-songs hears the drums, and songs have parts without them (an install of 26.12.2026 came into the end of song 160).
- **Before the owner sees the output of a song:** both outputs, `Arena - TXT` and `TXT`, are recorded at once while the song plays and compared; ours has to be at least usable against Resolume's (owner, 22.12.2026, #4). `cargo run --release -p ws-ndi --example both` records them (on dev1 with `NDI_RUNTIME_DIR_V6=/usr/lib/ndi`); on the PC those of Resolume are called `Arena - Resolume TXT` and `Arena - Resolume BG` now. While all four are recorded, a heavy background fills the network and the wall itself loses pictures (010, 29.12.2026): whether the wall runs smoothly is seen in the log without the recorder.

## Build and test
- Linux needs `libasound2-dev` for the MIDI input (`midir`), and `libgtk-3-dev` and `libayatana-appindicator3-dev` for the icon.
- The service embeds the page, so `crates/ws-ui/dist` must exist before anything that builds `ws-server`: `cd crates/ws-ui && trunk build --release`. wgpu 31 needs a newer `wasm-bindgen` than the 0.2.117 installed on dev1; Trunk then downloads the matching tool into its cache (`XDG_CACHE_HOME` says where).
- Tests: `cargo nextest run --workspace`. They draw on whatever graphics card there is; without one a software card is enough (lavapipe on Linux, WARP on Windows). Browser: `cargo build -p ws-server && cd e2e && npm ci && npx playwright test`.
- `crates/ws-ui/tests/dom.rs` is not in the workspace run, CI finds it first: `cargo test -p ws-ui --target wasm32-unknown-unknown --test dom` with `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER` (wasm-bindgen-test-runner of the version in ci.yml) and `CHROMEDRIVER` (of the installed Chrome). Run it after every change of the page or of `troubles.rs`.
- Tests of the Dante device run on the loopback only: `.cargo/config.toml` sets `DSTACK_TEST_LOOPBACK`. Never start `wall-songs-ears` with a real network card on dev1; it would appear in the Dante network.
- NDI is not in CI (its runtime may not be redistributed there). The stream itself is checked by hand with `cargo run --release -p ws-ndi --example watch -- TXT 60 picture.png`: it receives the stream, measures the gaps and saves one picture. On dev1 the runtime is in `/usr/lib/ndi` (`NDI_RUNTIME_DIR_V6`); limit NDI to 127.0.0.1 with an `ndi-config.v1.json` (`NDI_CONFIG_DIR`) so that the test stream does not appear in the network of the site.
- The CI makes a bundle for Linux too (`wall-songs-linux`) and installs it there for real (`installer/linux/tests/real-install.sh`). Never run `install.sh` on dev1: it is a shared computer.
- On songs-snv install the bundle of the CI's Windows job: `gh run download <run> -n wall-songs-windows`. dev1 cannot build the service for Windows any more: `spout-out` has C++ in it and there is no compiler for it.
- Graphics, NDI and frame times are tried on the songs PC, also before a merge (owner, 22.12.2026, on #3); dev1 only compiles and runs the tests on the software card.
- After every install on songs-snv: `e2e/deployed.mjs`, directly, with its own certificate and from the internet ([`docs/https.md`](docs/https.md#check-it-after-an-install)).
- The drafts of the AI cost money (`docs/prepare.md` has the price of each kind). A trial that asks for more than about 1 dollar says its price on the ticket before it runs (owner, 1.1.2027, through airuleset, #132).
- Song texts of the band never go into the repo or into tests: public-domain samples only. The real `decks.toml` stays out as well.
- Songs, phrases, their notes and their sound without Ableton: `wall-songs replay notes.txt --sound band.wav`, `still` or `clip` with `--notes` and `--sound` (`docs/notes.md`). Recordings of the band stay out of the repo, as the song texts do. The service records every note it hears in `logs/notes.<date>.txt`, which plays the same way.

## Branches
Two-branch workflow: `dev` for work, `main` for releases, PR dev → main.

## Playbook router
- Anything about the look of a song (a new song, texts, fonts, colours, backgrounds, motions): skill `song-design` first. It has the rules of the owner and the designer and a script that checks them.
