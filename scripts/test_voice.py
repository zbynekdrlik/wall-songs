"""python3 -m unittest discover scripts"""

import unittest

from voice import filters, name_of


class Voice(unittest.TestCase):
    def test_a_recording_is_called_by_its_first_sample_three_seconds_before_the_song(self):
        # 2 January 1970, 0:00:01.25
        self.assertEqual(name_of(86_401_250_000), "1970-01-01T23-59-58.250000Z.wav")

    def test_every_voice_comes_at_its_beat_and_the_sound_ends_after_the_song(self):
        how = filters(2, 4.0, 240.0, 120.0)
        self.assertIn("[v0][v1]amix=inputs=2", how)
        self.assertIn("[1]aresample=96000", how)
        # Three seconds and four beats of half a second; the song has two minutes.
        self.assertIn(f"adelay={5 * 96_000}S", how)
        self.assertIn(f"atrim=end_sample={125 * 96_000}", how)


if __name__ == "__main__":
    unittest.main()
