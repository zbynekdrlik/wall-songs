# The pictures in the network

wall-songs sends its two streams, and the switch its two sources, through a library for network video. There are two to choose from.

| Library | Where it comes from |
|---|---|
| the closed one, NDI 6 | its installer; used when `config.toml` says nothing |
| ours, nstack | a private repository; its file must not get into this one or into a release |

## Take ours, and back

1. Put the file into `C:\ProgramData\wall-songs\ndi\` with its version in the name, beside the one from before. No update touches that folder.
2. In `config.toml`:

   ```toml
   [ndi]
   runtime = "ndi/nstack-0.7.5.dll"
   ```
3. Start the task `wall-songs engine` again. The switch hears of the other name, ends and is there again within a minute, at once when its task is started by hand. What the wall takes over NDI stands still meanwhile, what it takes over Spout does not.

A new file under an old name does not do: an open file cannot be overwritten, and the switch would go on with the old one, because it only looks at the name.

`/api/status` says which one is at work, `output.runtime`, and the log of the switch says it for the switch (`nstack 0.7.5`). Back: name the file from before, or take the two lines out for the closed library, and start the task again.

nstack tells what happens to each stream, who comes and goes and what was lost and why. It is in the logs of both programs, with `nstack` before it. The closed library tells nothing.

songs-snv is on nstack since 24.12.2026 (zbynekdrlik/wall-songs#28), on 0.7.5 since 1.1.2027. Beside the closed library on the same PC, with nothing moving:

| | closed, 6.3.2 | nstack 0.5.3 | nstack 0.5.7 |
|---|---|---|---|
| sending a picture of the texts, median / 99 % | 3.1 / 7 ms | 2.8 / 5.2 ms | 0.5 / 1.5 ms |
| load of the service, the wall on wall-songs | about 130 % of a core | 54 % | 26 % |
| changes of the wall | 5 stalls of 2.5 s in about 2700 | none in 600 | none in 150 |

Not older than 0.7.5: before it, a source that only points to another one, as those of the switch, sent its own black picture to the receiver too, and a receiver on another computer could stand still after one or two pictures, 41 s the one time it was measured (zbynekdrlik/nstack#66). On songs-snv it was one of 1100 joins with 0.6.5 and none of 800 with 0.7.5. Before 0.6.2 the library looked for the clock of the network also on the networks that NDI may not use, when it was silent for 10 seconds, and on the songs PC that is the Dante network with the sound of the hall (zbynekdrlik/nstack#46). Before 0.5.7 the page counted too few receivers of the wall after quick starts of the switch. 0.6.0 sends as fast, with the same load, and had 32 changes without a stall. 0.6.1 says that a stream ended before its program is gone; before it, a source whose program ended right after it stayed in the lists of the others for up to 75 minutes (zbynekdrlik/nstack#44). It watches the clock of the PC besides, and says so after each start: `dsync keeps the clock of this computer`, `the clock of this computer has the time of N other computers`.

With loops and texts that move, the service needs about 85 % of a core while the wall is on wall-songs, and 60 % while it is on Resolume.

After a new file: the sending times and `dropped` in `/api/status`, `long gap` in the log, and receivers that come again and again, on another computer and on the songs PC itself, where Arena and the lights take our pictures:

```text
cargo run --release -p ws-ndi --example joins -- 400 1000 "Arena - TXT" "Arena - BG"
```

Leave 4 seconds for each join on the songs PC itself. At one second each, some joins in a row get nothing there, with every version: the trial leaves thousands of ended connections behind. The first join of a program is slow there as well, 4 seconds and more (1.1.2027).

For the songs PC it is built with `--target x86_64-pc-windows-gnu` and copied there.

## On the Map of the rig

`GET /api/status` says in `links` where our pictures go, in the form of dcontroller's `docs/rig-service-contract.md` (version 2, point 6), and dcontroller draws its Map from it. `to` is the full name of the source, as the network has it.

| `id` | Which picture | Direction |
|---|---|---|
| `texts`, `background` | the two streams of wall-songs | `down` |
| `wall-texts`, `wall-background` | the two that the LED wall takes, whichever program is on it | `down` |
| `resolume-texts`, `resolume-background` | those of Resolume, which the switch watches and shows | `up` |

- One is `off` only when nobody takes it and nothing is wrong with it. A broken one stays `on` and says why in `problems`.
- `detail` says how many programs take it. NDI does not tell a sender which computers they are.
- While Resolume itself sends under the names of the wall, only our two are there.

## Only the video network

The songs PC is in the network of the sound (Dante) too, which lets only programs of a list in. NDI uses every network that it finds, so it has to be told. In `C:\ProgramData\NDI\ndi-config.v1.json`, for every program of the PC, each from its next start:

```json
{ "ndi": { "adapters": { "allowed": ["<the address of the PC in the video network>"] } } }
```

It is set since 24.12.2026. Whoever changes the address of the PC has to change it there too, or nothing is sent.
