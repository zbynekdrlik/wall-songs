# The pictures for a Resolume on the same computer

Spout hands a picture from one program to another on the graphics card, without the network. wall-songs sends its two pictures there too when `config.toml` says so:

```toml
[spout]
texts = "wall-songs TXT"
background = "wall-songs BG"
```

- Both names can be left out, these are the ones it takes then. Without `[spout]` nothing goes out there.
- NDI goes on beside it as before. The lights and the switch of the wall ([`wall.md`](wall.md)) need it. The switch does not touch Spout: a Resolume that takes wall-songs from there has it always, whatever the wall shows.
- Resolume lists the sources as `SPOUT_wall-songs TXT` and `SPOUT_wall-songs BG`. The alpha is premultiplied, which is what Resolume expects when nobody changed it in the clip.
- Windows only. Elsewhere the page says so.

## When it does not go

The page and `output.spout`, `backgrounds.output.spout` in `/api/status` say whether it sends, how many pictures a second, how long one takes, and why not. It is tried again every 5 seconds.

| `error` | What to do |
|---|---|
| `another program sends over Spout as "…"` | that program ends, or one of the two gets another name. wall-songs never takes the name with a number behind it, because Resolume would go on showing the other one |
| `this computer has no graphics card …` | a real card is needed; a software one is not taken |
| `Spout does not hand "…" over: …, it is <program>` | that program keeps the lock of the picture: start it again |

A program that is killed in the middle of a picture can leave its lock behind, and Resolume then waits for it. So the installer asks wall-songs to leave first (`POST /api/wall/leave`), which takes the two sources away for 10 seconds.

## The crate

`crates/spout-out` stands alone and knows nothing of wall-songs. It is on its way to vstack (zbynekdrlik/wall-songs#112); then this repository takes it from there and the copy here goes. Its rules come from SongPlayer, each with a test. The library of Spout itself is in `crates/spout-out/vendor/spout2`, unchanged, with its licence.

Never try a receiver of your own on a computer where such a source is in use: what Resolume sees is in its own list of sources.
