"""When a phrase or a word of it is largest, and whether the phrase runs over the wall."""

# A word that grows less than this stays where the whole text has its room.
LARGER = 1.12


def lanes(song, one, *parts):
    """What moves the `parts` of a phrase: its motions, and what it has of its own."""
    used = one.get("motion", song.get("motion")) or []
    for motion in used if isinstance(used, list) else [used]:
        name = motion["use"] if isinstance(motion, dict) else motion
        made = song.get("motions", {}).get(name, {})
        yield from (lane for part in parts for lane in made.get(part, []))
    yield from (lane for part in parts for lane in one.get(part, []))


def travels(song, one):
    """Whether the whole phrase goes sideways for most of its time, as a row that is longer than the wall."""
    beat = 60 / song["bpm"]
    for lane in lanes(song, one, "whole"):
        keys = lane.get("keys", [])
        if lane.get("set") == "x" and len({key["to"] for key in keys}) > 1:
            last = keys[-1]["second"] if "second" in keys[-1] else keys[-1]["beat"] * beat
            if last > one.get("beats", 8) * beat / 2:
                return True
    return False


def jumps(song, one):
    """The seconds of a phrase in which it or one of its words is much larger than it stands."""
    beat = 60 / song["bpm"]
    sung = one.get("sung", [])
    found = set()
    for lane in lanes(song, one, "whole", "words"):
        # With one key it is a size and no growing.
        if lane.get("set") != "scale" or len(lane.get("keys", [])) < 2:
            continue
        most = max(lane["keys"], key=lambda key: key["to"])
        if most["to"] < LARGER:
            continue
        at = most["second"] if "second" in most else most["beat"] * beat
        only = lane.get("only", list(range(1, len(sung) + 1)))
        if lane.get("each") != "sung":
            found.add(round(at, 3))
            continue
        for word in only if isinstance(only, list) else [only]:
            place = word - 1 if word > 0 else len(sung) + word
            if 0 <= place < len(sung):
                found.add(round(sung[place] * beat + at, 3))
    return sorted(second for second in found if second >= 0)
