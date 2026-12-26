"""Deterministic checks for a phone request, used with and without a model.

Text rules only: is the listing a phone at all, does it state what the request
asks for (NFC, 5G, a minimum Android version), and does the seller admit a
defect or a lock. What a listing does not say is reported as "not stated" and
costs points; it is never assumed either way.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field

from src.output.domains.phone import PHONE
from src.text.normalize import fold

# The first Android version the rules do not call too old.
MIN_ANDROID = 10

_OTHER_PRODUCT = re.compile(
    r"\b(?:hodink\w*|smartwatch\w*|watch\s*\d*|naram\w*|smart ?band|mi band|soundbar\w*|subwoofer\w*"
    r"|reproduktor\w*|zosilnovac\w*|slucha[dt]\w*|headphones?|earbuds?|(?:galaxy |air)buds|airpods\w*"
    r"|tlaciar\w*|tiskarn\w*|printer|drucker|skener|scanner|terminal\w*|tablet\w*|galaxy tab|ipad"
    r"|notebook\w*|laptop\w*|macbook|monitor|televizor\w*|chromecast|router|modem|citack\w*|konzol\w*"
    r"|dron|kamera do auta|autoradio|vysielack\w*|powerbank\w*|power bank)\b"
)
_ACCESSORY = (
    r"(?:obal|obaly|puzdro|puzdra|pouzdro|kryt|kryty|case|cover|hulle|etui|nabijacka|nabijacky|charger"
    r"|ladegerat|kabel|adapter|drziak|drzak|stojan|remienok|folia|(?:tvrdene|ochranne) sklo)"
)
_PART = (
    r"(?:displej|display|lcd|bateria|baterie|battery|akku|zakladna doska|motherboard|konektor|diely"
    r"|nahradne diely|screen)"
)
_SALE = r"(?:predam|predaj|predavam|prodam|na predaj|nove?|novy|nova|original\w*|kvalitn\w*|orig)"
_ACCESSORY_TITLE = re.compile(
    rf"^\W*(?:{_SALE}\W+){{0,2}}(?:\w+\s+){{0,2}}{_ACCESSORY}\b"
    rf"|^\W*(?:{_SALE}\W+){{0,2}}{_PART}\b(?!\W+(?:\w+\W+){{0,4}}(?:prask|puk|rozbit|poskod))"
    rf"|\b{_ACCESSORY}\s*$"
    r"|^(?:\w+\s+){1,2}(?:na|pre|pro|fur|for)\s+(?:mobil|telefon|iphone|handy|smart(?:f|ph)on|samsung|xiaomi)"
)
# "iPhone 11 + obal" is a phone with extras: only the part before them counts.
_EXTRAS = re.compile(r"\s*[+,(|/]|\s(?:s|so|aj|plus|with|mit|vratane|vcetne|bez)\s")

_ANDROID_BRAND = re.compile(
    r"\b(?:samsung|galaxy|xiaomi|redmi|poco|motorola|moto|oneplus|realme|oppo|vivo|honor|huawei|pixel"
    r"|xperia|infinix|tecno|oukitel|doogee|blackview|ulefone|cubot|umidigi|zte|lg|htc|lenovo|asus|cat)\b"
)
_IPHONE = re.compile(r"\b(?:iphone|ios \d+)\b")
_ANDROID_VERSION = re.compile(r"\bandroid\s*(?:verzia\s*|version\s*|v\.?\s*)?(\d{1,2})(?!\d|\s*(?:gb|go)|,\d)")

# Phones launched in 2018 or earlier. Only lines that are certain by name are
# listed; an unknown model gets a "version not stated" note instead.
_OLD_MODEL = re.compile(
    r"\bgalaxy (?:j\d\w*|a[35-9]\b(?! ?5g)|s[2-9]\b|note ?[2-9]\b|core|grand|ace)"
    r"|\bsamsung (?:j\d|s[3-9]\b)"
    r"|\bhuawei (?:p[6-9]\b|p10\b|p20\b|mate (?:[7-9]|10|20)\b|y[3-7]\b)"
    r"|\bhonor (?:[4-9]|10)\b"
    r"|\bxperia (?:z\d?|x|xa\d?|xz\d?|m\d?|e\d?|c\d?|l1|l2)\b"
    r"|\bredmi (?:note )?[2-6][ax]?\b|\bxiaomi mi (?:[3-8]|a[12])\b"
    r"|\bmoto g ?[1-6]\b|\bnokia [1-8]\b(?!\.\d)|\blg g[2-7]\b|\boneplus [1-6]\b|\bpixel [12]\b"
)

# requested feature -> (words in the request, words in the listing)
_FEATURES: dict[str, tuple[str, str]] = {
    "NFC": (r"nfc", r"nfc"),
    "5G": (r"5g", r"5g"),
    "eSIM": (r"e-?sim", r"e-?sim"),
    "Dual SIM": (r"(?:dual|2x?)[ -]?sim", r"(?:dual|2x?)[ -]?(?:nano)?sim|dve sim|dvoch sim"),
}
_DENIAL = r"(?:bez|nema|nemaju|neobsahuje|nepodporuje|chyba|without|ohne|kein\w*|no)\s+(?:(?:ziadn\w+|podpor\w+)\s+)?"

_NEGATION = re.compile(
    r"\b(?:bez|nie|neni|nema\w*|ziadn\w*|ani|not|without|never|kein\w*|ohne|nikdy|nebol\w*)\b|\bno\s+(?=\w+$)"
)
_CLAUSE_END = re.compile(r"[.;!?\n\u2022\u200b()\[\]]|\b(?:ale|avsak|but|aber)\b")
_DAMAGE = re.compile(
    r"\b(?:po?praskan\w*|prasknut\w*|praskl\w*|puknut\w*|rozbit\w*|poskoden\w*|prasklin\w*|defekt\w*"
    r"|nefunkcn\w*|nefunguj\w*|cracked|cracks?|broken|damaged|faulty|gesprungen|not working|does not work)"
)
_NOT_THE_PHONE = re.compile(r"\b(?:ochrann\w*|krabic\w*|obal\w*|puzdr\w*|foli\w*|vymenen\w*)\b")
_LOCK = re.compile(
    r"\b(?:frp(?!\W+(?:unlock|odblok|odstran|odomk))|(?:za)?blokovan\w*|(?:za|u)mknut\w*|icloud lock\w*"
    r"|(?:google|account) lock\w*|locked|gesperrt|zabudnut\w* (?:heslo|ucet|pin))\b"
)
_OPERATOR = re.compile(r"\b(?:operator\w*|siet\w*|sim|telekom|orange|o2|4ka|vodafone|t-mobile|simlock)\b")
_FOR_PARTS = re.compile(
    r"\bna (?:nahradne )?(?:diely|suciastky|nd)\b|\bfor (?:spare )?parts\b|\bbastler\w*|\bersatzteil\w*"
)


@dataclass
class PhoneFit:
    """How well one listing fits a phone request."""

    score: float = 100.0
    reject: str = ""
    cons: list[str] = field(default_factory=list)
    pros: list[str] = field(default_factory=list)

    def lower(self, limit: float, reason: str) -> None:
        # A second problem costs a little more than the worst one alone.
        self.score = min(self.score, limit) if self.score == 100 else min(self.score, limit) - 10
        self.cons.append(reason)


def _another_product(title: str) -> bool:
    main = _EXTRAS.split(title, maxsplit=1)[0].strip() or title
    return bool(_OTHER_PRODUCT.search(main) or _ACCESSORY_TITLE.search(main))


def is_phone_request(prompt: str | None) -> bool:
    """True for "mobil s NFC", False for "obal na iPhone" or "Galaxy Watch"."""
    request = fold(prompt or "")
    return bool(PHONE.matches(request) or re.search(r"\btelefon\w*", request)) and not _another_product(request)


def _statements(pattern: re.Pattern[str], text: str) -> list[re.Match[str]]:
    """Matches the seller affirms; "bez prasklin" and "nie je blokovany" are not."""
    found = []
    for match in pattern.finditer(text):
        before = _CLAUSE_END.split(text[max(0, match.start() - 60) : match.start()])[-1]
        # "bez skrabancov, prasklin" negates a whole list; "bez nabijacky,
        # displej prasknuty" does not.
        if not re.match(r"(?:prasklin|poskodeni\w*|defektov)\b", match.group()):
            before = before.rsplit(",", 1)[-1]
        if not _NEGATION.search(before):
            found.append(match)
    return found


def _quote(text: str, match: re.Match[str]) -> str:
    start = text.rfind(" ", 0, max(0, match.start() - 25)) + 1
    return re.sub(r"[^\w ,%-]+", " ", text[start : match.end() + 12]).strip()


def assess_phone(title: str, description: str, prompt: str | None) -> PhoneFit:
    """Check one listing against a phone request."""
    fit = PhoneFit()
    request = fold(prompt or "")
    name = " ".join(fold(title).split())
    text = f"{name}\n{fold(description)}"

    if _another_product(name):
        fit.reject = "Not a phone: another kind of product, an accessory or a part"
        return fit
    iphone = bool(_IPHONE.search(name))
    wants_android = bool(re.search(r"\bandroid", request))
    if wants_android and iphone:
        fit.reject = "iPhone, but the request asks for Android"
        return fit
    if _statements(_FOR_PARTS, text):
        fit.reject = "Sold for parts"
        return fit
    for match in _statements(_LOCK, text):
        around = text[match.start() : match.end() + 40]
        if _OPERATOR.search(around):
            fit.lower(60, "Seems locked to one operator: ask the seller")
            break
        fit.reject = f'Locked phone: "{_quote(text, match)}"'
        return fit
    if not (iphone or PHONE.matches(text) or _ANDROID_BRAND.search(name)):
        fit.reject = "The listing does not look like a phone"
        return fit

    for label, (asked, stated) in _FEATURES.items():
        if not re.search(rf"\b{asked}\b", request):
            continue
        if re.search(rf"\b{_DENIAL}(?:{stated})\b|\b(?:{stated})\s*[:-]?\s*(?:nie|nema|nein)\b", text):
            fit.reject = f"The seller says it has no {label}"
            return fit
        if re.search(rf"\b(?:{stated})\b", text):
            fit.pros.append(f"{label} stated in the listing")
        else:
            fit.lower(60, f"{label} not stated: ask the seller before buying")

    damage = [
        match
        for match in _statements(_DAMAGE, text)
        if not _NOT_THE_PHONE.search(text[max(0, match.start() - 25) : match.start()])
    ]
    if damage:
        fit.lower(40, f'Damage in the listing: "{_quote(text, damage[0])}"')

    if not iphone:
        _check_android(fit, name, text, request, wants_android)
    fit.score = max(0.0, fit.score)
    return fit


def _check_android(fit: PhoneFit, name: str, text: str, request: str, wanted: bool) -> None:
    versions = [int(v) for v in _ANDROID_VERSION.findall(text) if 2 <= int(v) <= 25]
    asked = [int(v) for v in _ANDROID_VERSION.findall(request)]
    if versions:
        version = max(versions)
        if asked and version < asked[0]:
            fit.reject = f"Android {version}, the request asks for {asked[0]} or newer"
        elif version < MIN_ANDROID:
            fit.lower(35, f"Android {version} is too old: no security updates, some apps will not install")
        return
    if _OLD_MODEL.search(name):
        fit.lower(35, "Model from 2018 or earlier: no more Android security updates")
    elif wanted:
        if asked:
            fit.lower(60, f"Android version not stated (you asked for {asked[0]}): ask the seller")
        else:
            fit.cons.append("Android version not stated: ask the seller")
            fit.score = min(fit.score, 90.0)


def _number(value: str | None) -> int | None:
    match = re.search(r"\d+", value or "")
    return int(match.group()) if match else None


def phone_capability(specs: dict[str, str]) -> float:
    """0-100 from the stated memory and storage; unknown counts as weak."""

    def grade(value: int | None, steps: tuple[tuple[int, float], ...]) -> float:
        if value is None:
            return 30.0
        return next((points for limit, points in steps if value >= limit), 10.0)

    storage = _number(specs.get("storage"))
    if storage is not None and "TB" in specs.get("storage", ""):
        storage *= 1000
    ram = grade(_number(specs.get("ram")), ((8, 100.0), (6, 85.0), (4, 60.0), (3, 35.0)))
    return (ram + grade(storage, ((256, 100.0), (128, 85.0), (64, 60.0), (32, 30.0)))) / 2


__all__ = ["PhoneFit", "assess_phone", "is_phone_request", "phone_capability"]
