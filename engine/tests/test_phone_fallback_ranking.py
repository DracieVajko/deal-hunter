"""Ranking a phone search when no model is reachable. All listings are made up."""

import asyncio
import json

import pytest

from src.config import load_config
from src.llm.client import LLMClient
from src.output.domains.phone import PHONE
from src.output.phone_fit import assess_phone, is_phone_request
from src.output.processor import ResultProcessor
from src.searcher.adapters.base import Deal

PROMPT = "mobil NFC Android"
GOOD = "Plne funkčný mobil, 6 GB RAM, 128 GB, Android 13, NFC, bez prasklín a škrabancov."


def listing(title, description=GOOD, price=55.0):
    return Deal(
        url="https://mobil.example.test/" + str(abs(hash(title))),
        title=title,
        price_eur=price,
        condition="used",
        site_name="bazos",
        metadata={"source": "bazos", "description": description},
    )


class DeadModel:
    """Every provider failed: the client answers with an empty string."""

    async def _chat(self, *args, **kwargs):
        return ""

    async def _filename_slug_async(self, prompt):
        return ""


def run(tmp_path, deals, llm=None, prompt=PROMPT):
    processor = ResultProcessor(load_config(), llm=llm)
    processor.draft_dir = tmp_path / "drafts"
    saved = asyncio.run(processor.save_results(deals, output_dir=str(tmp_path), prompt=prompt))
    payload = json.loads(open(saved.json_path, encoding="utf-8").read())
    return payload, open(saved.md_path, encoding="utf-8").read()


@pytest.mark.parametrize("llm", [None, DeadModel()])
def test_phone_search_without_a_model(tmp_path, llm):
    good = "Vzorka Galaxy A33 5G"
    payload, report = run(
        tmp_path,
        [
            listing("soundbar so subwooferom", "Bluetooth a NFC pre spárovanie s mobilom", 40),
            listing("Samsung Galaxy Watch 4 Classic", "NFC platby, spárovaný telefón s Android", 45),
            listing("Laserová tlačiareň Samsung", "tlač z mobilu, NFC, Android aplikácia", 50),
            listing("Obal na Samsung Galaxy A33", "pre mobil s NFC, Android", 35),
            listing("Samsung Galaxy A52 displej prasknutý", GOOD + " Displej je prasknutý.", 40),
            listing("Xiaomi Redmi 10", "Mobil 4 GB RAM, 128 GB, NFC. Má FRP zámok, zabudnuté heslo.", 40),
            listing("Huawei P10", "Mobil 4 GB RAM / 64 GB, NFC, Android", 40),
            listing(good),
        ],
        llm,
    )
    assert payload["deals"][0]["title"] == good
    assert payload["deals"][0]["verdict"] != "skip"
    assert {d["title"] for d in payload["deals"]} == {
        good, "Huawei P10", "Samsung Galaxy A52 displej prasknutý"
    }
    assert all(d["verdict"] != "buy" for d in payload["deals"][1:])
    assert payload["filtered_out_count"] == 5
    assert all(item["reason"] for item in payload["filtered_out"])
    assert payload["ranking"]["method"] == "rules"
    assert "AI ranking was not available" in payload["ranking"]["notice"]
    assert "AI ranking was not available" in report


def test_a_working_model_removes_the_notice_but_not_the_rules(tmp_path):
    class Model(DeadModel):
        async def _chat(self, system, user, **kwargs):
            if "Schema per listing" not in user:
                return ""
            return json.dumps(
                [{"id": f"L{i}", "score": 99, "verdict": "buy", "matches_requirements": True} for i in range(2)]
            )

    payload, report = run(
        tmp_path, [listing("Vzorka Galaxy A33"), listing("Smart hodinky Samsung")], Model()
    )
    assert payload["ranking"] == {"method": "ai", "ai_ranked_count": 2, "notice": ""}
    assert "AI ranking" not in report
    assert [d["title"] for d in payload["deals"]] == ["Vzorka Galaxy A33"]


def test_unknown_nfc_is_flagged_not_assumed():
    fit = assess_phone("Samsung Galaxy A33", "Mobil, Android 13, 6/128 GB", PROMPT)
    assert not fit.reject and fit.score < 100
    assert any("NFC not stated" in con for con in fit.cons)
    assert assess_phone("Samsung Galaxy A33", "Mobil, nemá NFC", PROMPT).reject
    assert assess_phone("Samsung Galaxy A33", "Mobil bez NFC", PROMPT).reject
    assert not assess_phone("Samsung Galaxy A33", "Mobil bez NFC, Android 13", "mobil android").reject


