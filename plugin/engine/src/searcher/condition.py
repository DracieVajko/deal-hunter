"""One place that reads an item's condition out of listing text.

Every adapter used to carry its own substring checks, which disagreed with each
other and matched inside longer words: "obnovené" (refurbished) contains
"nove", "erneuert" contains "neu", "unopened" contains "opened" and "unused"
contains "used". Matching here works on whole, accent-folded words.
"""

from __future__ import annotations

import re

from src.text.normalize import fold

# Shop furniture about other offers, not about the listed item.
_NOISE = re.compile(
    r"\b(?:used\s*(?:&|and)\s*new|new\s*(?:&|and)\s*used)\s+offers?\b"
    r"|\b(?:gebrauchte?|neue?)\s+(?:und|&)\s+(?:gebrauchte?|neue?)\s+(?:artikel|angebote?)\b"
)

# Phrases that contain a misleading word; they are decided before single words.
_NEW_PHRASES = re.compile(r"\b(?:unused|unopened|unbenutzt\w*|ungeoffnet\w*|nepouzit\w*|nerozbalen\w*|nieuzywan\w*)\b")
_USED_PHRASES = re.compile(
    r"\b(?:(?:like|as)\s+new|wie\s+neu|neuwertig\w*|(?:ako|jako)\s+nov[yaei]|zanovn\w*|jak\s+now[yae])\b"
)

_REFURBISHED = re.compile(
    r"\b(?:refurbished|refurb|renewed|reconditioned|generaluberholt\w*|aufgearbeitet\w*"
    r"|wiederaufbereitet\w*|erneuert\w*|repasovan\w*|rekonstruovan\w*|obnoven\w*|odnowion\w*)\b"
)
_OPEN_BOX = re.compile(
    r"\b(?:open[\s-]?box|opened|rozbalen\w*|otevren\w*|offene\s+verpackung|otwarte\s+opakowanie)\b"
)
_USED = re.compile(r"\b(?:used|pre-?owned|second[\s-]?hand|gebraucht\w*|pouzit\w*|uzywan\w*|bazar\w*)\b")
_NEW = re.compile(r"\b(?:new|neu|neue[rsnm]?|nov[yaeo]|noveho|novej|novych|novou|now[yae])\b")


def detect_condition(text: str | None, default: str = "unknown") -> str:
    """Return new, used, refurbished or open_box; *default* when nothing says.

    The most specific statement wins: a refurbished item is often advertised
    as "like new", and a used one as "new battery".
    """
    folded = _NOISE.sub(" ", fold(text))
    if _REFURBISHED.search(folded):
        return "refurbished"
    if _OPEN_BOX.search(folded):
        return "open_box"
    if _USED_PHRASES.search(folded):
        return "used"
    if _NEW_PHRASES.search(folded):
        return "new"
    if _USED.search(folded):
        return "used"
    if _NEW.search(folded):
        return "new"
    return default
