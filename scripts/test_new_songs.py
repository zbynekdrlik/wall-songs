"""python3 -m unittest discover scripts"""

import unittest

from new_songs import LACKS, body, new_songs, title


def song(number: int, state: str) -> dict:
    return {"number": number, "title": "Koleda", "bpm": 90.0, "readiness": {"state": state}}


def status(*songs: dict, state: str = "known") -> dict:
    return {"state": "on", "event": {"state": state, "error": None, "songs": list(songs)}}


class NewSongs(unittest.TestCase):
    def test_only_a_song_that_somebody_has_to_prepare_gets_a_ticket(self):
        states = ["ready", "slides", "textless", "deckless", "differs", "broken", "unknown"]
        songs = [song(20 + i, state) for i, state in enumerate(states)]
        numbers = [song["number"] for song in new_songs(status(*songs), [])]
        self.assertEqual(numbers, [21, 22, 23])

    def test_a_song_gets_one_ticket_in_its_life(self):
        event = status(song(20, "slides"), song(163, "slides"), song(20, "slides"))
        self.assertEqual([song["number"] for song in new_songs(event, [])], [20, 163])
        # The title of the song may be corrected in AbleSet, its number stays.
        tickets = ["Prepare song 163 S iným názvom", "Prepare the songs PC", "020 Koleda"]
        self.assertEqual([song["number"] for song in new_songs(event, tickets)], [20])

    def test_the_title_of_a_ticket_is_found_again(self):
        event = status(song(20, "slides"))
        self.assertEqual(title(song(20, "slides")), "Prepare song 020 Koleda")
        self.assertEqual(new_songs(event, [title(song(20, "slides"))]), [])

    def test_an_event_that_is_not_known_is_not_an_empty_one(self):
        with self.assertRaisesRegex(ValueError, "off"):
            new_songs(status(state="off"), [])

    def test_while_ableset_is_off_there_is_nothing_to_do_and_nothing_wrong(self):
        for state in ["asking", "lost"]:
            # The songs are those that AbleSet said last; maybe the event is over.
            self.assertEqual(new_songs(status(song(20, "slides"), state=state), []), [])

    def test_the_ticket_says_what_is_missing_and_ends_with_the_owner(self):
        for state, lack in LACKS.items():
            text = body(song(20, state))
            self.assertIn(f"Song 020 is in the setlist of the next event and {lack}.", text)
            steps = [line for line in text.splitlines() if line.startswith("- [ ] ")]
            self.assertIn("The owner has seen a preview", steps[-1])


if __name__ == "__main__":
    unittest.main()
