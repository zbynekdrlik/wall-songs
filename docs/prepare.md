# Preparing a song by hand

An AI writes the songs; the page `/prepare` is for the last touch by a person. Nobody needs to know the song file for it: the phrase is seen moving, and its motions are blocks that a finger or a mouse drags. A link to it is on the first page.

`/prepare` lists the songs of the nearest event in their order, then all others, each with what it still lacks. A song that has only slides begins there: `Pripraviť zo slajdov` makes its file, with one phrase for every different slide, and opens it. The slides of Presenter go on starting them (`led_by`), and they move as the song moved until then, so nothing changes on the wall before somebody changes a phrase. `/prepare/<number>` opens a song:

| Part | What it does |
|---|---|
| Phrases | Both tracks by their numbers, with the length and the motions. A tap chooses one; those of the second track stand further to the right |
| Film | The chosen phrase drawn by the same engine as the wall, 25 small pictures a second, 10 seconds at most, again and again. The drum in it is made up |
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

In a passage of the song (`[[part]]`, see [songs](songs.md)) all phrases move as the passage says. The page shows and changes how they move in the rest of the song; a passage is a matter for an AI.

## The style of the event

`/prepare/style`, `Štýl akcie`, is one look for all songs: the font, the colours, the light, the edge, the shadow and the size. On top is a picture of every song of the event (without an event: of every song file), and of a phrase with a look of its own where a song has one. They are drawn by the same engine as the wall after every change, so what a change does is seen in all songs at once before it is saved.

Each property says which songs have their own. `Rovnaké vo všetkých skladbách` gives them the one of the event, in every phrase. The song files are not touched: turned off again, every song looks as before. A font says which characters of the songs it cannot write.

## The look of one song

`Vzhľad` on the page of a song has the same properties for that song alone, beside the film of the chosen phrase. What is changed there is the song's own from then on; `Ako celá akcia` gives it back to the event. It is written into `[style]` of the song file.

- A property that the event holds in all songs cannot be changed there, and its row says so.
- A phrase with a look of its own (`lock`) keeps it. The row names such phrases; their look is changed in the file.

## The backgrounds of a song

`Pozadia` on the page of a song has what is behind its texts: each background by its number, as Ableton starts it. `Vymeniť` opens the gallery; a tap puts a picture into the background and the film shows it. First come the drawings (`Kreslené naživo`), in the colours of the song: on the wall they move with the band, in the film with a made-up drummer. Then come the loops and photos in the folders, found by name, pace and colour. Up to four lie over each other, each as strong as its `Sila`.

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
| `POST /api/prepare/songs/<number>` | Begins a song of the event with its slides, `{"from":"slides"}`; the answer is the song. 409 when it has phrases already |
| `POST /api/prepare/songs/<number>/look` | The blocks of one phrase with changes that are not saved, and what is done differently than they ask |
| `POST /api/prepare/songs/<number>/film` | The film of it: one JPEG with all pictures in reading order; the headers `x-film-…` say how many there are and how large |
| `PUT /api/prepare/songs/<number>` | Saves changes; the answer is the song as it is then |
| `POST /api/prepare/film` | The film of a background alone: its `loops`, the `bpm` and the `colours` for what is drawn live |
| `GET /api/prepare/loops` | The loops and photos in the folders; the small picture of one is at `GET /api/prepare/loops/<name>` |
| `GET /api/prepare/drawings/<name>?light=…&second=…&letters=…` | The small picture of a drawing in these colours |
| `GET /api/prepare/style` | The style of the event, the fonts there are, and what each song says itself. `?before=true` gives the version before |
| `POST /api/prepare/style/look` | Phrases of songs in a style that is not saved: one JPEG as for a film, one picture for each |
| `PUT /api/prepare/style` | Saves the style |
| `GET /api/prepare/fonts/<file>` | A font as it is |

The types are in `crates/ws-api/src/prepare.rs`. A change names the `version` it was made on; when the file is another one by now, the answer is 409. A change that is possible only in the file itself is refused with 422 and the header `x-only-in-the-file` that says what it was: `{"phrase":["main",3]}`, `"backgrounds"` or `"look"`. The body has to be `application/json`, so a page of a stranger cannot send it.

There is one film at a time for the whole service: a newer question ends the one before, which is answered with 204. With `?wait=true` it ends nothing and comes after the film that is being drawn; the page asks like that after a 204, so that two people do not end the films of each other for ever. The graphics card gets one small picture at a time, so the wall waits for one of them at most. Opening the card would hold up the wall for 40 to 70 ms; so wall-songs opens it for these pictures at once after the start (`a card is open for pictures` in the log, twice). The service logs `a film was drawn` with `drawn_ms`, the time with the card, and `took_ms`, all of it. Whether the wall noticed is in `/api/status`: `engine.late` and `output.long_gaps` must not grow while films are drawn.
