#!/usr/bin/env python3
"""Draws every phrase of a song file on one sheet, and finds what breaks the design rules.

song.py sheet <address> <song.toml> <picture.png> [second] [background]
song.py check <address> <song.toml>
song.py slides <song.toml> <notes.txt>
song.py quick <song.toml> <new.toml> <colour of the sung word>

The address is that of wall-songs, http://<computer>:8940. Nothing is saved there: the file goes
as a draft with every question. Needs Pillow. The notes are the record of a day in which the song
was played whole, `logs/notes.<date>.txt` of wall-songs (docs/notes.md). `quick` writes the
motions of a fast song: rows that fly in, and a colour that goes with the singing.
"""

import base64
import io
import json
import re
import sys
import tomllib
import unicodedata
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime

from PIL import Image, ImageDraw

from jumps import jumps, travels

# The part of the picture of 1920 x 1080 that a wall of 2560 x 380 shows.
WALL = 1920 * 380 / 2560
LIVELY = {"slam", "land", "pop", "drop", "cascade", "rise", "crack", "ripple", "twitch", "glitch", "punch",
          "sung-word", "sung-hit", "sung-shine", "sung-colour"}
JUMPING = {"punch", "ripple", "crack", "pulse", "twitch"}
LIGHTS = {"light", "breathe", "flash", "settle"}
SLOW = 80
LONG = 8.0
TRACKS = {"14": "main", "9": "second"}


def call(address, name, arguments):
    ask = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}}
    headers = {"content-type": "application/json", "accept": "application/json, text/event-stream"}
    request = urllib.request.Request(address.rstrip("/") + "/mcp", json.dumps(ask).encode(), headers)
    with urllib.request.urlopen(request, timeout=60) as answer:
        text = answer.read().decode()
    said = json.loads(text[text.index("{") :].splitlines()[0])
    if "error" in said:
        raise SystemExit(str(said["error"])[:500])
    return said["result"]["content"]


def draw(address, draft, song, track, phrase, second, behind=None):
    arguments = {"song": song, "draft": draft, "track": track, "phrase": phrase, "second": second}
    if behind is not None:
        arguments["behind"] = behind
    content = call(address, "draw_phrase", arguments)
    for part in content:
        if part["type"] == "image":
            return Image.open(io.BytesIO(base64.b64decode(part["data"]))).convert("RGB")
    raise SystemExit(f"{track} {phrase}: {content[0].get('text', '')[:300]}")


def phrases(song):
    every = [(one["number"], track != "second", track, one) for track in ("second", "main") for one in song.get(track, [])]
    return [(track, one) for _, _, track, one in sorted(every, key=lambda one: one[:3])]


