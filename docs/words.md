# When the words are sung

The texts of a song are known, only their time is not. `Časovať texty podľa spevu` on the side [`Priebeh`](prepare.md#the-course-of-the-whole-song) finds it in the recording: a network says for every fiftieth of a second how much it sounds like each letter, and of all ways in which the letters of the song can go through that, one after another, the likeliest is taken. Every second from the note of a text to its last word makes a way a little less likely, so that the words of a text stay together and a text that is sung twice begins at the first time. Nothing goes to the internet.

## The network

`mrfakename/w2v-bert-2.0-music-lyrics-ctc` (MIT) from huggingface.co hears lyrics in a full mix, in many languages. Three of its files belong into the folder `words` of the root directory (`C:\ProgramData\wall-songs\words`); without them the button is not there.

| File | Size | sha256 |
|---|---|---|
| `model.safetensors` | 2.3 GB | `4293e75411c7fca47d553a0237fefe37694bf004253e9e4fe6fd7c84483d5b9d` |
| `config.json` | 2 kB | `e6783eb91bda47dac26e32c7ed0abf8cbaf8d558b28fa3e85788030b76b11e55` |
| `vocab.json` | 12 kB | `2d9fa2ffb8a0b24ddc33cd30b6a7217dcda08a0a55115d50df9cd9ee23aae6ff` |

The numbers in `model.safetensors` may be halves (`F16`) as well, which is half the size.

## What it needs and what it gives

- A recording with singing. Ableton's own tracks without the singers have none.
- The right words in the right order. The order and about the right time come from the timeline: each text is looked for up to 4 seconds around the time in which it is on there. A text that is missing on the timeline makes those beside it less certain.
- It works in a process of its own (`wall-songs words`) at the lowest priority, needs about 3 GB of memory while it does, and ends when the band begins to play. A song takes about two minutes on songs-snv (28.12.2026), and the picture stays at 60 a second meanwhile.

A text begins a quarter of a second before its first word. What was not heard well stays where it was and is marked for a person.

The phrase of a text that was heard well also gets the time of each of its words (`sung`), and [motions can go with them](songs.md#with-the-singing). A phrase that is sung several times has one set of times: the one in the middle of those that were heard well.

Tried with 16 public songs with real singing in four languages (855 lines, 27.12.2026): the first word of a line was at most 0.2 s wrong in 96 % and 0.3 s in 97 %, and any word at most 0.1 s in 89 %. Among the nine tenths of the lines that it was sure of, the first word was within 0.3 s in 99.3 %.

It cannot know that somebody sings the same line again when the timeline has it only once: half of such lines were found at the wrong one of the two, and it was sure of them. So each repetition needs its own text on the timeline.

## By hand

`wall-songs words < question.json` answers one question, line by line:

```json
{"network": "/path/of/words", "sound": [["/path/of/song.wav", 0.0, 240.0]],
 "lines": [{"words": ["Narodil", "sa", "Kristus", "Pán"], "from": 1.0, "to": 9.0, "due": 1.5}]}
```

`{"heard": 0.4}` says how far it is, and the last line is `{"found": [{"words": [1.62, 2.1, 2.3, 2.9], "sure": 0.8}]}` with the second of each word, or `{"found": null}` when the lines do not fit.
