# How a song is written

A song is a file: its phrases, what each of them does on the wall, and what is behind them. An AI writes it and a person can read it. The complete example is [`assets/sample/song.toml`](../assets/sample/song.toml). A picture depends only on the file, the time and the sound, so the same moment always looks the same.

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120
motion = ["rise", "breathe", "leave"]   # for every phrase that does not say anything else

[[main]]                                # one track of texts, the other one is [[second]]
number = 1
text = "Narodil sa Kristus Pán"         # \n starts a new line
beats = 8                               # how long it stays

[[main]]
number = 2
text = "Radujme sa!"
beats = 8
motion = ["slam", { use = "wave", strength = 0.5 }, "blow"]
lock = { colour = "#ffd166" }           # a style of this phrase alone
```

`sung = [0.25, 1, 1.5, 3]` in a phrase says when each of its words is sung, in beats from its start; [motions can go by it](#with-the-singing). Nobody writes that by hand: `Časovať texty podľa spevu` [on the page](prepare.md#the-course-of-the-whole-song) does. [Words in the band's set](words.md#the-words-in-the-bands-set) count before it. When the text gets another number of words the list says nothing any more, and the song goes on without it.

The phrases of `[[second]]` stand in the same place and size as those of `[[main]]` and take turns with them. With `second_place = "below"` in the head of the song they are small, in a strip under the main text, and both can be on at once.

### A song that Ableton does not start phrase by phrase

Phrases wait for the notes of Ableton. A song without such notes says who starts them instead:

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120
led_by = "presenter"
motion = ["rise", "breathe", "leave"]

[[main]]
number = 1
text = "Radujme sa!"
motion = ["slam", "punch", "leave"]
```

A slide of Presenter with the words of a phrase then moves and looks as that phrase does; case, punctuation and line breaks do not matter. What the phrase says of single words and letters (`only`) counts only while they stand in the same places on the slide, so that no other word does it. The text itself and its lines are those of the slide, and it stays as long as the slide; `beats` is only for pictures of the phrase alone. A slide that no phrase has gets the type of animation. Of two phrases with the same words the first one counts, and there is no `[[second]]`.

### The course of a song

A song can say itself when each phrase and each background begins, instead of waiting for the notes:

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120

[[main]]
number = 1
text = "Narodil sa Kristus Pán"

[[main]]
number = 2
text = "Radujme sa!"

[[background]]
number = 1
loops = [{ live = "waves" }]

[course]
main = [[0, 1], [15.5, 2], [32, 1], [48, 0]]    # at beat 0 phrase 1, at beat 15.5 phrase 2
background = [[0, 1]]
```

- The beats are those of the line in AbleSet, as in a passage below, and go up in each of the three lists, `main`, `second` and `background`. The number 0 takes away the text of that track. In `background` it lets the one that is on get [calm](#after-the-song).
- The place in AbleSet leads such a song. When the band goes back to the chorus, what stands there in the course is on again. Notes of Ableton for its phrases do nothing then. When AbleSet does not say where it is, the notes lead as without a course, so leave them in Ableton.
- AbleSet is asked four times a second, so wall-songs knows of a start, a stop or a jump up to a third of a second late. What the course began only because of that goes back at a stop. At a jump the text that would have come next can be seen for that moment, and at the start of the song the one that a note begins.
- When a song is saved while it plays, its new course counts at once. After 20 seconds without a text a slide of another song in Presenter takes the wall, as with notes, and the next text of the course brings the song back.
- The texts, `main` and `second` together, and the backgrounds are led one apart from the other: a course with only `main` leaves the backgrounds to the notes.
- A song led by the slides (`led_by = "presenter"`) can have a course too. Where it has texts and AbleSet plays the song, the course starts them and the slides of the song do nothing. When AbleSet does not say where it is, the slides start them as without a course. AbleSet names the song as well, so it needs no note of Ableton. A course with only `background` leaves the texts to the slides all the time.
- A person sets it by ear on the side [`Priebeh`](prepare.md#the-course-of-the-whole-song) of the page.

### The same phrase in a loud and in a quiet part

Ableton starts the same phrase in the last chorus with the whole band and again when only a guitar is left. What hits right the first time is wrong the second time. A passage says how its phrases move instead:

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"
motion = ["slam", "breathe", "punch", "leave"]

[[part]]                                # the quiet chorus
from = 450                              # beats of the song in AbleSet
to = 500
motion = ["settle", "breathe", "leave"]
```