def sheet(address, file, picture, second=2.0, behind=1):
    draft = open(file, encoding="utf-8").read()
    song = tomllib.loads(draft)
    every = phrases(song)
    with ThreadPoolExecutor(3) as pool:
        images = list(pool.map(lambda one: draw(address, draft, song["number"], one[0], one[1]["number"], second, behind), every))
    width, height = 620, round(620 * WALL / 1920)
    whole = Image.new("RGB", (3 * (width + 4), (len(every) + 2) // 3 * (height + 4)), "#666")
    for place, ((track, one), image) in enumerate(zip(every, images)):
        points = image.height / 1080
        image = image.crop((0, round((540 - WALL / 2) * points), image.width, round((540 + WALL / 2) * points))).resize((width, height))
        ImageDraw.Draw(image).text((3, 2), f"{track[0]}{one['number']}", fill="#ff0")
        whole.paste(image, (place % 3 * (width + 4), place // 3 * (height + 4)))
    whole.save(picture)
    print(f"{len(every)} phrases on {picture}")


def names(motion):
    motion = motion if isinstance(motion, list) else [motion] if motion else []
    return {one["use"] if isinstance(one, dict) else one for one in motion}


def is_plain(text):
    """Small letters without a capital that has an accent, and without a comma."""
    accents = any(one.isupper() and len(unicodedata.normalize("NFD", one)) > 1 for one in text)
    return not (accents or text.isupper() or set(text) & set(",;"))


def measure(address, draft, song, track, one, second=None):
    """How far the text is from the middle, how high its letters are and how much room is free."""
    lasts = one.get("beats", 8) * 60 / song["bpm"]
    if second is None:
        second = min(2.0, max(min(0.7, lasts * 0.8), lasts * 0.5))
    image = draw(address, draft, song["number"], track, one["number"], second).convert("L")
    points = 1080 / image.height
    most = image.getextrema()[1]
    if most < 60:
        return None
    ink = image.point(lambda value: 255 if value > most * 0.62 else 0)
    box = ink.getbbox()
    rows = list(ink.resize((1, image.height), Image.BOX).getdata())
    # The bodies of the letters: accents and tails cover little of a row.
    bodies = []
    for y, value in enumerate(rows):
        near = max(rows[max(0, y - round(60 / points)) : y + round(60 / points)])
        if value > max(4, near * 0.36):
            if bodies and bodies[-1][1] >= y - 2:
                bodies[-1][1] = y
            else:
                bodies.append([y, y])
    bodies = [body for body in bodies if (body[1] - body[0]) * points > 25]
    if not bodies:
        return None
    middle = (bodies[0][0] + bodies[-1][1] + 1) / 2 * points - 540
    return {
        "down": middle,
        "ink": (box[1] + box[3]) / 2 * points - 540,
        "side": (box[0] + box[2]) / 2 * points - 960,
        "high": max(end - start + 1 for start, end in bodies) * points,
        "free": min(box[1] * points - (540 - WALL / 2), 540 + WALL / 2 - box[3] * points),
    }


def check(address, file):
    draft = open(file, encoding="utf-8").read()
    song = tomllib.loads(draft)
    found = []
    lowest = {}
    for one in song.get("background", []):
        first = one["loops"][0]
        lowest.setdefault(first.get("file") or first.get("live"), []).append(one["number"])
    if len(lowest) > 1:
        found.append(f"one song, one design: {len(lowest)} different lowest loops: {lowest}")
    scenes = {scene["id"] for scene in json.loads(call(address, "lights", {})[0]["text"])}
    for one in song.get("background", []):
        if "lights" not in one:
            found.append(f"background {one['number']}: no colour scene of the lights goes with it")
        elif scenes and one["lights"] not in scenes:
            found.append(f"background {one['number']}: the lights have no scene {one['lights']}")
        elif not scenes:
            found.append(f"background {one['number']}: the lights do not say whether they have {one['lights']}")
    behind = song.get("course", {}).get("background", [])
    if not song.get("background") or song.get("led_by") == "presenter":
        pass  # none, or the slides of Presenter start them
    elif not behind:
        found.append("the backgrounds go by the notes of Ableton, not by the course of the song")
    else:
        if behind[0][0] != 0:
            found.append(f"no background from beat 0 on, the first one comes at {behind[0][0]}")
        if behind[-1][1] != 0:
            found.append("the background does not get calm at the end: the last step in the course has to be 0")
    colours = {song.get("style", {}).get("colour")} | {one["lock"]["colour"] for _, one in phrases(song) if "colour" in one.get("lock", {})}
    if len(colours - {None}) > 2:
        found.append(f"more than two colours of the words: {sorted(colours - {None})}")
    slow = song["bpm"] < SLOW
    for track, one in phrases(song):
        name = f"{track} {one['number']}"
        used = names(one.get("motion", song.get("motion")))
        if used & JUMPING:
            found.append(f"{name}: the words jump with the drums: {sorted(used & JUMPING)}")
        if slow and used & LIVELY - JUMPING:
            found.append(f"{name}: too lively for {song['bpm']} beats a minute: {sorted(used & LIVELY - JUMPING)}")
        sung = {motion for motion in used if motion.startswith("sung-")}
        if sung and len(one.get("sung", [])) != len(one["text"].split()):
            found.append(f"{name}: nobody knows when its words are sung: {sorted(sung)}")
        if one.get("beats", 0) * 60 / song["bpm"] > LONG and used & LIGHTS:
            found.append(f"{name}: is on for more than {LONG:.0f} s and has a light around it: {sorted(used & LIGHTS)}")
    with ThreadPoolExecutor(4) as pool:
        measured = list(pool.map(lambda one: measure(address, draft, song, *one), phrases(song)))
        largest = [(track, one, second) for track, one in phrases(song) for second in jumps(song, one)]
        grown = list(pool.map(lambda one: measure(address, draft, song, *one), largest))
    for (track, one, second), got in zip(largest, grown):
        # The light around a large word needs its room as well.
        if got and got["free"] < 10:
            found.append(f"{track} {one['number']}: only {got['free']:.0f} points from the edge of the wall while a word is large, {second:.2f} s after the phrase begins")
    seen = [(f"{track} {one['number']}", got) for (track, one), got in zip(phrases(song), measured) if got]
    if len(seen) < len(measured):
        found.append(f"{len(measured) - len(seen)} phrases could not be measured, look at the sheet")
    theme = tomllib.loads(call(address, "style", {})[0]["text"].split("\n# Songs")[0])
    small = not (theme.get("style", {}) | song.get("style", {})).get("capitals", False)
    # Nothing in these is higher or lower than the letters that have to be in the middle.
    plain = {f"{track} {one['number']}" for track, one in phrases(song) if small and is_plain(one["text"])}
    # A row that runs over the wall is never in its middle, and only a part of it is seen.
    running = {f"{track} {one['number']}" for track, one in phrases(song) if travels(song, one)}
    for name, got in seen:
        # The bodies of small letters are lower than the whole text with its tall ones.
        if not (-6 <= got["down"] <= (22 if small else 6)):
            found.append(f"{name}: {got['down']:+.0f} points from the middle, up or down")
        elif name in plain and abs(got["ink"]) > 6:
            found.append(f"{name}: {got['ink']:+.0f} points from the middle: not the same room above and below")
        if name not in running and abs(got["side"]) > 8:
            found.append(f"{name}: {got['side']:+.0f} points from the middle, sideways")
        if got["free"] < 5:
            found.append(f"{name}: only {got['free']:.0f} points from the edge of the wall")
    # The body of a small letter is lower than that of a capital in the same size.
    capitals = {f"{track} {one['number']}" for track, one in phrases(song) if not small or one["text"].isupper()}
    for kind, some in (("capitals", capitals), ("small letters", {name for name, _ in seen} - capitals)):
        high = sorted(got["high"] for name, got in seen if name in some - running)
        if high and high[-1] > high[0] * 1.5:
            found.append(f"sizes differ: {kind} from {high[0]:.0f} to {high[-1]:.0f} points")
    print("\n".join(found) if found else f"{len(seen)} phrases, nothing found")
    return 1 if found else 0


def runs(number, notes):
    """The runs of a song in the record of a day: what came at which beat of AbleSet."""
    found, run = [], None
    for line in open(notes, encoding="utf-8"):
        moment, _, what = line.rstrip("\n").partition("Z ")
        at = re.match(r"at (\d+) ([\d.]+) ([\d.]+)", what)
        if what.startswith("at ") or not what:
            if not at or int(at[1]) != number:
                run = None
                continue
        elif run is None:
            continue
        now = datetime.fromisoformat(moment[:26]).timestamp()
        beat = run["beat"] + (now - run["now"]) * run["bpm"] / 60 if run else None
        if at:
            if beat is None or abs(float(at[2]) - beat) > 0.75:
                run = {"events": []}
                found.append(run)
            run.update(beat=float(at[2]), now=now, bpm=float(at[3]))
        elif slide := re.match(r"text (\d+|-) ?(.*)", what):
            run["events"].append((beat, "slide", slide[2].replace("\\n", " ")))
        elif (note := re.match(r"(\d+) (\d+) ([1-9]\d*)", what)) and note[1] in TRACKS and int(note[2]) < 99:
            run["events"].append((beat, TRACKS[note[1]], int(note[2]) + 1))
    return found


def words(text):
    plain = unicodedata.normalize("NFKD", text.lower()).encode("ascii", "ignore").decode()
    return set(re.findall(r"[a-z0-9]+", plain))


def slides(file, notes):
    """The slides of Presenter whose words were not on the wall while they were on."""
    song = tomllib.loads(open(file, encoding="utf-8").read())
    run = max(runs(song["number"], notes), key=lambda run: len(run["events"]), default={"events": []})
    shown = [(beat, text) for beat, kind, text in run["events"] if kind == "slide"]
    if not any(text for _, text in shown):
        print("Presenter showed no slide of this song on that day")
        return 1
    every = {(track, one["number"]): one for track, one in phrases(song)}
    texts = [(beat, track, phrase) for track in TRACKS.values() for beat, phrase in song.get("course", {}).get(track, [])]
    texts = sorted(texts or [event for event in run["events"] if event[1] != "slide"])
    on = []
    for place, (beat, track, phrase) in enumerate(texts):
        if one := every.get((track, phrase)):
            following = next((other[0] for other in texts[place + 1 :] if other[1] == track), float("inf"))
            on.append((beat, min(following, beat + one.get("beats", float("inf"))), words(one["text"])))
    found = 0
    for (beat, text), (end, _) in zip(shown, [*shown[1:], (shown[-1][0] + 8, "")]):
        seen = set().union(*(there for start, last, there in on if start < end + 1.5 and last > beat - 1.5))
        missing = words(text) - seen
        if len(missing) > max(1, len(words(text)) / 3):
            found += 1
            print(f"beat {beat:.0f} to {end:.0f}: the slide says what the wall does not: {text}")
    print(f"{sum(bool(text) for _, text in shown)} slides, {found} without their text on the wall")
    return 1 if found else 0


# The motions of a fast song that no phrase has to say for itself.
QUICK = '''[motions.sing]
label = "Slovo zozlatne, keď sa spieva"
says = "Každé slovo v okamihu, keď zaznie, na chvíľu zmení farbu. Neskáče."
feel = "joyful"
about = "Every word takes the second colour for a moment when it is sung. It stays in its place, so that no word touches the next one."
[[motions.sing.words]]
set = "accent"
each = "sung"
keys = [{ second = -0.05, to = 0 }, { second = 0.04, to = 1 }, { second = 0.3, to = 1 }, { second = 0.7, to = 0, ease = "smooth" }]

[motions.call]
label = "Slovo vyskočí"
says = "Jedno slovo vyskočí v strede steny presne vtedy, keď zaznie."
feel = "joyful"
about = "For a text of one word: it pops up in the middle in the moment in which it is sung."
[[motions.call.words]]
set = "opacity"
keys = [{ second = 0, to = 0 }, { second = 0.06, to = 1 }]
[[motions.call.words]]
set = "scale"
each = "sung"
keys = [{ second = -0.25, to = 0.75 }, { second = 0.02, to = 1.2, ease = "in" }, { second = 0.2, to = 1, ease = "smooth" }]

'''
# So far a row flies, in heights of a capital letter: from inside of the wall.
FAR = 3.2


def rows_fly_in(track, rows):
    """The first row comes from the left, the second one half a beat later from the right."""
    lanes, before = [], 0
    for count, side, start, end in zip(rows, (-FAR, FAR), (0.0, 0.42), (0.42, 0.92)):
        only = list(range(before + 1, before + count + 1))
        before += count
        for lane, keys in (
            ("x", f'{{ beat = {start}, to = {side} }}, {{ beat = {end}, to = 0, ease = "out" }}'),
            ("opacity", f"{{ beat = {start}, to = 0 }}, {{ beat = {start + 0.25:.2f}, to = 1 }}"),
        ):
            lanes.append(f'[[{track}.words]]\nset = "{lane}"\nonly = {only}\nkeys = [{keys}]')
    return "\n".join(lanes)


def quick(file, new, colour):
    text = open(file, encoding="utf-8").read()
    song = tomllib.loads(text)
    if any("motion" in one for _, one in phrases(song)):
        raise SystemExit("some phrases have motions of their own: they are changed by hand")
    text, found = re.subn(r'(?m)^accent = "#\w+"', f'accent = "{colour}"', text, count=1)
    if not found:
        raise SystemExit("[style] has no `accent`")
    first = min(text.index(f"[[{track}]]") for track in ("main", "second") if song.get(track))
    text = text[:first] + QUICK + text[first:]
    for track, one in phrases(song):
        rows = [len(row.split()) for row in one["text"].split("\n")]
        if len(rows) > 2 or (sum(rows) > 1 and not one.get("sung")):
            raise SystemExit(f"{track} {one['number']}: more than two rows, or no times of the words")
        own = ['motion = ["call", "light", "leave"]']
        if sum(rows) > 1:
            own = ['motion = ["sing", "light", { use = "drift", strength = 0.4 }, "leave"]']
            own.append(rows_fly_in(track, rows if len(rows) == 2 else [1, rows[0] - 1]))
        head = re.search(rf"(?m)^\[\[{track}\]\]\nnumber = {one['number']}\n", text)
        end = text.index("\n\n", head.start())
        text = "\n".join([text[:end], *own]) + text[end:]
    tomllib.loads(text)
    open(new, "w", encoding="utf-8").write(text)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["sheet", address, file, picture, *rest]:
            sheet(address, file, picture, *[kind(one) for kind, one in zip((float, int), rest)])
        case ["check", address, file]:
            sys.exit(check(address, file))
        case ["slides", file, notes]:
            sys.exit(slides(file, notes))
        case ["quick", file, new, colour]:
            quick(file, new, colour)
        case _:
            sys.exit(__doc__)
