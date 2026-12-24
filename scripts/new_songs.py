#!/usr/bin/env python3
"""Opens a ticket for every song of the next event that nobody has prepared.

    new_songs.py http://<the PC>:8940 owner/repository

wall-songs knows the event and what each of its songs lacks (`GET /api/status`). An AI works from
the tickets of the repository, so a song without one stays with its plain slides. A song gets one
ticket in its life: when the owner closes it without an animated text, the slides are enough.
"""

import json
import subprocess
import sys
import urllib.request

LABEL = "song"

# What a song can lack so that somebody has to prepare it. The others are mistakes in a text that
# is there, and the page of wall-songs names them.
LACKS = {
    "slides": "it has only the slides of Presenter, all with one type of animation",
    "textless": "it has no text: neither phrases for the notes of Ableton nor slides in Presenter",
    "deckless": "it has an animated text, but `decks.toml` gives its deck to another song, so no note can start it",
}


def title(song: dict) -> str:
    return f"Prepare song {song['number']:03} {song['title']}"


def new_songs(status: dict, titles: list[str]) -> list[dict]:
    """The songs of the event without a ticket, each once. `titles` are those of all tickets."""
    event = status["event"]
    if event["state"] in ("asking", "lost"):
        return []  # AbleSet is off, as on most days.
    if event["state"] != "known":
        raise ValueError(f"the next event is not known: {event['state']}, {event['error']}")
    have = {name.split()[2] for name in titles if name.startswith("Prepare song ")}
    songs = {f"{song['number']:03}": song for song in event["songs"]}
    lacks = {number: song for number, song in songs.items() if song["readiness"]["state"] in LACKS}
    return [song for number, song in lacks.items() if number not in have]


def body(song: dict) -> str:
    return f"""Part of #5 (songs of the nearest event are always prepared).

Song {song["number"]:03} is in the setlist of the next event and {LACKS[song["readiness"]["state"]]}.

Impact: at the event the hall sees this song without the animated text that the others have.

The steps, with everything they need, are in `docs/new-song.md`:

- [ ] The texts are read, and it is clear who starts the phrases: the notes of Ableton or the slides of Presenter
- [ ] A first version is written and looked at as pictures, phrase by phrase
- [ ] It ran on the songs PC with the song played, and its picture is at least as good as the one of Resolume at the same moment
- [ ] The owner has seen a preview and approved it

Scope-gate: separate-work
Dedup-checked: scripts/new_songs.py looks at the titles of all tickets with the label `{LABEL}`, open and closed
"""


def gh(*arguments: str) -> str:
    return subprocess.run(["gh", *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout


def main() -> int:
    service, repository = sys.argv[1:]
    with urllib.request.urlopen(f"{service}/api/status", timeout=10) as answer:
        status = json.load(answer)
    if status["state"] == "off":
        print("wall-songs is off, so it does not know the event")
        return 0
    listed = gh("issue", "list", "-R", repository, "--label", LABEL, "--state", "all",
                "--limit", "1000", "--json", "title")
    for song in new_songs(status, [ticket["title"] for ticket in json.loads(listed)]):
        print(gh("issue", "create", "-R", repository, "--label", LABEL, "--title", title(song),
                 "--body", body(song)).strip())
    return 0


if __name__ == "__main__":
    sys.exit(main())
