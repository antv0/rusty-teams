---
status: proposed
date: 2026-12-29
---

# Switch spell-check language in the composer

Checking every dictionary at once can hide a typo that happens to be a word in
another language. The fork lets each composer switch between English and the
other dictionaries selected in **Settings > General > Spell check**. Regional
English variants stay together. A `+` after the language code means more than
one dictionary is active; hovering lists them.

The composer starts with the preferred non-English dictionaries and remembers
the choice per chat while it is open. The switch rechecks the draft locally
using the dictionaries and personal words from [ADR 0033](0033-spell-check-dictionaries.md).
With no saved language list, an installed English dictionary can supplement
the system and app languages. Missing dictionaries are still added in Settings.
