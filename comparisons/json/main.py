"""Adds up what each customer has paid, from a JSON file."""

import json
import sys
from collections import Counter

with open(sys.argv[1], encoding="utf-8") as file:
    orders = json.load(file)

totals = Counter()
for order in orders:
    if order["paid"]:
        totals[order["customer"]] += order["cents"]

shown = [{"customer": customer, "cents": cents} for customer, cents in sorted(totals.items())]
print(json.dumps(shown, indent=2))
