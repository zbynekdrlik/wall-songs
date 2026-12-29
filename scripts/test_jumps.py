"""python3 -m unittest discover scripts"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / ".claude/skills/song-design"))
from jumps import jumps  # noqa: E402


def lane(largest=1.6, **more):
    keys = [{"second": -0.2, "to": 0.9}, {"second": -0.06, "to": largest}, {"second": 0.1, "to": 1.0}]
    return {"set": "scale", "each": "sung", "keys": keys} | more


def song(*lanes):
    return {"bpm": 120.0, "motion": ["arrive", {"use": "out"}], "motions": {"out": {"words": list(lanes)}}}


PHRASE = {"number": 1, "text": "Silent holy night", "beats": 8, "sung": [0.5, 2.0, 4.0]}


class Jumps(unittest.TestCase):
    def test_a_word_is_largest_at_its_singing_and_not_in_the_middle_of_the_phrase(self):
        self.assertEqual(jumps(song(lane(only=-1)), PHRASE), [1.94])
        self.assertEqual(jumps(song(lane(only=[1, 2])), PHRASE), [0.19, 0.94])
        self.assertEqual(jumps(song(lane()), PHRASE), [0.19, 0.94, 1.94])

    def test_words_that_do_not_grow_need_no_look_of_their_own(self):
        self.assertEqual(jumps(song(lane(largest=1.1)), PHRASE), [])
        self.assertEqual(jumps(song(lane() | {"set": "opacity"}), PHRASE), [])
        self.assertEqual(jumps(song(), PHRASE), [])

    def test_a_word_of_the_upper_row_that_grows_by_a_seventh_is_looked_at(self):
        self.assertEqual(jumps(song(lane(largest=1.15, only=2)), PHRASE), [0.94])

    def test_the_motion_of_the_phrase_goes_before_that_of_the_song_and_its_own_lanes_count(self):
        self.assertEqual(jumps(song(lane()), PHRASE | {"motion": "arrive"}), [])
        self.assertEqual(jumps(song(), PHRASE | {"words": [lane(only=2)]}), [0.94])

    def test_keys_in_beats_and_a_growing_without_the_singing(self):
        keys = [{"beat": 1.0, "to": 1.5}, {"beat": 2.0, "to": 1.0}]
        self.assertEqual(jumps(song({"set": "scale", "keys": keys}), PHRASE), [0.5])


if __name__ == "__main__":
    unittest.main()
