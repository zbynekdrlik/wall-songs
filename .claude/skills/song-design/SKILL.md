---
name: song-design
description: Design rules of the owner and the designer for the look of a song in wall-songs, and the check that finds what breaks them. Use whenever a song is prepared, changed or shown - new song, song of the next event, texts, fonts, colours, backgrounds, motions - before anybody sees it.
---

# The look of a song

The owner and the designer said all of this while they went through the songs of 27.12.2026 on the wall (#1, #51, #53, #54). A song goes to them only when it keeps every rule. They should never have to say one of them twice. A new remark that is true for more than one song is added here in the same turn.

## Rules

**One song, one design**
- The same loop goes on through the whole song. Strong passages only get more light over it, in its colours (`live`, `over = "screen"`). Never another style or colour in the middle of a song.
- The pace of the loop is the pace of the song: a fast song needs a fast loop, a slow one a calm loop. The name says little of it, and nothing when it has no pace: in the slow 154 such a loop of particles was too fast for the owner (1.1.2027). Draw one text over it at 2 and 2.5 seconds and compare the two: that loop changed by 34 % of its brightness, the smoke that replaced it by 5 %.
- All backgrounds of a song are looked at side by side before it is saved.
- The backgrounds stand in the course of the song (`background` in `[course]`), not on the notes of Ableton: the first one at beat 0, so that it is there when the song begins, the others at the first beat of their passage.
- The first background is on the wall at once when the song starts, not two seconds later. wall-songs does it by itself for the one at beat 0.
- At the end of the song the background gets calm: number 0 where the band gets quiet or holds its last chord. No wild background between two songs, and no dark one either: it keeps its light and only goes slowly. So the lowest loop alone has to look good and bright enough.

**Colours come from the background**
- Look at the drawn background first and take the palette from it. The words get the lightest tint of its main colour, or a warm light tint (cream, light gold) on violet and blue. The shadow gets its darkest tint.
- One colour of the words for a song, at most one more for the chorus. No neon colours, also when the old clip in Resolume had one: it was taken over from there once and was wrong.
- Pure white dazzles in a calm song: `opacity` 0.82 for the words.
- The words are read easily over the brightest place of the background. If not, make the background darker (`strength`), then the shadow stronger. A light around the letters does not help.

**Lights of the hall**
- Every background names a colour scene of the lights (`lights`). The owner wants the lights to change in the same second as the background (28.12.2026, #83).
- Take the scene from the tool `lights` by the colours of the drawn background: `base` nearest to its large dark part, `effect` nearest to the light in it. Not by the colour of the words.
- All backgrounds of a song have the same scene. A second one only where the background itself changes its colour.
- When none fits, write the two missing colours on the ticket of the lights (zbynekdrlik/blinderkitten#49) and take the nearest one until it exists.

**Font**
- Sober and readable from the back of the hall, with all Slovak letters. No handwriting, nothing that looks like a book for children, no thin strokes.
- The letter I must not look like the number 1.
- Good so far: Nexa Heavy (taken for 010 instead of Cairo when the owner asked for a nicer font), Cairo Bold, Big Shoulders 800, Advent Pro Plain I. Refused: Dancing Script, Gabriela, Amerika.

**Size and place**
- When the size of a song changes, a word that jumps out changes with it: `check` draws it in its largest moment and wants 10 points of room to the edge.
- All texts of a song have about the same size, of one row or two (`size` in `[style]`, 0.40 to 0.45 was right). Only a really important phrase may be larger.
- Every text stands in the middle, up and down and sideways: as much room above its letters as below them. The accents of capitals and commas do not count. Small letters without a p, j or y in the last row stand lower than those with one; one line for all of them looked too high on the wall. Never cut by the edge of the wall, also while it comes.

**Motions**
- The words do not jump with the drums. In a fast song the background does (`pulse` of a loop, or a drawing), and the light around the words may follow the sound.
- A text never jumps and blinks at once. No light that runs over the words from left to right.
- Slow song: the whole text brightens slowly in its place, in about 0.9 s, and fades as slowly, in about a second (owner, 31.12.2026, song 010). It begins up to 0.4 s earlier for it, where the text before leaves room, so that it can be read when it is sung; where there is no room it brightens in 0.6 s. No shaking, no hits, no words one after another, no `rise` or `land`.
- The background of a fast song jumps with the bass drum so that everybody sees it (owner, 29.12.2026, song 153). A loop that flies out of the middle hides its own `pulse`; there `{ live = "rings", over = "screen", strength = 0.2 to 0.5 }` over it does it, in the colour of the song. How much depends on the words: gold ones on gold dots need 0.25 at most, a running text 0.3. Look at the brightest moment behind the key word. A loop with large shapes (lights, tiles) shows a `pulse` of 0.15 to 0.2 by itself and needs no dots: over gold lights they look grey and foreign (150). In a slow song the background does not jump at all: no `pulse`, also not a small one of 0.03, and no `live` drawing, because each of them answers the drums. The chorus only gets the same loop brighter (`strength`). Its words have no coloured light around them either (owner, 31.12.2026, song 010).
- Fast song (from about 110 beats a minute): the texts are quick too (owner, 29.12.2026, song 153). The whole text is there within half a second, before it is sung, because the hall reads ahead: the upper row flies in from the left, the lower one half a beat later from the right; one row by its words. They start inside of the wall, about three letters aside, never outside of it.
- The word that is sung turns to a soft gold for a moment (`accent` with `each = "sung"`). It does not grow then: words that grow touch the next one, and what jumps does not blink.
- A short call (the title, up to four words) may go further: each word flies in only as it is sung, and the key word then stands alone in the middle, large and golden. While one word is not there yet, the others still stand in the middle. On the wall a word that begins with its singing is seen too late: it stands in full about 0.06 s before it is sung, so it begins 0.18 s before (owner, in the hall, 29.12.2026).
- In a longer text no word leaves its row to stand alone, also not a strong last one: tried in song 153 and refused by the owner. The text stays whole and the word only turns golden.
- The motion changes with the part of the song, and a stressed word stands out (owner, 29.12.2026, song 142). It stays one design: the same font, colours and loop.
  - The chorus comes another way than the verse. In a fast song the rows of the verse fly in from the sides, and the text of the chorus comes out of the depth, all of it at once, in 0.2 s (`z` from -16 to 0). Words that land from the front one after another touch each other on their way, and the upper of two rows is cut.
  - At most one stressed word in a text, where the singer has the stress: measure in the singer's own track how long and how loud every word is sung, and take the one that is held or loudest and also carries the meaning. The first verse gets none or one, so that the chorus is more than it. A short answer that comes again and again gets none.
  - The stressed word grows in its own row and the others of the row make room for it: half of what it gains, to each side, at the same time (`x`). It is largest 0.06 s before it is sung: 1.35 in one row, 1.2 in the lower of two, 1.15 in the upper one (1.1 where a tall font leaves less than 10 points); then it stays at 1.18, 1.12 or 1.1 and in the second colour until the text goes. In the lower row it moves down a little while it is largest, so that its accent does not touch the row above.
  - A quiet song of worship has no stressed word: the owner had all of them taken out of 016 and of 154 (60 and 66 beats a minute, 1.1.2027). Another slow song gets one only after they said so.
  - In a slow song all of this is soft: the stressed word takes the second colour and grows to 1.08 within half a second, without a hit. The chorus may come softly out of the depth in 0.6 s (`z` from -9), but in 010 the owner wanted slow fades instead, for all of its texts. The second colour has to be another one than that of the background: light blue was lost on blue, a warm cream stood out, on blue-green as well (008); on violet and on dark gold a deeper gold does it.
  - Fast song, one sound that is held ("ooo") before the words that answer it (owner, 1.1.2027, song 153): two texts of their own. The held sound is one long row of its letter that runs alone from right to left and fills the wall for as long as it is sung, fast at first so that three letters are there when it begins. Then it is gone, and the answer pops up alone in the middle, large and golden. A song file has it as two phrases, the second 0.25 s before its first word.
  - A text that wraps by itself gets its line break written, or the wrong words make room.
- `song.py quick <song.toml> <new.toml> <colour>` writes the rows and the colour of the sung word into a song; texts that go further are written by hand after it.
- A text that is on for many seconds, above all the last one, is sharp: no strong light around it.
- Few effects. When in doubt, leave it out.

## Way of working

1. Songs and their order: the nearest event in AbleSet (tool `event`). Read the song (`read_song`) and its tempo.
2. Choose the loop first (`loops`, `show_loops`), draw it, take the palette and the scene of the lights from it, then font, size and motions.
3. Draw every phrase and look at the sheet yourself:
   `python3 .claude/skills/song-design/song.py sheet <address> <draft.toml> <picture.png> [second] [background]`
4. `python3 .claude/skills/song-design/song.py check <address> <draft.toml>` must find nothing. What stays on purpose is named to the owner with its reason.
5. Once the song was played whole, no slide of Presenter may be without its text on the wall:
   `python3 .claude/skills/song-design/song.py slides <draft.toml> <notes.txt>`. The notes of the day are in `logs/` on the songs PC; they hold the texts of the band, so they stay in the scratchpad. Ableton starts some words of a song by the layers for decoration (channel 15), which wall-songs does not read: such a song gets its texts from its own course.
6. Draw the first second of an arrival as well (`sheet` with 0.05, 0.15, 0.3): nothing may be cut.
7. Time the texts by the singing (owner, 26.12.2026), not by the notes: they come up to a second too early or too late. The song has to be played once while wall-songs records, with the singing; or ask fohmixer for the vocal tracks of the band, one singer is enough, and lay them beside the notes with
   `python3 scripts/voice.py <address> <song> <first beat> <folder> <voice.flac> ...`
   A voice file need not begin with the song: those of 29.12.2026 began 0.07 to 2.9 s before it. Lay it over the mix of the band first (cross-correlation), before any time is taken from it.
   Check the first beat before you trust it, a table of places was wrong once (28.12.2026): the first words come 0.4 to 0.9 s after the notes of Ableton (or the slides) in every song so far, and a voice that begins after a silence begins on the beat or half of it. A song that is far from that has a wrong first beat.
   The file goes into `recordings` on the PC, then `Časovať texty podľa spevu` on the side `Priebeh`, look at the yellow texts, save. After that take the file away again, so that the page plays the whole band. The voices alone are heard better than with the band around them.
   No yellow text is left to the owner. Where two sing at once, hear it again from one singer's track alone: `wall-songs words` with that text and its neighbours answers for that place ([by hand](../../../docs/words.md#by-hand)). For a text that comes again and again with other last words ask it at each repetition; the one it is surest of is right.
8. Save with `write_song`, then do steps 3 and 4 for **every** song of the event, not only for the one that was changed. A remark about one song is checked in all the others at once.
9. Before a song goes to the owner, look at `Priebeh` on its page: the line under the player has to say `Takto skladba hrala` with the right day, and never that other music was in the hall. While the hall is closed the recording has whatever plays there, and the owner once got a foreign song that way (28.12.2026). Then ask fohmixer for the band's own mix of the song and lay it at the moment of the play, with the drums of that play beside it.

The text of a song never goes into the repository, into a ticket or into a test: drafts and pictures stay in the scratchpad.
