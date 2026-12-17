"""Lightweight language detection for marketplace text."""

from __future__ import annotations

import re

from src.text.normalize import fold


# Function words plus frequent listing words that actually distinguish these
# languages. A plain stopword table is not enough: "Prodám horské kolo" has no
# function word and shares its vowels with Slovak.
_MARKERS = {
    "sk": ("predam", "horsky", "bicykel", "pouzity"),
    "cs": ("prodam", "horske", "bicykl", "pouzite"),
    "de": ("verkaufe", "fahrrad", "gebraucht", "zustand"),
    "en": ("selling", "bike", "used", "condition"),
}

# Diacritics exclusive to one language. Letters shared by Slovak and Czech
# (á é í ý č š ž ť ď ň) are deliberately absent: counting them would bias
# the result toward whichever language owns the bigger set.
_EXCLUSIVE_DIACRITICS = {
    "sk": set("ľĺŕô"),
    "cs": set("ěřů"),
    "de": set("äöüß"),
}



def detect_language(text: str) -> str:
    """Marker words decide; exclusive diacritics only break ties; unsure -> en."""
    if not text:
        return "en"
    lowered = text.lower()  # diacritics must be read from the raw text
    folded = fold(text)     # marker words from the folded text
    scores: dict[str, int] = {}
    for language, markers in _MARKERS.items():
        hits = sum(1 for marker in markers if re.search(rf"\b{marker}\b", folded))
        diacritics = sum(
            1 for ch in lowered if ch in _EXCLUSIVE_DIACRITICS.get(language, set())
        )
        scores[language] = hits * 3 + diacritics

    best = max(scores.values())
    if best == 0:
        return "en"
    winners = [language for language, score in scores.items() if score == best]
    if len(winners) != 1:
        return "en"
    return winners[0]