It counts for every phrase that starts there, before the motion of the phrase and that of the song; what the phrase says of its own words and letters stays. The tool `passages` gives the beats of the verses and choruses as AbleSet has them. A phrase often starts a beat or two before its chorus, so begin the passage that much earlier; a phrase that starts exactly with it belongs to it. The beats are those of the line in AbleSet, so they stay right when the band jumps or repeats. When AbleSet does not play, there are no passages. A type of animation chosen for all songs leaves what was prepared for a song, its phrases and its passages; one chosen for this song takes their place.

## Motions with a name

A motion is made once and used by name. Most phrases need nothing more: one motion for how the text comes, one for while it is on, one for how it leaves. The motions that come with wall-songs, each with a sentence on what it looks like, are in [`assets/motions.toml`](../assets/motions.toml).

All of a text can be read 0.4 seconds after its note, with every one of them but the two that wait for [the singing](#with-the-singing), and in every tempo, because the hall sings from the wall. A phrase that should grow as it is sung says so: `motion = { use = "wipe", speed = 0.2 }`.

Five of them hit with the band: `punch`, `flash` and `ripple` with the bass drum, `crack` with the snare, and `wake` grows with the mood of the song. For example `motion = ["land", "breathe", "punch", "leave"]`. Songs have long parts without drums, and there the five do nothing, so give such a phrase also a motion that lives by itself: `breathe`, `drift` or `float`.

**A phrase either jumps with the band or its light does, never both** (owner, 25.12.2026). Where one of its motions moves the text at a hit of a drum, with the loudness, or again and again in fewer than 8 beats (`punch`, `ripple`, `crack`, `pulse`, `wave`, `twitch`, `glitch`), all its motions leave out their light that would blink: `flash`, `sweep`, `sparkle`, the light of `breathe` with the bass, the flash where `land` and `slam` hit. Nobody has to think of it, but `flash` beside `punch` does nothing. So choose for each phrase which of the two says more. A light that follows the `mood` is slow and stays, and lanes that a phrase has [for itself](#lanes) are never left out.

A song or the theme of an event can define its own ones. The nearest one counts: song, then event, then wall-songs. So a changed `slam` in the theme changes every song of the event that uses it.

```toml
number = 1
title = "x"
bpm = 90

[motions.knock]
about = "Every word knocks on the wall."
[[motions.knock.words]]
set = "z"
each = { beat = 1 }
keys = [{ beat = 0, to = 2 }, { beat = 0.25, to = 0, ease = "in" }]

[[main]]
number = 1
text = "Radujme sa!"
motion = { use = "knock", speed = 2 }
```

A person chooses motions on the page `/prepare`, in Slovak and by their feeling. A motion of the song's own can say the same three things there, `label = "Klopanie"`, `says = "Každé slovo zaklope na stenu."` and `feel = "strong"` (`calm`, `joyful`, `strong` or `hard`); without them it has its name and stands under `Ostatné`. `when = "lasts"` is for one that reaches its place and stays there, so that it is not offered as an arrival.

### With the singing

Five motions go word by word in the moment each one is sung:

| | |
|---|---|
| `sung-light` | The text is there at once, but dim, and each word lights up. People can read ahead, so it is the one for what the hall sings |
| `sung-word` | Each word comes only when it is sung. For a few strong words, because nobody can read ahead |
| `sung-hit` | Each word jumps a little nearer |
| `sung-shine` | Each word shines in the second colour, and the light dies away. In a phrase that jumps, also with `sung-hit`, it does nothing |
| `sung-colour` | The second colour goes through the letters as they are sung, and stays |

The first two bring a text, the others go together with one that does: `motion = ["rise", "sung-shine", "leave"]`. They need `sung` in the phrase. Without it a word goes every half a beat, which is only good enough to see what the motion looks like. The same phrase has the same times wherever it is sung in the song.

### Which motion fits the words

The loudness of the band is not enough: it plays most of a song with full force, and then everything would hit. The words decide first, the band second.

| Words | Motions |
|---|---|
| Tender or holy: the cross, a lamb, bread, rest, a quiet prayer | `settle`, `rise`, `focus`, `write` to come; `breathe`; no `slam`, no `crack`, `punch` at 0.5 at most |
| Joy, dance, thanks | `pop`, `drop`, `cascade`; `ripple`, `sparkle` |
| Praise and a call with the whole band | `slam` or `land`; `punch`; for the first phrase of the part `flash` instead of it |
| A fight, a wall that falls, a victory over death | `slam` with `crack`. Only here, once or twice in a song: in every chorus it says nothing any more |

Where the band falls silent under words that were loud before, give that part a [passage](#the-same-phrase-in-a-loud-and-in-a-quiet-part).

What a phrase can change about a motion it uses:

| | |
|---|---|
| `strength` | How far everything goes; 0.5 is half as far. What makes the text visible stays. |
| `speed` | 2 takes half of the time, 0.5 twice as long. |
| `delay` | It starts later, `{ beat = 2 }`; what hits with a drum becomes an echo of it. |
| `seed` | Another disorder of the letters, any whole number. |
| `without` | Leaves out some of its properties, `["glow"]`, to write one's own. |

`motion = []` is a phrase without a motion.

A text that comes from Presenter as a whole has a type of animation instead: `type = "Silno"` at the top of the song file. The types are described in [`notes.md`](notes.md).

## Lanes

A motion is made of lanes, and a phrase can have lanes of its own, down to a single letter. They are added to its motions. A lane sets one property of the text as a `whole`, of its `words` or of its `letters`; each part moves around its own middle.

```toml
number = 1
title = "x"
bpm = 90

[[main]]
number = 1
text = "Radujme sa!"
beats = 8

[[main.letters]]                        # the letters turn up one after another
set = "tilt"
across = { beat = 2 }                   # two beats from the first letter to the last one
order = "middle"
keys = [{ beat = 0, to = -110 }, { beat = 1, to = 0, ease = "over" }]

[[main.words]]                          # the last word follows the bass
set = "scale"
only = -1
sound = "low"
quiet = 1
loud = 1.2

[[main.letters]]                        # every hit of the snare runs through the letters
set = "y"
on = "snare"
each = { second = 0.02 }
keys = [{ second = 0, to = 0.3 }, { second = 0.25, to = 0, ease = "out" }]

[[main.whole]]                          # everything fades in the last beat
set = "opacity"
leave = [{ beat = -1, to = 1 }, { beat = 0, to = 0, ease = "in" }]
```

What gives a lane its value, one of:

- `keys`: values at times from the start of the phrase, in beats or seconds. With `repeat = { beat = 4 }` they start again and again.
- `leave`: the same, counted back from the end of the phrase; `beat = 0` is the end.
- `sound`: `low`, `mid`, `high`, `level` (all of it) or `mood` (how full the band sounded in the last few seconds, between the hits of the drums as well), from the value `quiet` in silence to the value `loud`.

- `on`: `kick`, the bass drum, or `snare`, together with `keys`: they count from every hit of the drum, and a soft hit does less than a strong one. Everything has to come back after the hit, so the last key is the value that changes nothing: 1 for `scale`, `opacity`, `reveal`, `fill` and `shadow`, 0 for the others. A new hit does not cut the last one off; only the fourth one after it does.

The way to a key: `linear`, `in` (hits at full speed), `out` (settles), `smooth`, `snap` (almost at once), `over` (a little too far and back), `windup` (a little back first), `bounce`, `spring`, `hold` (jumps).

Which words or letters: `only = 3`, `only = [1, -1]`; -1 is the last one. How they follow each other: `each` is the time from one to the next, `across` the time from the first to the last, `order` is `first`, `last`, `middle`, `ends` or `random`. With `each = "sung"` every part goes in the moment it is sung; that is for `keys` alone, and a key at `second = -0.05` comes a little before the word.

## What a lane can set

Lengths are in heights of a capital letter, so a motion looks the same on a short and a long text. Angles are in degrees.

| Where it is | |
|---|---|
| `x`, `y`, `z` | To the right, up, towards the viewer |
| `scale` | 1 is the size of the style |
| `spacing` | More room between the letters; for `whole` and `words` |
| `tilt`, `turn`, `roll` | The top leans away; like a door, the right side goes away; like a wheel, clockwise |
| `scatter` | Every part flies its own way, this far |
| `shake` | Every part jumps about, `every = { beat = 0.125 }` |
| `wave` | A wave goes through the parts, one takes `every = { beat = 2 }` and is `length = 8` parts long |

| What it looks like | |
|---|---|
| `opacity` | 0 to 1 |
| `reveal` | Uncovered from 0 to 1, `from = "left"`, `right`, `top`, `bottom` or `middle` |
| `blur` | How far the edges are blurred |
| `glow` | Light around the letters; 1 is strong |
| `accent` | From the colour of the style, 0, to its second colour, 1 |
| `fill`, `outline` | The inside of the letters and the line on their edge, 0 to 1 |
| `shadow` | 1 is the shadow of the style |
| `glitch`, `split` | Slices torn aside; red and blue apart |
| `strips` | Cut into strips, from 0, whole, to 1, gone |
| `sparkles` | Sparks on the edges, 0 to 1; one that is lit lives to its end, half a second or a little more |

`scatter`, `shake`, `glitch` and `order = "random"` take a `seed`. What moves fast is blurred along its way by itself.

## Style

The theme of the event sets everything, a song changes some of it in `[style]`, and `lock` changes it for one phrase: `font`, `weight`, `size`, `capitals`, `colour`, `glow`, `accent`, `outline`, `shadow` (how dark, 0 to 1) and `shadow_colour`. A change in the theme changes every song that does not say otherwise.

What the theme names in `everywhere` is the same in every phrase, also where a song or a `lock` says something else. So a change of the event is made once, no song file is touched, and a name taken off the list gives every song its own look back:

```toml
name = "Christmas"
everywhere = ["font", "colour"]
```

There are `font` (with its `weight`), `size`, `capitals`, `colour`, `glow`, `accent`, `outline` and `shadow` (with its `shadow_colour`). The theme is the file that `theme` in `config.toml` names; without that it is `themes/event.toml`, which the first change makes. The tool `style` gives its text and says which songs have a look of their own, `draw_songs` shows all of them with a theme that is not saved, `write_style` saves it. A person does the same on the page `/prepare/style` ([preparing](prepare.md)).

The picture has 1920 x 1080 points, and the LED wall shows only the middle of it when it is lower or narrower. `[wall]` in the theme is the size of the wall as people say it, for all songs at once:

```toml
[wall]
width = 2560
height = 380
```

That wall shows 1920 x 285 points of the picture. (Measured at SNV on 28.12.2026 with a standing text, zbynekdrlik/wall-bridge#15: the wall really shows rows 386 to 694 and every column, so the block, rows 398 to 683, is whole on it.) Every text that has arrived stands wholly inside of it, as large as it fits, with 9 % of the wall free on each side, so that it stays on the wall while it jumps with the band. The rows stand in the middle by their letters alone, from the highest to the lowest one that is there: a text without a letter like `p` in its last row stands a little lower than one with it. The accents of capitals and commas do not count; they may use 6 of the 9 % for that. While it comes and leaves it may go over the edge, and so may its light. For another wall only these two numbers change, no song is touched. Without them the wall shows the whole picture. A second text with `second_place = "below"` takes the lowest part of the wall.

## Backgrounds

What is behind the texts goes out as a picture of its own. A background is one to four loops over each other, and Ableton starts it by its number: the first note of its channel is background 1.

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"

[[background]]
number = 1
loops = [
    { file = "Gentle Snow - Slow.mov" },
    { file = "Gold Dust - Subtle.mov", over = "screen", strength = 0.5 },
]

[[background]]
number = 2
loops = [{ live = "waves" }, { live = "stars", over = "screen", strength = 0.6 }]
```

- `file` is the name of a loop or a photo, wherever it is in the folders. The tool `loops` finds them by words, with their pace and colour, `show_loops` shows them, `draw_background` shows the whole background, and `behind = 1` in `draw_phrase` puts it behind a text. Always look: the name says little.
- `live` is a drawing instead of a file: `aurora`, `waves` and `stars` are calm, `rings`, `rays` and `flight` are for strong passages. It has the colours of the song (`glow`, `accent` and `colour` of its style), goes with its tempo, faster and brighter when the band sounds full, and answers the bass drum and the snare. A change of the style of the event reaches it at once. Prefer it when no loop has the right colour, and mix it with loops as they are mixed with each other. `loops` says what each of them does. They need the second stream as the loops do: without a folder in `[backgrounds]` of `config.toml` there is none.
- The first one fills the picture. The ones after it lie over it with a `strength` from 0 to 1. `over = "screen"` fills only what is dark, so bright places stay as they are. Without it the light is added, which is harder and soon white.
- `pulse` lets a loop jump with the bass drum: `{ file = "Dots.mov", pulse = 0.06 }` is 6 % larger at every hit and settles before the next one, at most 0.5. The words can then stay still, with only their light following the sound. A `live` drawing answers the drums by itself.
- One song is one design. The same loop goes on through the whole song, and a strong passage only gets more light over it in the same colours. A loop of another style or colour in the middle of a song looks like a mistake.
- One background goes over to the next one within the beats that `background_fade` in the theme says; 0 is a cut. A loop that two of them have goes on without a break.
- `lights = "scene-06"` is the colour scene of the lights in the hall that begins with this background, in the same moment and as slowly as the picture comes. See [the lights of the hall](#the-lights-of-the-hall).
- A background stays until the next one, also over a new song that has none of its own, but not as it was: see [after the song](#after-the-song). A note for a background that the song does not have changes nothing, and the page says which one is missing. A song begins with the first one in its course, also when that stands at a later beat, else with the one that has the lowest number, within a third of a second after Ableton, AbleSet or Presenter has named it. Only where the notes of Ableton lead the backgrounds of a song it waits for the first of those.

### The lights of the hall

```toml
number = 900
title = "Narodil sa Kristus Pán"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"

[[background]]
number = 1
loops = [{ live = "waves" }]
lights = "scene-06"
```

- The scenes belong to the people at the lights. The tool `lights` and the page name them, each with its `id` and its two colours: `base` is on the whole stage, `effect` stands out from it. Take the scene that is nearest to the colours of the background, not to those of the letters.
- One song is one design, so all backgrounds of a song usually have the same scene. Another one is right where the background itself changes its colour.
- A scene is started once, when its background begins. After that the hand at the lights counts until a background with another scene, or the next song. Two backgrounds with the same scene one after the other change nothing.
- A background without `lights` leaves the lights as they are, and so does the calm between two songs.
- The lights get the tempo of the song at its beginning as well, any song that AbleSet plays, also the same one again, so nobody has to tap it there. They hit on the first beat of a bar where a background in the course of the song shows where a bar begins, else on the next beat. What somebody taps at the lights after that stays: within a song they are told again only when the band plays another tempo for a second, or is beside their beat. While AbleSet does not answer, and in a song that played already when wall-songs was started, the lights keep what they have.
- When no scene fits, tell the people at the lights which two colours are missing, and take the nearest one until they have made it.
- The lights are found by `url` of `[lights]` in `config.toml`, for example `http://127.0.0.1:42011`: the small service beside BlinderKitten, on the same computer. Without it none of this happens and no page speaks of them.
- BlinderKitten is open only when the hall needs its lights. While it is closed nothing is changed and no page calls it a trouble; the scenes it told last stay in `lights-scenes.json`, so a song can be prepared without it.
- On the first page and on `/live` one tap stops the songs from changing the lights. The people at the lights have a switch of their own. While the wall has Resolume, nothing is sent either.

### After the song

Between two songs the background must not flash on with nobody playing, and the wall must not be dark either. It gets calm: only its lowest loop stays, as bright as it was, slower and without the jumps with the drums. When the lowest one is a photo, the first loop or drawing over it stays as well, so that something moves. A drawing that is calm does not answer the drums either. That happens where the course has the number 0, for example `background = [[0, 1], [312, 0]]`, best where the band gets quiet at the end. Without one it happens by itself two seconds after AbleSet has stopped; a shorter stop or a jump shows nothing. When AbleSet only does not answer, the background goes on, because the band can be playing.

The next background wakes it, and so does AbleSet when it plays on. When the song goes on by hand after a stop, a note of a phrase wakes it as well, and so does a slide with words that the wall shows; a last click in Presenter after a song whose texts come from its file does not. It gets calm again with an empty slide, when the text is turned off, and when another song comes. The theme says for all songs how calm it gets; these are the values it has without the lines:

```toml
[calm]
strength = 1.0    # so much of its light stays, 0.5 is half of it
speed = 0.25      # a quarter of its pace, 0 stands still
seconds = 4.0     # so long it takes
```

On the page a calm loop is as bright as on the wall, but goes on at its own pace.

The texts have to be read over it. White letters need a background that is dark or calm where they stand, so take a loop of the pace of the passage and lower the `strength` of bright ones before you change the text.
