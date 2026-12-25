"""Prints the ten most common words in a file."""

import sys
from collections import Counter

with open(sys.argv[1], encoding="utf-8") as file:
    counts = Counter(file.read().lower().split())

for word, n in sorted(counts.items(), key=lambda pair: (-pair[1], pair[0]))[:10]:
    print(f"{n:>7}  {word}")
