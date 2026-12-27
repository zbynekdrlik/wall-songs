#!/usr/bin/env python3
"""Into how many jobs the mutation gate goes, as the list that the matrix of the workflow takes.

Reads the changes that `cargo mutants --list` found, one a line. A job costs a machine of the
account, which all its projects share, and half a minute to a minute before it tries anything.
"""

import json
import sys

# Three to five minutes of work: a change takes about 51 seconds, and two are tried at once.
A_JOB = 6
# With about 1260 changes, the most so far, sixty jobs took 11 minutes on average, but one on a slow
# machine, with 14 changes of the service, which is the slowest to build, did not get done in its 20.
MOST = 80


def shards(changes: list[str]) -> list[int]:
    count = sum(1 for change in changes if change.strip())
    return list(range(min(MOST, -(-count // A_JOB))))


if __name__ == "__main__":
    print(json.dumps(shards(sys.stdin.readlines())))
