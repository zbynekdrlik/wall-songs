# Preparing a song by hand

An AI writes the songs; the page `/prepare` is for the last touch by a person. Nobody needs to know the song file for it: the phrase is seen moving, and its motions are blocks that a finger or a mouse drags. A link to it is on the first page.

`/prepare` lists the songs of the nearest event in their order, then all others, each with what it still lacks. A song that has only slides begins there: `Pripraviť zo slajdov` makes its file, with one phrase for every different slide, and opens it. The slides of Presenter go on starting them (`led_by`), and they move as the song moved until then, so nothing changes on the wall before somebody changes a phrase. `/prepare/<number>` opens a song:

| Part | What it does |
|---|---|
| Phrases | Both tracks by their numbers, with the length and the motions. A tap chooses one; those of the second track stand further to the right |
| Film | The chosen phrase drawn by the same engine as the wall, 25 small pictures a second, 10 seconds at most, again and again. It has only what the LED wall shows; `Celý obraz` shows the whole picture, dark where the wall ends. It moves by the sound of the song when there is a [recording](#the-sound-of-a-phrase) of it, else by a made-up drum |
| Text | The words of the phrase |
| Timeline | One block for each motion, in beats. The red line is where the film is, the yellow one is the end of the phrase |

## The timeline

| Dragged | What changes in the file |
|---|---|
| A block | `delay`: when the motion begins |
| The end of a block that comes (blue) | `speed`, and `delay` when the motion would begin somewhere else without that |
| The beginning of a block that leaves (brown) | `speed`; such a motion counts from the end of the phrase, so it has no `delay` |
| The yellow line | `beats` of the phrase |

Everything stops at quarters of a beat. A green block lasts to the end of the phrase, because the motion repeats or follows the band; one that only follows the band cannot be moved. A motion that also has parts which follow the band begins where its other parts do. A phrase without a length of its own ends with the next one, so no text can leave it: such a motion has no block until the phrase gets a length. A row `vlastné` stands for the lanes that only this phrase has; they are shown, but only an AI changes them, as it does the styles. A light that would blink while the phrase jumps with the band is silent, and its row says `fráza skáče, preto toto svetlo mlčí` ([why](songs.md#motions-with-a-name)).

The chosen motion can be made stronger or weaker, replaced by another one, or taken away; a new one comes after the others. The list has them by the feeling they give, `Pokojné`, `Radostné`, `Silné` and `Tvrdé`, and offers instead of a motion only those that work at the same time: something else that brings the text, or something else that takes it away. A phrase without motions of its own has those of the song. The first change gives it a list of its own, and the song keeps its list.

In a passage of the song (`[[part]]`, see [songs](songs.md)) all phrases move as the passage says. The timeline shows and changes how they move in the rest of the song; a passage is a matter for an AI. The film shows it when the place that is chosen under it lies in one, and the page says so.

## The sound of a phrase

Whether a motion fits can only be judged with what the band plays there. When the song is in a [recording](sound.md#the-real-sound-of-the-songs), the film is what the wall would have shown then: it moves by that sound, in the tempo of that time, together with what is drawn live behind the text, and a phrase without a length of its own lasts until the next one came. Under the film stands which place in the song it is, `V piesni 4:17 (3. z 6)`, with a way to the others: the same phrase often comes back with less of the band or with all of it.

`Pustiť zvuk` plays what the hall heard at that place. A browser plays nothing before a tap, so the film begins silent. The sound is loaded only then, and from then on the film goes by it.

The newest recording in which the song was played counts, unless the hall [heard other music](sound.md#whether-the-hall-heard-the-band) then, and nobody has to cut or name anything: wall-songs finds the places by the notes and slides of that time in `logs/`. A note names a song by its deck in Arena, and `decks.toml` says which song that is today. So after the decks were numbered anew, an older recording is of use only where AbleSet said what it played: a place at which it names another song is left out. Where AbleSet was silent, listen whether it is the right song. Two slides with the same words one after the other are one place. When there is no sound for a phrase, the drum is made up as before and the page says why:

| `lack` | |
|---|---|
| `song` | The song is in no recording, or the notes of that day are gone; those of the last 30 days that had any are kept |
| `foreign` | The hall heard other music in every recording of the song |
| `phrase` | The phrase did not begin in the newest recording of the song |
| `words` | It had other words then, by the versions beside the song file, or has them now in what is not saved. Capitals, commas and line breaks do not count |
| `silence` | Nothing is heard there: the hall was not patched, or the band was silent |
| `end` | The recording ends before the film does. One that is still being written goes on, so a little later it is there |
| `files` | It cannot be read; the log says why |

## Say how it should feel

With an AI turned on (below), `Ako to má pôsobiť?` stands beside the film. A person taps a feeling, `Pokojnejšie`, `Radostnejšie`, `Silnejšie` or `Tvrdšie`, or writes it in their own words, for the chosen phrase or for the whole song. The answer is three drafts, each with a name and one sentence. A tap puts a draft on the page, and the film shows it; the next one takes its place, and `Pôvodné` brings back what was there before. A draft is a change like one by hand: it can be tuned further, and only `Uložiť` writes it. What was tuned stays with the draft when another one is tried, and a draft touches nothing beside what it is about.

A wish after a draft was taken goes on from it: `Pokojnejšie`, look, and `Pokojnejšie` once more. The draft that is on the page stays the first of the new ones, and `Pôvodné` leads back before all of them. Only a new background is another one each time.

The same stands on three sides of the page, and each of them changes only what it is for:

- `Texty`: the motions of the phrase or of the whole song, how strong and how fast they are and when they begin. A phrase that can be changed only in the file stays out of a draft.
- `Vzhľad`: the font, size, colours and light of the letters in the whole song. What the event holds the same in all songs is not asked for, and what a draft has as the event has it stays with the event.
- `Pozadia`: a background instead of the chosen one, or a new one, of up to three loops and drawings. The AI does not see the loops: it knows their names, the colour of most of their light and what their name says about their pace. It leaves out a loop that nobody could use.

What the AI writes goes through the same check as a change by hand. What it leaves as it was stays so in the file to the last digit.

- It gets the title, the tempo, the words of all phrases and the wish; for the motions those of the phrases, for the look the colours and fonts, for a background the names of the loops. Only providers that do not keep what they are asked are allowed. No sound, no name of the site and no address goes out.
- One question at a time, and none without a tap, because each costs money. `the AI answered` in the log says what it `cost` in dollars, and `took_ms`. The words of a wish are not in the log, because a line of the song can be in them.

What one question costs (the log of the songs PC, 24. to 27.12.2026, Claude Sonnet 5.6). The word goes along with every question as `user`, so the accounting of OpenRouter shows the costs by it:

| Word | What is asked for | Dollars |
|---|---|---|
| `phrase_motions` | The motions of one phrase or of some | 0.03 |
| `song_motions` | The motions of the whole song | 0.04 to 0.07 |
| `song_look` | The look of the letters | 0.02 |
| `background` | A background | 0.04 |
| `song_dynamics` | How the backgrounds go with the whole song | 0.05 |

**Turn it on.** wall-songs asks through [OpenRouter](https://openrouter.ai) and needs a key of an account there. It goes in over the standard input, like [the token of Cloudflare](https.md#turn-it-on), in a PowerShell of the user under whom wall-songs runs:

```powershell
Get-Content key.txt | & C:\ProgramData\wall-songs\app\<version>\wall-songs.exe ai-key 2>&1 | Out-Host
```

It answers `the key is kept`; then delete `key.txt`. The key is sealed in `tls\ai-key.sealed` and counts at once, without a start. To turn the AI off, delete that file. Another model is `model` under `[ai]` in `config.toml`, by its name at OpenRouter; it has to be able to answer in a given form (`structured_outputs`). `address` leads to another service that is asked in the same way.

## The style of the event

`/prepare/style`, `Štýl akcie`, is one look for all songs: the font, the colours, the light, the edge, the shadow and the size. On top is a picture of every song of the event (without an event: of every song file), and of a phrase with a look of its own where a song has one. They are drawn by the same engine as the wall after every change, so what a change does is seen in all songs at once before it is saved.

Each property says which songs have their own. `Rovnaké vo všetkých skladbách` gives them the one of the event, in every phrase. The song files are not touched: turned off again, every song looks as before. A font says which characters of the songs it cannot write.

`LED stena`, the last row, is the size of the LED wall in its own points. Every text that has arrived fits into what the wall shows, in every song, so for another wall only these two numbers change. The pictures here are dark where the wall ends. On the page of a song the film and the song on its timeline are only the part that the wall shows.

## The look of one song

`Vzhľad` on the page of a song has the same properties for that song alone, beside the film of the chosen phrase. What is changed there is the song's own from then on; `Ako celá akcia` gives it back to the event. It is written into `[style]` of the song file.

- A property that the event holds in all songs cannot be changed there, and its row says so.
- A phrase with a look of its own (`lock`) keeps it. The row names such phrases; their look is changed in the file.

## The backgrounds of a song

`Pozadia` on the page of a song has what is behind its texts: each background by its number, as Ableton starts it. `Vymeniť` opens the gallery; a tap puts a picture into the background and the film shows it. First come the drawings (`Kreslené naživo`), in the colours of the song: on the wall they move with the band, in the film of the background alone with a made-up drummer. Then come the loops and photos in the folders, found by name, pace and colour. Up to four lie over each other, each as strong as its `Sila`.

The `Skok` of a loop is how much larger it gets at a hit of the bass drum (`pulse`), so that the words can stay still. A drawing has none, it answers the drums by itself.

## The course of the whole song

`Priebeh` on the page of a song shows all of it from left to right: the verses and choruses as AbleSet has them, how loud the band was, and in rows below when each background and each text begins. Texts of both tracks are one row, because on the wall they take turns too; a song with its second texts small below (`second_place = "below"`) has another row for those. `Prehrať` plays the song as the hall heard it the last time that the band was in it, and a line goes along with it; the page says from which day and hour that is; above the rows stand the text and the background that are on there.

On top is the song itself, as the LED wall shows it at the line: the texts over their background, in the shape of the wall, with every change that is not saved yet. A tap on a text shows it when it has come, a second and a half later at most. While the song plays the picture goes by the sound and never holds it up: on a slow line pictures are left out, and the last one stays, paler. So whoever is not in the hall sees and hears the song from anywhere the page opens. Three seconds have about 600 kB, so a line of 2 Mbit/s is enough.

One thing differs from the hall: a loop of a background goes by the second of the song here, so that a place looks the same whenever somebody goes there. On the wall it goes on from where it was left the last time.

As long as the song has no course of its own, the rows show what the notes of Ableton began the last time. The first change on this side writes that down as the [course](songs.md#the-course-of-a-song) of the song, and from then on the wall goes by it, not by the notes. Texts and backgrounds are apart: whoever moves a text leaves the backgrounds to the notes. The way back is `Vrátiť na noty` under the rows.

In a song whose texts the slides of Presenter start, the row of the texts shows what the slides began. A slide is the phrase with the same words; where a slide had other words than every phrase, the row has no text. The first change works there in the same way, and the way back is `Vrátiť na slajdy`.

The band stops and jumps while it tries a song. So the sound is that of the newest recording that has at least half of the longest one and the band in it, and what was not played that time is in the rows from the newest time that it was. The verses and choruses that nobody has heard in 30 days are named under the picture: they have no texts here until somebody puts them in.

| | |
|---|---|
| A tap on a step | The line goes there, and what is chosen can be changed below |
| Its beginning, dragged | It begins somewhere else, a text in eighths of a beat and a background in quarters, never past its neighbours |
| `Skôr`, `Neskôr` | The same by one such part |
| `Začať teraz` | The chosen step begins where the line is. While the song plays the next one is chosen after it, so whoever sings along taps once for each text. What it comes to makes room; a step that goes more than 16 beats away takes its place among the others instead |
| `+ Text na čiaru`, `+ Pozadie na čiaru` | Something new begins where the line is |
| `pokoj` among the backgrounds of a step | The background that is on gets [slow and calm](songs.md#after-the-song) from there on, with its light: for the end of the song or a quiet place in it |
| `Odobrať` | The step is gone, and what was before it goes on |

`Časovať texty podľa spevu` lets the texts begin where they are sung in the recording. It takes a few minutes, needs a recording with singing and the network of [words](words.md) on the computer, and does not run while the band plays. The backgrounds stay. Each phrase learns when its words are sung as well, so that [motions](songs.md#with-the-singing) can go with them. The new times are a change like any other, so listen to the song and save it. The texts that were not heard well, or only more than four seconds away, are yellow. So is one that was heard more than two seconds from where the others of the song say it should be: a line that is sung again and again is easily found one time too early. From five texts that were heard on, the yellow ones go with the others, as early or late as those are; with fewer they stay where they were. `Ďalší označený` goes from one to the next.

When the band's set has [the sung words](words.md#the-words-in-the-bands-set), the texts go by them and cannot be moved here, because that would not last: the page says so instead of the button. The texts that are not in the set are yellow, and those can be moved.

A phrase or background that is taken out of the song goes out of its course as well. Without a recording of the song the line goes in its tempo, silently. When the song was not played in the last 30 days and has no course, the rows are empty and are filled by hand.

### The draft of the whole song

`Podľa nahrávky` under the rows asks an AI for one draft of how the backgrounds and the texts go with the song from its beginning to its end; a wish in words of one's own does the same. It is there when AbleSet knows the passages of the song and the song has a background to begin with. The way back is `Pôvodné`, and like every draft it is saved only by `Uložiť`.

The AI hears nothing. The service measures in the newest recording how loud each passage was in its first and in its second half and how often the drums hit, and sends that with the words that are sung there. The AI gives each passage one of four strengths and says once what each strength looks like. The rest is not left to it:

- the light under all others stays the one that the song has, in the whole song, and a stronger passage is never darker;
- over it come at most two lights, drawings or loops in the colours of the song;
- nothing jumps with the drums in a song under 80 beats a minute;
- the first background begins at beat 0, and the background gets [calm](songs.md#after-the-song) where the band has got quieter by 4 dB in the last passage and stays so, else a bar before the end that AbleSet knows. A calm that the song has at its end already stays where it is.

A strength can also have motions for the texts of its passages, softer in a quiet one or with more force in the strongest one. Then these passages are in the file of the song as its [`[[part]]`s](songs.md#the-same-phrase-in-a-loud-and-in-a-quiet-part), and the list `Kde prídu texty inak` on this side shows them: `Ísť tam` takes the line there, and `Nechať podľa fráz` takes one back, so that its texts move as they say themselves. A passage that the song had before stays when the draft says nothing else there. Most drafts leave the texts as they are, because somebody has tuned them phrase by phrase.

Without a recording the AI has only the names of the passages, their lengths and the words.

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
| `GET /api/prepare/songs/<number>` | One song: its phrases with their blocks, the motions there are, and the `version` of the file. With `by_set` the times are those of the words in the band's set, and it lists the texts that are not there, `[["main",12.0]]`. `?before=true` gives the version before |
| `POST /api/prepare/songs/<number>` | Begins a song of the event with its slides, `{"from":"slides"}`; the answer is the song. 409 when it has phrases already |
| `POST /api/prepare/songs/<number>/look` | The blocks of one phrase with changes that are not saved, and what is done differently than they ask |
| `POST /api/prepare/songs/<number>/film` | The film of it: one JPEG with all pictures in reading order; the headers `x-film-…` say how many there are and how large |
| `POST /api/prepare/songs/<number>/stretch` | The song as the wall would show it from a `beat` on, `count` pictures (1 to 100) on one sheet, `rate` of them for a second (1 to 25, else 25), like a film, led by the course that is in the question or saved. With `zero`, the name of a time that the song was played (`course` below), it goes in the tempo of that time, with its notes where the song has no course, and with its sound; without one it goes in its own tempo with a made-up drum. 204 when somebody has asked for a film meanwhile |
| `GET /api/prepare/songs/<number>/takes` | The places of every phrase of the saved song in the newest recording: the moment `at` in microseconds since 1970, the `second` of the song, how much `faster` than the file it was played, and whether it lies in a `passage`; or the `lack`. With `?before=true` for the version before |
| `GET /api/prepare/songs/<number>/course` | What is known of the whole song: its `passages` from AbleSet, and as `heard` the newest time it was played, with the `zero` that names it, the `course` its notes gave, the `parts` of the song of which the notes are known and the `wave` of its loudness |
| `GET /api/prepare/songs/<number>/heard?zero=…` | What the hall heard that time, the whole song as one WAV file. A player can ask for any part of it (`Range`) |
| `GET /api/prepare/songs/<number>/words` | The `lines` and the single `words` of a song that was timed by its singing, each with its `text`, from its `beat` `to` its end, in beats of the song. fohmixer makes the clips of the band's set from them |
| `POST /api/prepare/songs/<number>/sung` | Finds when the texts of the `course` in the question are sung in the recording `zero`. The answer says how far it is, `{"heard":0.4}`, and so does `GET` at the same address, until it is `{"timed":{"course":…,"unsure":[["main",14.0]],"words":[{"track":"main","number":1,"sung":[0.25,1.0]}]}}` or `{"failed":"silent"}`. One song at a time; `DELETE` ends it |
| `POST /api/prepare/songs/<number>/sound` | What the hall heard in the seconds of the film, as a WAV file: 16 bits, 48 000 samples a second, two channels, 2 MB at most. The question is that of the film and has to name a place |
| `POST /api/prepare/songs/<number>/ideas` | Drafts by an AI: `words` with the wish, what it is `about`, and the changes that are not saved. `about` is `{"phrases":[["main",3]]}` with none for the whole song, `"look"`, `{"background":2}` with `null` for a new one, or `"dynamics"` for how the backgrounds go with the whole song (one draft, [above](#the-draft-of-the-whole-song)). Each of the `ideas` has a `name`, a sentence `why`, and what is `made`: `motions` as changes, a `look`, a `background` as its loops, or the `dynamics`: all `backgrounds` of the song the `steps` at which they begin, and the `parts` in which the texts move otherwise |
| `PUT /api/prepare/songs/<number>` | Saves changes; the answer is the song as it is then |
| `POST /api/prepare/film` | The film of a background alone: its `loops`, the `bpm` and the `colours` for what is drawn live |
| `GET /api/prepare/loops` | The loops and photos in the folders; the small picture of one is at `GET /api/prepare/loops/<name>` |
| `GET /api/prepare/drawings/<name>?light=…&second=…&letters=…` | The small picture of a drawing in these colours |
| `GET /api/prepare/style` | The style of the event, the fonts there are, and what each song says itself. `?before=true` gives the version before |
| `POST /api/prepare/style/look` | Phrases of songs in a style that is not saved: one JPEG as for a film, one picture for each |
| `PUT /api/prepare/style` | Saves the style |
| `GET /api/prepare/fonts/<file>` | A font as it is |

A film has only what the LED wall shows. With `whole` in the question it has the whole picture.

A question for a film names a place with `take`, the `at` of it. Without one the drum is made up; when the place cannot be heard it is made up as well, and the header `x-sound-lack` has the reason. For the sound the same is an answer 422 with that header.

Without drafts the answer is 424, and the header `x-ai-silent` has the reason: `key` (there is none, or it does not count), `credit`, `busy` (too many questions, or somebody else waits for drafts), `away`, or `nothing` that the song could use. Whether there is an AI at all is `ideas` of the song.

The types are in `crates/ws-api/src/prepare.rs` and in `prepare/takes.rs` and `prepare/ideas.rs` beside it. A change names the `version` it was made on; when the file is another one by now, the answer is 409. A change that is possible only in the file itself is refused with 422 and the header `x-only-in-the-file` that says what it was: `{"phrase":["main",3]}`, `"backgrounds"`, `"course"`, `"parts"` or `"look"`. The body has to be `application/json`, so a page of a stranger cannot send it.

There is one film at a time for the whole service: a newer question ends the one before, which is answered with 204. With `?wait=true` it ends nothing and comes after the film that is being drawn; the page asks like that after a 204, so that two people do not end the films of each other for ever. The graphics card gets one small picture at a time, so the wall waits for one of them at most. Opening the card would hold up the wall for 40 to 70 ms; so wall-songs opens it for these pictures at once after the start (`a card is open for pictures` in the log, for each of the sizes). The service logs `a film was drawn` with `drawn_ms`, the time with the card, and `took_ms`, all of it. Whether the wall noticed is in `/api/status`: `engine.late` and `output.long_gaps` must not grow while films are drawn.

For a film with the real sound the service reads only that piece of the recording, and of the channels that drive the motions a minute before it as well, because the hearing gets used to how loud the band is. It logs `a piece of a recording was heard` with `took_ms` and keeps the last one, so another motion at the same place costs nothing more. All of that happens beside the drawing of the wall and before the card is taken.

A stretch of a song waits for its turn like a question with `?wait=true`, and ends when whoever asked has gone to another place. The letters of the song and the sound of its whole recording are kept for the next stretch, so only the first one takes longer. `a stretch of a song was drawn` in the log says how long it took and how many `bytes` it has.
