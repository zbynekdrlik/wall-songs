# How Ableton and Presenter lead the texts

Ableton sends the notes it has always sent to Arena. wall-songs listens to the same MIDI port, `Ableton-FOH`, and never sends anything there. Another port: `port` under `[midi]` in `config.toml`; the beginning of its name is enough. `wall-songs ports` lists the ports of the computer.

On songs-snv they are off (`listen = false`) since 1.1.2027: every song has a [course](songs.md), so the place in AbleSet leads, and Bome Network, over which the notes came, is not there any more (#121). When AbleSet does not answer, a person changes the texts on `/live`.

Whether the computer that sends them is connected at all is watched with `from` ([`status.md`](status.md)).

## What a note means

| Channel | Note n |
|---|---|
| 12 | The song in deck n + 2 |
| 10 | The song in deck n + 102 |
| 14 | Phrase n + 1 of the main track |
| 9 | Phrase n + 1 of the second track |
| 13 | Background n + 1 of the song |
| 1 | Note 69: a tap of the tempo |

Channels count from 1, notes from 0. The number of a phrase is the `number` in its song file, so it is the column of Arena. Other channels are only recorded.

Note 99 on channels 14 and 9 is no phrase: in Arena it brings that track to the front. Ableton sends it with every phrase; here a phrase does that by itself.

A song is in the deck after its number: the note of deck 168 asks for song 167, once that song has a file or slides here. Only a song that is in another deck has a line in `decks.toml`, in the folder with `config.toml`:

```toml
6 = 900
7 = 901
```

When a number is left out in Arena, its decks go on without a gap and every song after it is one deck lower. Each of them needs a line then: without it the note of a song would ask for the one before. An empty deck in place of the missing number keeps the rule.

- The note of a song shows nothing yet: the picture is empty until its first phrase. The same song again changes nothing.
- A phrase starts at the moment its note arrived. The same phrase again starts from its beginning.
- A phrase stays until the next one of its track, or as long as its `beats` say. When both tracks stand in the same place, a phrase also sends away the one of the other track.
- A song with a [course](songs.md#the-course-of-a-song) is led by its place in AbleSet, and the notes of what is in the course do nothing. They lead it again whenever AbleSet does not say where it is.
- A phrase that the song does not have empties its own track, as an empty column does in Arena.
- A released key changes nothing.
- A song without a file, or with a file that has no phrases, has its text from Presenter (below). When Presenter does not have it either, the picture is empty and the page says why.
- Until the first note the `song` of `config.toml` plays by itself, both tracks at once.

All files in `songs` are on the graphics card from the start, so a change of the song costs no picture. A broken file is named on the page and the others play. Changed songs, themes and `decks.toml` are taken over within about two seconds.

## The tempo

At the start of a song Ableton taps its tempo, eight times, one tap a beat, the same way as for Arena. From the fourth tap on the song goes by it: when the band plays 131 beats a minute and the song file says 128, the motions, the beats and the lengths of the phrases run that much faster. The taps give the tempo to a few hundredths of a beat a minute. Half and double taps mean the same tempo.

Without taps the song goes by the `bpm` of its file, and a song of Presenter without a file by 120. The page shows which of the two it is, and says when they are more than three percent apart. The taps are for the song that Ableton named last, so a text that Presenter shows for another song does not go by them.

## Texts from Presenter

The address is in `config.toml`; without it Presenter is not followed. wall-songs only listens there and never changes anything.

```toml
[presenter]
url = "http://presenter.example"
library = "NEW LEVEL"
```

- The slide that is on in Presenter is on here, as a whole and with its line breaks, in the style of the song. A new slide sends the old one away; an empty slide leaves the picture empty.
- A song file with phrases is led by notes, and Presenter's text of that song is not shown unless the operator says so. Every other song is led by Presenter, and phrase notes do nothing for it. A file that has only a style gives its style to the text; one with `led_by = "presenter"` also gives every slide a motion of its own ([`songs.md`](songs.md)).
- Who really does something on the stage leads. The song note of Ableton changes the song at once; Presenter changes it with the first slide of another song that has a text, not by only choosing a presentation.
- While Ableton plays the phrases of a song, a slide of another song waits: it comes on when no note has come for 20 seconds, and the next phrase of Ableton cancels it. So a stray click in Presenter changes nothing during a song, and after it you can go on by hand. If Presenter did take over, the next phrase of Ableton brings its song back.
- Only in `library` does the number of a presentation mean the song with that number here and in Ableton. A presentation of another library is shown too, in the style of the event.
- A slide that is edited while it is on is on again as soon as its new text is prepared.
- The texts of the songs of the nearest event are prepared ahead when `[ableset]` has an address, so their first slide costs no empty picture.
- When Presenter cannot be reached, what is on stays, the page says why, and wall-songs keeps trying.

## Types of animation

A text of Presenter comes as a whole, so its motion is a type: how it comes, what it does while it is on, and how it leaves when the next slide takes its place. The event theme has the list; without one these six are there, the first is the usual one: `Pokojne`, `Zdola`, `Slovo po slove`, `Silno`, `Zľahka`, `Hravo`. They are written in [`assets/types.toml`](../assets/types.toml), and a theme writes its own in the same way.

What counts, from the strongest: the choice on the page `/live` for this song, the choice there for all songs, `type = "Silno"` in the song file, `motion` in the song file, the first type of the theme. The choices are kept in `live.toml` in the folder with `config.toml`; only wall-songs writes that file. The tuned phrases of a song file have motions of their own and no type. When the slides start them (`led_by = "presenter"`), only the choice for this song takes their place; a phrase for which the file says no motion at all follows the choice for all songs too.

## The page of the operator

`http://<the PC>:8940/live` is made for a tablet, and from 1500 points on for the whole window of a PC, as all pages are. It shows the song, its phrases or slides with the one that is on and the next one, and does this:

- A tap on a line puts it on the wall. Ableton and Presenter go on from there as they always do.
- `Animovaný text` or `Presenter` says where the song that is on has its text from, when it has both. The next song starts as it was prepared.
- `Vypnúť text` sends the text away. After `zapnúť` the next phrase or slide is on, not the one that is running; a tap on a line turns the text on too.
- `Čierny obraz` is an opaque black picture. It covers what is under the texts.
- The six types, for this song or for all. What was chosen last counts.
- The picture above it is what wall-songs sends, texts over the background, in the cut of the LED wall. Up to twelve pictures a second come, fewer on a slow line. It is there also while the wall shows Resolume, and says so; the picture of Resolume itself is not seen here.
- `Počúvať sálu` plays the sound of the hall in the browser, only on the address with HTTPS ([`sound.md`](sound.md#listening-from-anywhere)).

A tap goes the same way as a note: it is recorded and can be played again. When the page is closed, the wall goes on.

## A run without Ableton and Presenter

`wall-songs replay notes.txt` plays notes and slides from a file instead of the port and Presenter. `wall-songs still --notes notes.txt --at 5.5 --out picture.png` draws one moment of it, and `wall-songs clip --notes notes.txt --from 0 --to 60 --out pictures` a stretch, from song to song as on the wall.

All three take the sound of the run as well, `--sound band.wav`; the motions then follow it as they do live. It is a WAV file with 32 000 samples a second or more, 16, 24 or 32 bits, any number of channels. Without it they follow a made-up drum on the beats.

Notes and sound start together: second 0 of the WAV is second 0 of the notes, for notes with dates that is the first note. When the recording of the sound began earlier, write its moment before the first note, as a key that is released: `2026-12-22T18:02:05.3Z 16 0 0`. The run then begins there. With `clip --phrase` the phrase starts with the file.

```text
# A line is a time and a note; what follows # is a remark.
0       deck 6      # the song in deck 6
4.5     main 1      # phrase 1 of the main track, 4.5 seconds after the start
1:07.5  second 2    # after a minute and 7.5 seconds
1:10    background 3
1:20    text 163 Radujme sa!\nVeseľme sa!
1:30    text 163
1:40    text -
1:50    at 163 98.5 73  # AbleSet is at beat 98.5 of song 163 and goes on with 73 beats a minute
```

`tap` before a line is the same thing done on the page of the operator: `tap main 3`, `tap second 2`, `tap text 163 Radujme sa!`. The other taps are `tap source presenter`, `tap source notes`, `tap off`, `tap on`, `tap black on`, `tap black off`, `tap type all Silno` and `tap type 163 Silno`; `-` instead of the type takes the choice back.

`at` is the place in the song, from which it goes on until the next such line; `at -` is when AbleSet does not play, `at ?` when it has not answered for twenty seconds, so that nobody knows whether it does; a song goes on by its place until then. The passages and the course [of a song](songs.md) go by it, and nothing else. The service asks AbleSet four times a second and writes a line only when it stops, jumps or changes its tempo.

`text` is a slide of Presenter: the number of its song and its text up to the end of the line. `\n` starts a new line, `\\` is a `\`, and a `#` belongs to the text. Without a text the slide is empty; `text -` means that nothing is chosen in Presenter. A word instead of the number stands for a presentation that is not a song of the band. The texts of the file are prepared before it starts.

The complete example is [`assets/sample/notes.txt`](../assets/sample/notes.txt).

Every note, slide, place and tap that arrives is recorded in `logs/notes.<date>.txt`, with the full date. A note is there as it came: channel, number, velocity; velocity 0 is a released key. After a restart in the middle of a song the service reads there what was on: the song, its tempo, its phrases or the slide, and what the operator tapped go on as if it had not been away, when the last note, tap or new slide is not older than ten minutes. Presenter tells its slide again after every start: when that is the one from before, or an empty one, or none is known from before, it does not count. The line `# start` is where the service started.

```text
2026-12-22T18:02:11.1045123Z 12 4 100  # deck 6
2026-12-22T18:02:14.6045123Z 14 0 90  # main 1
2026-12-22T18:02:14.9045123Z 14 0 0
```

Such a file plays the same way and gives the same pictures, with the types of animation that are chosen now; it starts at its first note, so cut out the part you want to see. Both ways of writing a note work with both kinds of time, but one file has one kind of time.
