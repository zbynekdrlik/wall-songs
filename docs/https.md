# The page under its public name

Beside its own port, 8940, which stays plain HTTP, wall-songs can serve the page over HTTPS under a name of the internet. So one address works in the hall and, through a tunnel with a login, from outside. The certificate comes from Let's Encrypt and renews itself. The tunnel, the login and the entries that lead the name to this PC are not part of wall-songs.

## Turn it on

1. The name in `config.toml`:

   ```toml
   [tls]
   name = "wsongssnv.newlevel.media"
   # port = 443
   ```

2. A token of Cloudflare that may write the DNS records of the zone the name is in and read the zone (`DNS Write` and `Zone Read`), and nothing else. It goes in over the standard input, never as an argument, which every user of the PC could see. On the PC, in a PowerShell of the user under whom wall-songs runs:

   ```powershell
   Get-Content token.txt | & C:\ProgramData\wall-songs\app\<version>\wall-songs.exe cloudflare-token 2>&1 | Out-Host
   ```

   It answers `the token is kept`, or why not. Then delete `token.txt`. The token is never shown again and is in no log.
3. Start wall-songs again: `[tls]` is read only at the start.

The first certificate takes about a minute. Let's Encrypt wants a proof that the name is ours: wall-songs writes a TXT record `_acme-challenge.<name>` at Cloudflare and removes it after the check. Nobody has to reach the PC from the internet for that; the PC has to reach `api.cloudflare.com` and `acme-v02.api.letsencrypt.org`.

## How it goes

`https` in `GET /api/status`, and `null` there without `[tls]`:

| Key | Value |
|---|---|
| `name` | the name in `config.toml` |
| `until` | until when the certificate is good, in seconds since 1970; `null` while there is none, and then nobody gets in |
| `error` | why nobody gets in, or why there is no newer certificate; `null` when all is well |

It is no trouble in `health`: the wall and the page on its own port do not depend on it.

- A new certificate is asked for 30 days before the end of the old one. Until the new one is there, the old one is shown, also one that has ended. The exchange cuts nobody off.
- After a failure it is tried again after a minute, then after two, and so on up to six hours. While there is no token, every five minutes. A start tries at once.
- Other programs of the computer can have pages of their own on the same port, each under its name and with its certificate, when they have `wstack-https` 0.31.0 or newer: SongPlayer and wall-bridge on songs-snv. One of them has the port and passes the visitors of the others on before the handshake. When it ends, such as for an update, the pages of the others are away for about a second. A program that has the port and does not share it keeps us away, `error` says so, and it is tried again every five seconds.
- Nobody knows which of the programs has the port, so a tunnel that goes to port 443 has to ask for the name of the page (`originServerName`). That of songs-snv goes to the plain port 8940 and is not concerned.
- `/mcp`, the tools for an AI, is not there under the public name, over HTTPS either.
- wall-songs answers only under names of ours: an address, a name without a dot, one that ends with `.lan` or `.local`, and `name`. Under any other it says 421, so a tunnel has to leave `name` in `Host`. What the pages follow live (`/api/ws`, `/api/live/ws`, `/api/live/picture`, `/api/live/sound`) is only for our own pages: what a browser sends in `Origin` has to be the name in `Host`, or the answer is 403.
- `tls` is changed only in the file: `PUT /api/config` refuses it.

## Check it after an install

`e2e/deployed.mjs` opens the pages in a real browser and wants the right version, live values and a clean console:

```sh
cd e2e && npm ci
node deployed.mjs http://songs-snv.lan:8940 <version>                                # directly
AT=<address of the PC> node deployed.mjs https://wsongssnv.newlevel.media <version>  # with its own certificate
AT=<address of Cloudflare> node deployed.mjs https://wsongssnv.newlevel.media <version>  # from the internet
```

The last one needs `CF_ACCESS`, the service token that gets a program through the login (zbynekdrlik/airuleset#1539). It gets into the environment by `airuleset.py secret exec`, never on the command line.

## What is kept

In `tls\` beside `config.toml`: `certificate.sealed` with its key, `account.sealed` for Let's Encrypt and `cloudflare-token.sealed`, `order.sealed` while a certificate is ordered and not here yet, and the key of the AI ([preparing](prepare.md#say-how-it-should-feel)), `ai-key.sealed`. Windows seals them for the user who runs wall-songs (DPAPI), so nobody else can open them, and the installer opens the folder only to this user and to administrators. Before wall-songs runs under another user, or with the folder on another PC, delete `tls\` and give the token again. On Linux only the rights of the files keep others away.

An account that cannot be opened is made anew by itself. When Let's Encrypt says that it does not know the account any more, delete `account.sealed`, and the next attempt makes a new one. Nobody is asked for a certificate while `tls\` cannot be written.

Versions before 0.1.9 do not know `[tls]` and refuse the whole file: put a `#` before its lines before you go back to one.