@pytest.mark.parametrize(
    "text",
    [
        "Displej bez prasklín a škrabancov, NFC, Android 12",
        "V peknom stave bez väčšieho poškodenia, prasklín a viditeľných škrabancov. NFC, Android 12",
        "Nie je nijak blokovaný na operátora ani s google účtom. NFC, Android 12",
        "Odblokovaný na všetky siete, neblokovaný, nepoškodený. NFC, Android 12",
        "Ochranné sklo je prasknuté, displej čistý. NFC, Android 12",
        "Škrabance (dotyk bez škrabanca či praskliny). NFC, Android 12",
    ],
)
def test_a_denied_defect_is_not_a_defect(text):
    fit = assess_phone("Xiaomi Redmi Note 11", text, PROMPT)
    assert (fit.reject, fit.cons, fit.score) == ("", [], 100.0)


@pytest.mark.parametrize(
    "text",
    [
        "(displej bez škrabancov) Na skle je jedna prasklina, ale funguje",
        "Displej je na okraji mierne poškodený, no nemá to vplyv na funkčnosť",
        "Predávam bez nabíjačky, displej prasknutý",
        "Nefunguje predná kamera",
        "Cracked screen",
    ],
)
def test_an_admitted_defect_is_quoted(text):
    fit = assess_phone("Xiaomi Redmi Note 11", text + ". NFC, Android 12", PROMPT)
    assert fit.score <= 40
    assert fit.cons[0].startswith("Damage in the listing")


def test_locked_and_for_parts_are_rejected():
    assert assess_phone("Redmi 10", "Mobil je zablokovaný cez google účet, NFC", PROMPT).reject
    assert assess_phone("Redmi 10", "Mobil na náhradné diely, NFC", PROMPT).reject
    operator = assess_phone("Redmi 10", "Mobil blokovaný na operátora O2, NFC, Android 12", PROMPT)
    assert not operator.reject and operator.score == 60


@pytest.mark.parametrize(
    ("title", "text"),
    [
        ("Sony Xperia XZ", "Android 8.0.0"),
        ("Samsung Galaxy J3 Android 7 32Gb", ""),
        ("Samsung Galaxy S8", ""),
        ("Huawei P10", ""),
        ("Nokia 5", ""),
        ("Xiaomi Redmi Note 5", ""),
    ],
)
def test_too_old_android(title, text):
    assert assess_phone(title, text + " mobil NFC", PROMPT).score <= 35


@pytest.mark.parametrize(
    "title", ["Nokia 7.2", "Samsung Galaxy A50", "Moto G 5G", "Honor 90", "Xiaomi Redmi 5G", "Galaxy A3x"]
)
def test_newer_models_are_not_called_old(title):
    assert assess_phone(title, "mobil NFC", PROMPT).score == 90


def test_requested_android_version():
    assert assess_phone("Redmi 9", "Mobil, NFC, Android 10", "mobil NFC Android 12").reject
    assert not assess_phone("Redmi 12", "Mobil, NFC, Android 13", "mobil NFC Android 12").reject
    assert assess_phone("iPhone 11", "NFC", PROMPT).reject


@pytest.mark.parametrize(
    ("prompt", "expected"),
    [
        (PROMPT, True),
        ("telefón pre babku do 60 eur", True),
        ("iPhone 13 128 GB, batéria aspoň 85%", True),
        ("obal na iPhone 13", False),
        ("nabíjačka na mobil", False),
        ("Samsung Galaxy Watch 5", False),
        ("mini pc 32 GB RAM", False),
    ],
)
def test_the_rules_run_only_for_phones(prompt, expected):
    assert is_phone_request(prompt) is expected


@pytest.mark.parametrize(
    "title", ["Samsung Galaxy A33 + obal a slúchadlá", "iPhone 11 s nabíjačkou", "Redmi 10, puzdro grátis",
              "Xiaomi Redmi 10 ochranné sklo nalepené"]
)
def test_a_phone_sold_with_extras_stays(title):
    assert not assess_phone(title, "mobil NFC", "mobil NFC").reject


@pytest.mark.parametrize(
    "title", ["Kryt Samsung Galaxy A33", "Predám displej Samsung A50", "Huawei P30 puzdro",
              "Tablet Samsung Galaxy Tab A", "Držiak na mobil do auta"]
)
def test_accessories_and_parts_go(title):
    assert assess_phone(title, "mobil NFC Android", PROMPT).reject


def test_phone_specs_read_real_world_spelling():
    specs = PHONE.extract("mobil 8/256, 13 mpx + 5 mpx, 64MPix, bateria 3 500 mAh")
    assert (specs["ram"], specs["storage"]) == ("8 GB", "256 GB")
    assert specs["camera"] == "64 MP"
    assert specs["battery_capacity"] == "3500 mAh"


def test_later_rounds_search_differently_without_a_model(monkeypatch):
    client = LLMClient(load_config())

    async def nothing(*args, **kwargs):
        return ""

    monkeypatch.setattr(client, "_chat", nothing)
    queries = [asyncio.run(client.refine_query(PROMPT, [], n)) for n in (2, 3, 4)]
    assert queries == ["mobil NFC", "mobil Android", "NFC Android"]
