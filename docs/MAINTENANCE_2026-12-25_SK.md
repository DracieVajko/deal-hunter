# DealHunter – správa z údržby 25. 12. 2026

Vetva `maintenance/2026-12-25`, iba lokálne. Nič nebolo odoslané na GitHub, vydané ani poslané do obchodu s pluginmi.
Uložené hľadania, databázy, prihlásenia ani nastavenia som neupravoval.

## Opravené chyby

| Oblasť | Čo sa dialo | Teraz |
|---|---|---|
| Cenové upozornenia | Ak e-mail alebo Discord zlyhal, upozornenie sa aj tak označilo ako odoslané. | Zostane čakať a skúsi sa pri ďalšom behu. Výpis na obrazovku sa nepočíta ako doručenie, ak je nastavený skutočný kanál. |
| Stav tovaru | „Obnovené“ a „Renewed“ sa čítalo ako nové, „unopened“ ako rozbalené, „used & new offers“ na Amazone ako použité. | Jedno spoločné čítanie celých slov pre všetky obchody. |
| Cena sledovaného produktu | `1.299,00 €` sa prečítalo ako 129 900 a `1.299 €` ako 1,30. Koruny sa uložili ako eurá. | Správne čísla a prepočet na eurá. |
| Denné sledovanie zo súboru | V trvalo bežiacej službe sa spustilo iba raz, až do reštartu. Nastavenia `schedule` a `priority` sa ignorovali. | Beží každý deň, najviac jeden pokus denne, v nastavenom čase. |
| Pád prehliadača | Chyba pri zatváraní mohla zahodiť už nájdené ponuky. | Zatváranie výsledky neohrozí. |
| Lokálne AI modely | Dvaja agenti mohli naraz načítať dva modely nad povolený limit pamäte. Čakanie na model zastavilo aj ostatné hľadania. | Limit platí a ostatné hľadania pokračujú. |
| Prihlásenia do obchodov | Prihlasovací skript mohol ukladať inam, než odkiaľ číta hľadanie. Súbor sa nezapisoval bezpečne. | Rovnaké miesto, úplný zápis naraz a súkromné práva na systémoch Linux a macOS. |
| Kontrola obchodov | Testovala predvolenú adresu (napr. alza.sk namiesto alza.cz) a obchody bez vlastného adaptéra hlásila ako pokazené. | Testuje skutočne nastavený obchod. |
| Kontrola aktualizácií | Hlásila aktualizáciu, aj keď bola lokálna verzia novšia. | Hlási ju, iba ak je na GitHube niečo nové. |
| Voľby príkazov | `diamond-search --winners`, `research --winners` a `trends --format json` sa ignorovali. | Fungujú. |
| Kontrola sledovaných položiek | Vždy vypísala „hotovo“ a upozornenia neposlala nikam. | Vypíše, pri koľkých položkách našla cenu, a použije nastavené kanály. |

Menšie úpravy: chyby pri mazaní starých správ sa zapíšu do záznamu, chýbajúci vzorový obrázok už test neprejde potichu
a testy sa dajú spustiť z ľubovoľného priečinka.

## Kontroly

| Kontrola | Pred | Po |
|---|---|---|
| Testy programu | 913 v poriadku | 965 v poriadku |
| Testy obrazovky | 27 (posledný beh Cindy) | 27 v poriadku |
| Plugin / manifest / prepojenie | 57 / 191 / 179 | 57 / 191 / 179 |
| Kontrola typov | bez chýb | bez chýb |
| Gitleaks (tajné údaje) | 0 | 0 |
| Trivy, OSV (závislosti) | 0 (posledný beh Cindy) | 0 |
| Semgrep | – | 4 upozornenia, posúdené ako neškodné |

Pribudlo 52 testov. Na pôvodnom kóde ich 48 zlyhá; časť z nich preto, že nový spoločný modul tam ešte neexistuje.

Semgrep: záznam obsahuje iba názov premennej s kľúčom, nie kľúč; dve miestne adresy sú obmedzené na http/https;
RSS z Bingu sa číta štandardným XML čítačom s aktuálnou knižnicou expat 2.7.1.

## Čo nebolo overené

- Živé hľadanie v obchodoch (test `test_live_sites.py`) ani skutočné odoslanie e-mailu či správy na Discord.
- Beh pluginu priamo v Cindy. Verzia pluginu sa nemenila.
- Aktívny bezpečnostný test (nebol povolený).
- Bezpečnostné práva súboru s prihlásením na Windows: platia práva priečinka používateľa.

## Čo zostáva

- Zo 128 poznámok k čistote kódu ostávajú najmä väčšie prestavby (rozdelenie veľkých tried, spojenie dvoch pamätí
  výsledkov, presuny modulov). Niektoré poznámky už neplatili. V nástroji Desloppify som ich neoznačil ako vyriešené.
- Starší repozitár `connector` je nahradený týmto; opravy v ňom nie sú, je to zapísané v jeho `FORK.md` (riadok 16).
