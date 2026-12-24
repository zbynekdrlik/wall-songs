# Preparing a song by hand

An AI writes the songs; the page `/prepare` is for the last touch by a person. Nobody needs to know the song file for it: the phrase is seen moving, and its motions are blocks that a finger or a mouse drags. A link to it is on the first page.

`/prepare` lists the songs of the nearest event in their order, then all others, each with what it still lacks. `/prepare/<number>` opens one:

| Part | What it does |
|---|---|
| Phrases | Both tracks by their numbers, with the length and the motions. A tap chooses one; those of the second track stand further to the right |
| Film | The chosen phrase drawn by the same engine as the wall, 25 small pictures a second, 10 seconds at most, again and again. It moves by the sound of the song when there is a [recording](#the-sound-of-a-phrase) of it, else by a made-up drum |
| Text | The words of the phrase |
| Timeline | One block for each motion, in beats. The red line is where the film is, the yellow one is the end of the phrase |

## The timeline

| Dragged | What changes in the file |
|---|---|
| A block | `delay`: when the motion begins |
| The end of a block that comes (blue) | `speed`, and `delay` when the motion would begin somewhere else without that |
| The beginning of a block that leaves (brown) | `speed`; such a motion counts from the end of the phrase, so it has no `delay` |
| The yellow line | `beats` of the phrase |

Everything stops at quarters of a beat. A green block lasts to the end of the phrase, because the motion repeats or follows the band; one that only follows the band cannot be moved. A motion that also has parts which follow the band begins where its other parts do. A phrase without a length of its own ends with the next one, so no text can leave it: such a motion has no block until the phrase gets a length. A row `vlastné` stands for the lanes that only this phrase has; they are shown, but only an AI changes them, as it does the styles.

The chosen motion can be made stronger or weaker, replaced by another one, or taken away; a new one comes after the others. The list has them by the feeling they give, `Pokojné`, `Radostné`, `Silné` and `Tvrdé`, and offers instead of a motion only those that work at the same time: something else that brings the text, or something else that takes it away. A phrase without motions of its own has those of the song. The first change gives it a list of its own, and the song keeps its list.

In a passage of the song (`[[part]]`, see [songs](songs.md)) all phrases move as the passage says. The timeline shows and changes how they move in the rest of the song; a passage is a matter for an AI. The film shows it when the place that is chosen under it lies in one, and the page says so.

## The sound of a phrase

Whether a motion fits can only be judged with what the band plays there. When the song is in a [recording](sound.md#the-real-sound-of-the-songs), the film is what the wall would have shown then: it moves by that sound, in the tempo of that time, and a phrase without a length of its own lasts until the next one came. Under the film stands which place in the song it is, `V piesni 4:17 (3. z 6)`, with a way to the others: the same phrase often comes back with less of the band or with all of it.

`Pustiť zvuk` plays what the hall heard at that place. A browser plays nothing before a tap, so the film begins silent. The sound is loaded only then, and from then on the film goes by it.

The newest recording in which the song was played counts, and nobody has to cut or name anything: wall-songs finds the places by the notes and slides of that time in `logs/`. A note names a song by its deck in Arena, and `decks.toml` says which song that is today. So after the decks were numbered anew, an older recording is of use only where AbleSet said what it played: a place at which it names another song is left out. Where AbleSet was silent, listen whether it is the right song. Two slides with the same words one after the other are one place. When there is no sound for a phrase, the drum is made up as before and the page says why:

| `lack` | |
|---|---|
| `song` | The song is in no recording, or the notes of that day are gone; those of the last 30 days that had any are kept |
| `phrase` | The phrase did not begin in the newest recording of the song |
| `words` | It had other words then, by the versions beside the song file, or has them now in what is not saved. Capitals, commas and line breaks do not count |
| `silence` | Nothing is heard there: the hall was not patched, or the band was silent |
| `end` | The recording ends before the film does. One that is still being written goes on, so a little later it is there |
| `files` | It cannot be read; the log says why |

## Saving

After every change the film is drawn again, but only `Uložiť` writes the file, and the wall has the change within seconds, also while the song is on.

- Only the values that were changed are written anew. Everything else in the file stays as it is, with the remarks and the line ends. What cannot be changed like that is refused; the page says that it is possible only in the file and offers to put that change back: a motion written as a table of its own (`[main.motion]`), or one with a remark inside that would go with it.
- The version before stays beside the file, as for an AI. `Predošlá verzia` brings it back; it counts when it is saved.
- When somebody else has changed the file since the page was opened, nothing is saved and the page says so.
- `Zahodiť zmeny` opens the song again as it is saved. Before that, and before the page is left, it asks. Safari on an iPad does not ask when the tab itself is closed.

## For programs

| Address | |
|---|---|
| `GET /api/prepare/songs` | The event, and all song files with their readiness |
| `GET /api/prepare/songs/<number>` | One song: its phrases with their blocks, the motions there are, and the `version` of the file. `?before=true` gives the version before |
| `POST /api/prepare/songs/<number>/look` | The blocks of one phrase with changes that are not saved, and what is done differently than they ask |
| `POST /api/prepare/songs/<number>/film` | The film of it: one JPEG with all pictures in reading order; the headers `x-film-…` say how many there are and how large |
| `GET /api/prepare/songs/<number>/takes` | The places of every phrase of the saved song in the newest recording: the moment `at` in microseconds since 1970, the `second` of the song, how much `faster` than the file it was played, and whether it lies in a `passage`; or the `lack`. With `?before=true` for the version before |
| `POST /api/prepare/songs/<number>/sound` | What the hall heard in the seconds of the film, as a WAV file: 16 bits, 48 000 samples a second, two channels, 2 MB at most. The question is that of the film and has to name a place |
| `PUT /api/prepare/songs/<number>` | Saves changes; the answer is the song as it is then |

A question for a film names a place with `take`, the `at` of it. Without one the drum is made up; when the place cannot be heard it is made up as well, and the header `x-sound-lack` has the reason. For the sound the same is an answer 422 with that header.

The types are in `crates/ws-api/src/prepare.rs` and in `prepare/takes.rs` beside it. A change names the `version` it was made on; when the file is another one by now, the answer is 409. A change that is possible only in the file itself is refused with 422 and the header `x-only-in-the-file` with the phrase, `["main",3]`. The body has to be `application/json`, so a page of a stranger cannot send it.

There is one film at a time for the whole service: a newer question ends the one before, which is answered with 204. With `?wait=true` it ends nothing and comes after the film that is being drawn; the page asks like that after a 204, so that two people do not end the films of each other for ever. The graphics card gets one small picture at a time, so the wall waits for one of them at most. Opening the card would hold up the wall for 40 to 70 ms; so wall-songs opens it for these pictures at once after the start (`a card is open for pictures` in the log, twice). The service logs `a film was drawn` with `drawn_ms`, the time with the card, and `took_ms`, all of it. Whether the wall noticed is in `/api/status`: `engine.late` and `output.long_gaps` must not grow while films are drawn.

For a film with the real sound the service reads only that piece of the recording, and of the channels that drive the motions a minute before it as well, because the hearing gets used to how loud the band is. It logs `a piece of a recording was heard` with `took_ms` and keeps the last one, so another motion at the same place costs nothing more. All of that happens beside the drawing of the wall and before the card is taken.
