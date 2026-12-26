#!/usr/bin/env python3
"""Compares the pages in support.rs with what PayPal shows; run by hand before a release.
Reads the public page only: no sign-in, nothing filled in, no payment started."""
import json
import pathlib
import re
import sys
import urllib.request

source = (pathlib.Path(__file__).parents[1] / "crates/ksd-arayuz/src/support.rs").read_text()
amounts = [int(n) for n in re.search(r"AMOUNTS: \[u32; \d+\] = \[([^\]]+)\]", source)[1].split(",")]
pages = re.search(r"PAGES: Pages = Pages \{(.*?)\n\};", source, re.S)[1]
fixed, typed = pages.split("typed:")
url = r'"(https://www\.paypal\.com/ncp/payment/[A-Z0-9]+)"'
fixed = [None] * len(amounts) if "None; " in fixed else [
    (re.search(url, part) or [None, None])[1] for part in re.findall(r"None|Some\([^)]*\)", fixed)]
typed = (re.search(url, typed) or [None, None])[1]
bad = len(fixed) != len(amounts)


def look(address):
    ask = urllib.request.Request(address, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(ask, timeout=25) as answer:
        text = answer.read().decode()
    at = text.index('"hostedButtonDetails":') + len('"hostedButtonDetails":')
    page = json.JSONDecoder().raw_decode(text[at:])[0]
    return page["id"], page["status"], {v["name"]: v.get("value") for v in page["link_variables"]}


for amount, address in [*zip(amounts, fixed), (None, typed)]:
    if address is None:
        continue
    number, status, values = look(address)
    kind, price = values.get("button_type"), values.get("amount")
    good = address.endswith("/" + number) and status == "ACTIVE" and values.get("currency_code") == "USD"
    # A fixed price that cannot be read does not pass.
    good &= kind == "VARIABLE_PRICE" if amount is None else price is not None and float(price) == amount
    bad |= not good
    want = "the payer writes the amount" if amount is None else f"{amount} USD"
    print("good" if good else "WRONG", number, status, values.get("currency_code"), kind, price or "-", "| expected:", want)
sys.exit(bad)
