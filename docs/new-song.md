# A new song, from the setlist to the wall

wall-songs finds the songs of the next event in AbleSet by itself, and shows a song that nobody prepared from its slides in Presenter. Once an hour `scripts/new_songs.py` opens a ticket for every song that lacks more than that. This is how such a ticket is worked. A person begins a song on the page instead, with `Pripraviť zo slajdov` ([`prepare.md`](prepare.md)); then it has a file and gets no ticket. No text of the band goes into the ticket or the repository.

## 1. Read the texts, and see who starts them

- `event` over MCP says what the song lacks, `slides` gives its slides, `guide` how a song file is written.
- Does Ableton send notes for its phrases? Look into `logs\notes.<date>.txt` on the songs PC after the song was played: after its note on channel 12 or 10 come phrase notes on channels 14 and 9, or none ([`notes.md`](notes.md)).
- **With phrase notes:** note n is `number = n + 1`. The texts are those of the clips in Arena's deck, column by column, shorter than the slides.
- **Without them:** `led_by = "presenter"`, one `[[main]]` for every different slide ([`songs.md`](songs.md)).
- **Both need the note of the song.** It takes the last slide of the song before away and brings the tempo that Ableton taps. It finds the song by its number; only a song in another deck needs a line in `decks.toml` ([`notes.md`](notes.md)).

## 2. Write it

- The tempo is the first number in the braces of its name in AbleSet; `event` gives it as `bpm`.
- The style of the event comes from the theme. The song gets only what makes it different: its font, its colour.
- The skill `song-design` has the rules of the look (one loop for the whole song, colours from the background, size, font) and the check that finds what breaks them. They go before everything here.
- The motion follows the song, not the list of motions. A slow song: the whole text brightens at once and fades slowly. A fast one: the words grow quickly in their own place. The words never jump with the drums, the background does (`pulse`), and a chorus has the same loop with more light. Where the song comes back quiet it gets a passage (`[[part]]`).
- Words carry the picture: a lane on one word (`only`) does what the word says. "Empty" loses its fill and keeps its line, "blood" turns red, "you open" opens.
- The drums are silent for long parts of many songs. Every phrase needs a motion that lives by itself next to those that hit (`breathe`, `drift`, `float`), or it stands still there.
- Look at every phrase of the draft: `draw_phrase` for how it reads, `draw_row` for how it comes and leaves. A line that is too long for the wall is broken by hand. With `led_by = "presenter"` the wall has the lines of the slide: copy the text as `slides` gives it, and break a long line in Presenter.

## 3. Let it run

- Was a type of animation chosen for this song on `/live` while it had only slides? Take it back there: it goes before the tuned phrases.
- `write_song` saves it, and it is on the stream within seconds. Before the stream is on the wall that disturbs nobody; afterwards only when the song is not being played.
- Playing a song in Ableton outside an event: the rule is in `CLAUDE.md`.
- On the songs PC the Arena of the LED wall has to be closed first, because only one runs there: ask the session `resolume` for a time without an event, and set `[wall] resolume = true` meanwhile ([`wall.md`](wall.md#when-resolume-on-this-pc-is-not-for-the-songs)).
- Resolume songs is off by default: start it for this with the tap on the page ([`wall.md`](wall.md#the-tap-that-starts-resolume)), take the wall back to wall-songs, and save and close it afterwards.
- Record both outputs of the songs PC at the same time, `Arena - Resolume TXT` and `TXT`, and lay them side by side at the same moments. Ours has to be at least usable against Arena's: the text is there when it is sung, it can be read, it moves with the band, nothing is cut off.
- `GET /api/status` before and after: no late and no dropped picture.
- The recordings stay out of the repository. The tools for them are on dev1, in `~/.claude/work-products/wall-songs-event/compare`.

- Is there a recording with the singers? Then `Časovať texty podľa spevu` on the timeline of the song sets the texts to where they are sung, and nobody places notes for it by hand ([`words.md`](words.md)). Look at those that it marks as unsure.

## 4. The owner's approval

A preview is one short video with the sound of the song: its loudest and its quietest part, Arena above and wall-songs below. It is sent as a link, with one question: is it good like this. What the owner says goes on the ticket; the ticket is closed with the approval.

## The hourly check

On dev1 it is a timer of the user, `wall-songs-new-songs.timer`. It starts `scripts/new_songs.py` of the checkout with the address of the songs PC; the address is only in the unit. The unit sets `PATH` so that it finds the `gh` of `~/.local/bin`, which logs in. A song gets one ticket in its life: closed without an animated text it means that the slides are enough.

```sh
systemctl --user list-timers wall-songs-new-songs.timer
journalctl --user -u wall-songs-new-songs.service
```
