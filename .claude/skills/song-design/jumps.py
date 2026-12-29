"""When a word of a phrase is largest."""

# A word that grows less than this stays where the whole text has its room.
LARGER = 1.12


def lanes(song, one):
    """What moves the words of a phrase: its motions, and what it has of its own."""
    used = one.get("motion", song.get("motion")) or []
    for motion in used if isinstance(used, list) else [used]:
        name = motion["use"] if isinstance(motion, dict) else motion
        yield from song.get("motions", {}).get(name, {}).get("words", [])
    yield from one.get("words", [])


def jumps(song, one):
    """The seconds of a phrase in which one of its words is much larger than it stands."""
    beat = 60 / song["bpm"]
    sung = one.get("sung", [])
    found = set()
    for lane in lanes(song, one):
        if lane.get("set") != "scale" or not lane.get("keys"):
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
