# The pictures in the network

wall-songs sends its two streams, and the switch its two sources, through a library for network video. There are two to choose from.

| Library | Where it comes from |
|---|---|
| the closed one, NDI 6 | its installer; used when `config.toml` says nothing |
| ours, nstack | a private repository; its file must not get into this one or into a release |

## Take ours, and back

1. Put `nstack.dll` into `C:\ProgramData\wall-songs\ndi\`. No update touches that folder.
2. In `config.toml`:

   ```toml
   [ndi]
   runtime = "ndi/nstack.dll"
   ```
3. Start the task `wall-songs engine` again. The switch hears of it, ends and is there again within a minute; the wall keeps its picture meanwhile.

`/api/status` says which one is at work, `output.runtime`. Back: take the two lines out and start the task again.

nstack tells what happens to each stream, who comes and goes and what was lost and why. It is in the logs of both programs, with `nstack` before it. The closed library tells nothing.

Tried on the songs PC on 24.12.2026 with nstack 0.5.2 (zbynekdrlik/wall-songs#28): the receivers find everything by themselves and 300 changes of the wall had no gap over 50 ms, but a picture of the texts takes 12 ms to send instead of 3, so pictures were left out. Until that is solved (zbynekdrlik/nstack#29) the closed one stays.

## Only the video network

The songs PC is in the network of the sound (Dante) too, which lets only programs of a list in. NDI uses every network that it finds, so it has to be told. In `C:\ProgramData\NDI\ndi-config.v1.json`, for every program of the PC, each from its next start:

```json
{ "ndi": { "adapters": { "allowed": ["<the address of the PC in the video network>"] } } }
```

It is set since 24.12.2026. Whoever changes the address of the PC has to change it there too, or nothing is sent.
