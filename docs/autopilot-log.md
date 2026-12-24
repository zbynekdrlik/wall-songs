# What the autopilot merged

One line a ticket and pull request, the newest at the end.

| Date | Ticket | Pull request | Version | What |
|---|---|---|---|---|
| 22.12.2026 | #3 foundation | #7 | 0.1.2 | The engine draws on the graphics card and sends the picture over NDI, installed with tasks and a tray icon |
| 22.12.2026 | #4 animated texts | #9 | 0.1.3 | Phrases tuned in song files, led by Ableton's notes and its tempo; the ticket stays open for the look of the songs |
| 23.12.2026 | #5 event and tools for an AI | #10 | 0.1.5 | The page lists the songs of the nearest event in AbleSet and says how ready each one is; an AI writes and looks at songs over MCP |
| 23.12.2026 | #6 texts of Presenter | #10 | 0.1.5 | A slide of Presenter is shown as a whole with one of six types of animation; `/live` is the page of the operator |
| 23.12.2026 | #11 status for the rig | #10 | 0.1.5 | `/api/status` says in the form of the rig what is wrong, also when the computer with Ableton is not connected or the stream is too slow |
| 23.12.2026 | #8 sound of the band | #10 | 0.1.5 | The motions follow the band from Ableton: a program of its own is the Dante device and tells the service loudness, bass drum, snare and mood; the page says whether the band is heard. Real song: `measure` in `docs/sound.md` |
| 23.12.2026 | #4 page for preparation | #12 | 0.1.7 | A person sees a phrase as a film, moves and stretches its motions on a timeline and saves the song with all remarks in it: `/prepare`, `docs/prepare.md` |
| 23.12.2026 | #3 settings, off and on | #12 | 0.1.7 | dcontroller reads and changes the settings and turns wall-songs off and on while the page stays; off gives back the drawing, the stream and the Dante device. Tests: `crates/ws-server/tests/service/contract.rs`, `e2e/tests/switch.spec.ts`, `while_it_is_off_there_is_no_device`. By hand on dev1 with the NDI runtime: no stream while off, back after on, each change in half a second on the software card. A real graphics card and a real MIDI port: not tried yet |
| 23.12.2026 | #5 songs of the event | #12 | 0.1.7 | A song without notes in the Ableton set can have tuned phrases too: `led_by = "presenter"`, started by its slides. Every hour a song of the event that nobody has prepared gets a ticket (`scripts/new_songs.py`), worked by `docs/new-song.md` |
| 23.12.2026 | #8 songs tuned with the drums | #12 | 0.1.7 | A text lives on where the drums are silent (`breathe`); the five songs of the event are tuned with the recorded drums and none of their phrases stands still any more |
| 24.12.2026 | #18 HTTPS | #19 | 0.1.9 | With `[tls]` in `config.toml` the page is served over HTTPS on port 443 under its public name too, with a certificate of Let's Encrypt that renews itself; how that goes stands in `https` of `/api/status` (`docs/https.md`). Tests: `crates/ws-https`, `crates/ws-server/tests/service/https.rs`. With the real Let's Encrypt and on the songs PC: not tried yet |
