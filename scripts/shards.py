#!/usr/bin/env python3
"""Into how many jobs the mutation gate goes, as the list that the matrix of the workflow takes.

Reads the changes that `cargo mutants --list` found, one a line. A job costs a machine of the
account, which all its projects share, and half a minute to a minute before it tries anything.
"""

import json
import sys

# Three to five minutes of work: a change takes about 51 seconds, and two are tried at once.
A_JOB = 6
# With about 1240 changes, the most so far, two of forty jobs did not get done in their 20 minutes.
MOST = 60


def shards(changes: list[str]) -> list[int]:
    count = sum(1 for change in changes if change.strip())
    return list(range(min(MOST, -(-count // A_JOB))))


if __name__ == "__main__":
    print(json.dumps(shards(sys.stdin.readlines())))
