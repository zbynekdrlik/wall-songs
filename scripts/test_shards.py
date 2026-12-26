"""python3 -m unittest discover scripts"""

import subprocess
import sys
import unittest
from pathlib import Path

from shards import A_JOB, shards


def changes(count: int) -> list[str]:
    return [f"crates/ws-model/src/fit.rs:{i}:5: replace fits -> bool with true\n" for i in range(count)]


class Shards(unittest.TestCase):
    def test_nothing_to_try_takes_no_machine(self):
        self.assertEqual(shards([]), [])
        self.assertEqual(shards(["\n", "  \n"]), [])

    def test_every_change_has_a_job_and_no_job_is_empty(self):
        self.assertEqual(shards(changes(1)), [0])
        self.assertEqual(shards(changes(A_JOB)), [0])
        self.assertEqual(shards(changes(A_JOB + 1)), [0, 1])
        self.assertEqual(len(shards(changes(118))), 20)

    def test_a_big_change_does_not_take_more_than_the_most(self):
        self.assertEqual(shards(changes(10_000)), list(range(30)))

    def test_the_workflow_gets_the_list_as_json_and_an_empty_one_to_the_letter(self):
        script = Path(__file__).with_name("shards.py")
        for count, want in [(0, "[]"), (A_JOB + 1, "[0, 1]")]:
            text = "".join(changes(count))
            told = subprocess.run([sys.executable, script], input=text, capture_output=True, text=True, check=True)
            self.assertEqual(told.stdout, want + "\n")


if __name__ == "__main__":
    unittest.main()
