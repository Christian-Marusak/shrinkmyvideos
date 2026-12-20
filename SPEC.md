# Špecifikácia: aplikácia na zmenšovanie videí

Dec 20, 2026 · @Chris

## Cieľ a rozsah

Aplikácia pre Windows a macOS, ktorá nájde videá v zvolenom priečinku, prekóduje ich do H.265 (HEVC) pomocou grafickej karty a bezpečne nahradí originály menšími súbormi. Šíri sa verejne a zadarmo, s inštalátorom a automatickými aktualizáciami.

Základ tvorí overený PowerShell skript `prekoduj-videa.ps1`. Pri prvom ostrom behu zmenšil 808 videí z 1,21 TB na 154 GB (úspora asi 87 %) bez straty dát.

Pracovný názov: **Zmenšovač** (zatiaľ, finálny názov je otvorená otázka).

- Rozhranie v slovenčine a angličtine, jazyk podľa systému.
- Jedno okno: výber priečinka, zoznam videí, priebeh, výsledok.
- Žiadny účet, žiadny cloud: všetko beží lokálne, videá neopúšťajú počítač.

## Používatelia a scenáre

Cieľová skupina sú ľudia s archívom vlastných videí z fotoaparátov a kamier (GH5, Sony, DJI, GoPro), ktorým dochádza miesto na disku. Nie sú to nevyhnutne technici: aplikácia musí byť bezpečná aj pri predvolených nastaveniach.

| Scenár | Čo používateľ urobí | Čo aplikácia zaručí |
| --- | --- | --- |
| Upratanie archívu | Vyberie disk, označí všetko, potvrdí | Originál zmizne až po úspešnej kontrole nového videa |
| Skúška kvality | Vyberie 2–3 videá bez mazania | Vedľa originálu vznikne kópia `_HEVC` na porovnanie |
| Postupná práca cez noc | Spustí, ráno preruší, večer pokračuje | Hotové videá sa preskočia, rozpracované sa zahodia bez škody |
| Externý disk | Pracuje priamo na USB SSD | Rozpracovaný súbor sa zapisuje na interný disk, na USB len hotový |
| Projekty v strihu | Chce vynechať ProRes a V-Log | Filter podľa kodeku a priečinka, varovanie pri ProRes a 10-bit 4:2:2 |

## Funkcie prvej verzie (MVP)

Prvá verzia prenáša všetko, čo skript už vie, do okna a pridáva inštalátor. Nič navyše.

**V rozsahu:**

1. Výber priečinka alebo disku (aj viacerých naraz).
2. Analýza videí s pamäťou (cache), druhý beh je okamžitý.
3. Tabuľka videí: názov, priečinok, veľkosť, odhad po, dĺžka, rozlíšenie, kodek, bitová hĺbka, Mb/s, dátum, poznámka. Zoraďovanie, filter, zaškrtávanie, „Vybrať všetko“.
4. Pre každé video voľba „Zmazať originál“ alebo „Nechať kópiu \_HEVC“, plus hromadná voľba.
5. Súhrn pred štartom a potvrdenie; mazanie originálov potvrdzuje osobitný dialóg.
6. Kódovanie viacerých videí naraz, automatická voľba enkódera (GPU, inak procesor).
7. Priebeh: celkový aj pre každé video, zostávajúci čas, rýchlosť.
8. Pauza, zastavenie, pokračovanie pri ďalšom spustení.
9. Záznam (log) každého videa, export do CSV.
10. Nastavenia: kvalita (3 predvoľby + vlastná hodnota), počet súbežných videí, priečinok na dočasné súbory.
11. Zabránenie režimu spánku počas kódovania.
12. Inštalátor, ikona, automatické aktualizácie, SK a EN rozhranie.

**Mimo rozsahu prvej verzie:** strih a orez videa, zmena rozlíšenia, AV1, cloud a účty, Linux, mobilné aplikácie, nahrávanie na YouTube. AV1 a zmena rozlíšenia sú kandidáti na verziu 2.

## Používateľské rozhranie

Jedno okno so štyrmi krokmi za sebou. Používateľ sa môže vrátiť o krok späť, kým nespustí kódovanie.

1. **Výber:** veľké tlačidlo „Vybrať priečinok“ a podpora pretiahnutia (drag and drop). Pod ním naposledy použité priečinky a zistený enkóder (napríklad „NVIDIA NVENC“).
2. **Zoznam:** tabuľka videí s priebehom analýzy. Navrchu súhrn „8 745 videí, 1,73 TB, odhad po 431 GB“. Videá, ktoré sa neoplatí kódovať (už HEVC, nízke Mb/s, nečitateľné), sú šedé a nezaškrtnuté s vysvetlením.
3. **Potvrdenie:** súhrn (počet, dĺžka, veľkosť, odhad úspory a času, enkóder). Ak sa majú mazať originály, červený panel s počtom a zaškrtávacím políčkom „Rozumiem, originály sa natrvalo zmažú“.
4. **Priebeh:** celkový pruh so zostávajúcim časom, pod ním riadok pre každé rozbehnuté video, nižšie zoznam hotových s úporou a stavom (hotovo, ponechaný originál, chyba). Tlačidlá Pauza a Zastaviť.

Po skončení: súhrn (úspora v GB, čas, počty podľa stavu), tlačidlo „Exportovať záznam“ a systémové upozornenie, ak je okno skryté.

Vzhľad: svetlý aj tmavý režim podľa systému, bez reklamy a bez úvodného sprievodcu.

## Pravidlá kódovania videa

Kódovanie robí ffmpeg ako samostatný proces. Enkóder sa vyberie pri štarte skúšobným zakódovaním jednej snímky, v poradí z tabuľky.

| Systém | Enkóder | Kvalita (predvolená) | Poznámka |
| --- | --- | --- | --- |
| Windows | `hevc_nvenc` | `-rc vbr -cq 23 -b:v 0`, preset p6, AQ zapnuté | overené v praxi |
| Windows | `hevc_amf` | `-rc cqp`, qp 22/24 | treba otestovať na AMD |
| Windows | `hevc_qsv` | `-global_quality 23` | treba otestovať na Intel |
| macOS (Apple Silicon) | `hevc_videotoolbox` | `-q:v` (0–100), hodnotu kalibrovať | konštantná kvalita funguje iba na Apple Silicon |
| všade (záloha) | `libx265` | `-crf 22`, preset medium | pomalé, iba 1 video naraz |

**Pravidlá:**

- Zdroj s 10 bitmi (4:2:2 alebo 4:2:0) ide do 10-bit HEVC Main10 (`p010le`), 8-bit zdroj do Main (`nv12`).
- Prevod farieb cez `-vf scale=threads=0,format=…`, aby nebežal na jednom jadre. Overiť, či to daná verzia ffmpeg podporuje.
- Iba prvá video stopa a všetky zvukové (`-map 0:v:0 -map 0:a?`), dátové stopy (timecode) vynechať (`-dn`).
- `.mov` ostane `.mov` so zvukom bez zmeny (GH5 má v MOV nekomprimovaný zvuk). `.mp4` ostane `.mp4`. Ostatné (`.mts`, `.avi`…) idú do `.mp4`; zvuk sa skopíruje, ak je AAC, AC3 alebo MP3, inak AAC 320 kb/s.
- `-tag:v hvc1` (aby videá prehrával QuickTime a iPhone), `-map_metadata 0`, `-movflags +use_metadata_tags`.
- **Bez** `+faststart`: zbytočne prepisuje celý súbor na konci a na USB diskoch to spôsobovalo zaseknutie.
- `-xerror`: ak sa pokoštený originál nedá prečítať, kódovanie sa zastaví a originál ostane.
- `-nostdin`, aby ffmpeg nepohltil vstup z klávesnice.
- Videá, ktoré už sú v HEVC alebo AV1, sa neponukú.
- **Nové video musí byť aspoň o 10 % menšie**, inak sa zahodí a originál ostane (videá z internetu sa prekódovaním zväčšovali až o 100 %).
- Pri analýze označiť videá s nízkym dátovým tokom (napríklad 1080p pod 15 Mb/s) ako „pravdepodobne sa nezmenší“ a nezaškrtnúť ich.
- Počet súbežných videí: GPU 2–4 podľa jadier procesora, `libx265` vždy 1. Na karte NVIDIA so 4 videami naraz bola grafika na 100 % a procesor na 50 %.

## Bezpečnosť dát

Originál sa zmaže až vtedy, keď nové video prešlo všetkými kontrolami. Pri akejkoľvek chybe ostane originál nedotknutý.

Postup pre každé video:

1. Nové video sa zapisuje do dočasného súboru `názov.hevcpart.mov`, ideálne na interný disk (voľba v nastaveniach), nie na externý.
2. Kontrola: ffmpeg skončil bez chyby, ffprobe nový súbor prečíta, kodek je HEVC, dĺžka sedí s originálom (rozdiel najviac 1,5 s) a súbor je aspoň o 10 % menší.
3. Výmena: originál sa premenuje na `názov.hevcorig.mov`, nové video sa presunie na pôvodné miesto s pôvodným názvom, až potom sa `.hevcorig` zmaže.
4. Novému súboru sa nastaví pôvodný dátum vytvorenia aj zmeny.

**Obnova po prerušení** (výpadok prúdu, odpojený disk, zatvorená aplikácia), pri každom spustení:

- `.hevcpart` = nedokončený súbor, zmazať.
- `.hevcorig` a súbor s pôvodným názvom chýba = vrátiť originál.
- `.hevcorig` a súbor s pôvodným názvom existuje = upozorniť používateľa, nič nemazať automaticky.

**Ďalšie pravidlá:**

- Mazanie ide mimo Koša (inak sa miesto neuvoľní), preto ho potvrdzuje osobitné zaškrtnutie.
- Vynechať systémové a cache priečinky: `$RECYCLE.BIN`, `System Volume Information`, `.Trashes`, `.Spotlight-V100`, `.fseventsd`, náhľady a cache Premiere (`Adobe Premiere Pro Video Previews`, `Media Cache`, `.PRV`, súbory `Rendered - *`) a súbory `._*` z Macu.
- Pri výpadku disku zastaviť všetky úlohy a nepokračovať, kým sa disk nevráti.
- Pred štartom skontrolovať voľné miesto pre dočasné súbory (aspoň veľkosť najväčšieho vybraného videa × počet súbežných).

## Architektúra a technológie

Odporúčanie: **Tauri 2** (jadro v Ruste, rozhranie ako webová stránka v React alebo Svelte) a ffmpeg s ffprobe pribalené ako samostatné programy. Tauri vie takéto programy pribaliť a spúšťať ako „sidecar“, každý v podobe pre konkrétny systém a procesor ([Tauri: Embedding External Binaries](https://v2.tauri.app/develop/sidecar)).

| Možnosť | Veľkosť aplikácie bez ffmpeg | Pre | Proti |
| --- | --- | --- | --- |
| Tauri 2 (odporúčané) | jednotky MB | malá, rýchla, jeden kód pre Windows aj Mac, vstavaný inštalátor a aktualizácie | Rust je náročnejší jazyk |
| Electron | desiatky MB | najviac návodov, čistý JavaScript | veľká, náročnejšia na pamäť |
| .NET (Avalonia) | desiatky MB | C#, dobré pre Windows | slabšia podpora inštalátora pre Mac |

**Časti aplikácie:**

- **Skener:** prechádza priečinky, vynecháva systémové a cache priečinky, zvláda dlhé cesty (na Windowse cez `\\?\`) a diakritiku z Macu.
- **Analyzátor:** volá ffprobe, výsledky ukladá do SQLite (kľúč = cesta + veľkosť + čas zmeny).
- **Rad úloh:** spúšťa N procesov ffmpeg naraz, číta priebeh z `-progress pipe:1` (cez výstup procesu, nie zo súboru: súbor na Windowse zamykal ffmpeg), pri zastavení ukončí celý strom procesov.
- **Finalizátor:** kontrola, výmena a mazanie podľa sekcie Bezpečnosť dát.
- **Správca napájania:** bráni spánku počas kódovania (Windows `SetThreadExecutionState`, macOS `IOPMAssertion`).
- **Rozhranie:** zobrazuje stav, posiela príkazy do jadra; nerobí žiadne súborové operácie samo.

Na Macu treba počítať s tým, že pri prvom prístupe k externému disku sa systém spýta na povolenie („Vymeniteľné zväzky“). Aplikácia to má vysvetliť vopred.

## Distribúcia a podpisovanie

Na Windowse je najlacnejšia cesta **Microsoft Store**, na Macu je nutný **Apple Developer Program**. Bez podpisu Windows zobrazuje varovanie SmartScreen a macOS aplikáciu predvolene zablokuje.

| Kanál | Cena | Podpis | Aktualizácie | Poznámka |
| --- | --- | --- | --- | --- |
| Microsoft Store (Windows) | registrácia jednotlivca zadarmo ([Microsoft](https://learn.microsoft.com/windows/apps/publish/get-started)) | Microsoft podpíše balík MSIX zadarmo ([Windows blog](https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/)) | automaticky cez Store | overenie totožnosti dokladom; Store prijíma aj Win32 aplikácie |
| Priame stiahnutie z webu (Windows) | 0 € bez podpisu | bez podpisu varovanie SmartScreen | Tauri updater | vhodné popri Store pre pokročilých |
| Azure Artifact Signing (Windows) | plán Basic | podpis vlastného inštalátora | Tauri updater | jednotlivci iba z USA a Kanady, firmy aj z EÚ ([Microsoft Q&A](<https://learn.microsoft.com/en-us/answers/questions/5915697/can-an-irish-sole-trader-(non-incorporated)-qualif>)) |
| Apple Developer Program (Mac) | 99 USD ročne | Developer ID + notarizácia | Tauri updater | bez notarizácie macOS aplikáciu blokuje |

**Odporúčanie pre prvú verziu:**

- Windows: Microsoft Store ako hlavný kanál (zadarmo, podpísané, aktualizácie). Na webe odkaz do Store a nepodpísaný inštalátor ako druhá možnosť.
- Mac: Apple Developer Program, podpísaný a notarizovaný `.dmg` na webe; Mac App Store až neskôr (prísnejšie pravidlá pre prístup k súborom a spúšťanie ffmpeg).
- Web: jednoduchá stránka so stiahnutím, snímkami obrazovky, FAQ a odkazom na zdrojový kód.
- Zostavovanie a podpisovanie cez GitHub Actions pre oba systémy naraz.

Otvorená otázka: či založiť firmu (s. r. o.). Bez nej Azure Artifact Signing zo Slovenska nejde a v Store aj u Apple bude ako vývojár uvedené tvoje meno.

## Licencie

Odporúčanie: zverejniť aplikáciu ako **open source** a pribaliť GPL verziu ffmpeg s licenčným upozornením a odkazom na jej zdrojový kód. Pri bezplatnej aplikácii je to najjednoduchšie a najmenej rizikové. Nie som právnik, pred zverejnením sa oplatí licencie ešte raz overiť.

- ffmpeg je v základe pod licenciou LGPL. Knižnica x265 (kódovanie HEVC procesorom) je pod GPL a ffmpeg s ňou musí byť zostavený ako GPL ([ffmpeg: License](https://ffmpeg.org/doxygen/8.0/md_LICENSE.html)).
- Ffmpeg beží ako samostatný program, nie ako súčasť kódu aplikácie. Pri distribúcii jeho binárky treba priložiť licenciu a spôsob, ako získať zdrojový kód presne tej verzie.
- Alternatíva bez GPL: zostava ffmpeg bez x265 iba s hardvérovými enkódermi (NVENC, AMF, Quick Sync, VideoToolbox). Prídeme však o záložné kódovanie procesorom.
- HEVC je chránený patentmi. Hardvérové enkódery majú licencie vyriešené výrobcom; pri softvérovom x265 v bezplatnej aplikácii je to šedá zóna, ktorú riešia aj iné bezplatné programy, napríklad HandBrake.
- Licencia aplikácie samotnej: GPL-3.0 (keď chceš, aby aj úpravy ostali otvorené) alebo MIT (voľnejšia).

## Známe úskalia z praxe

Každý z týchto problémov sa stal pri ostrom behu skriptu 19. a 20. decembra 2026 a aplikácia ho musí riešiť od začiatku.

| Problém | Príčina | Riešenie v aplikácii |
| --- | --- | --- |
| Videá z internetu sa zväčšili (až o 100 %) | zdroj už bol silno skomprimovaný | kontrola „aspoň o 10 % menšie“, upozornenie pri nízkych Mb/s |
| Externý SSD vypadol pri ukladaní 2 GB súboru | dlhá záťaž USB disku, prepis celého súboru (faststart) | bez faststart, dočasný súbor na interný disk, zastavenie pri výpadku |
| Priebeh ukazoval stále 0 % | Windows zamykal súbor s priebehom, ktorý písal ffmpeg | priebeh čítať z výstupu procesu |
| Na 99 % sa „zaseklo“ na 10+ minút | faststart prepisoval súbor a disk súčasne mazal iný program | bez faststart; stav „Ukladám…“ namiesto percent |
| GPU na 6 %, CPU na 34 % | jedno video naraz, prevod farieb na jednom jadre | viac videí naraz, viacvláknový prevod farieb |
| Skript spadol na chýbe ffprobe | Windows PowerShell považoval hlášku za chybu | výstup nástrojov spracúvavať v jadre, nie v skripte |
| Chyba pri výpočte 13 GB | 32-bitové celé číslo v PowerShelli | veľkosti vždy ako 64-bitové čísla |
| Nečitateľné súbory `Rendered - ….mpeg` | cache náhľadov Premiere | vynechať cache priečinky Premiere |
| ProRes 72 GB trval 24 minút | rozbaľovanie ProRes 4K robí procesor | zobraziť odhad času už v tabuľke, ProRes označiť |
| Originál mohol byť skôr projektový súbor (strih) | ProRes a videá v priečinkoch projektov | varovanie pri ProRes a 10-bit 4:2:2 (V-Log) |

## Testovanie

Najdôležitejšie sú testy bezpečnosti dát: žiadny test nesmie skončiť stratou originálu.

**Automatické testy (pri každej zmene kódu):**

- Testovacie videá generované cez ffmpeg: H.264 8-bit, H.264 10-bit 4:2:0, ProRes 4:2:2 10-bit, HEVC (má sa preskočiť), video s nízkym dátovým tokom (má ostat originál), pokoštený súbor (má skončiť chybou bez zmeny originálu).
- Názvy s diakritikou („Počiatok“, „klip č1“), medzerami, zátvorkami, cesty nad 260 znakov, názvy z Macu (rozložená diakritika).
- Prerušenie v každej fáze (počas kódovania, medzi premenovaním a presunom) a overenie obnovy pri ďalšom spustení.
- Kontrola dátumov, názvov a zvukových stôp po výmene.

**Ručné testy pred vydaním:**

- Windows s NVIDIA, AMD a Intel grafikou; Mac s Apple Silicon.
- Externý USB SSD (exFAT) aj interný disk, 4 videá naraz, beh aspoň 2 hodiny.
- Odpojenie disku a uspávanie počítača počas kódovania.
- Prehratie výsledku vo VLC, QuickTime, Fotkách Windows a na iPhone.

## Fázy a míľniky

Vývoj ide v štyroch fázach. Do ďalšej sa prechádza až po splnení brány pod fázou. Dátumy zatiaľ nie sú stanovené.

| Fáza | Obsah | Brána (podmienka prechodu ďalej) |
| --- | --- | --- |
| 1 · Jadro | Windows, NVENC; skener a analýza; rad úloh a bezpečná výmena; jednoduché okno | 100 videí prekódovaných bez straty dát |
| 2 · Mac a UI | VideoToolbox na Macu; nastavenia, SK a EN; obnova a pauza; plné rozhranie | testy prejdú na Windows aj Macu |
| 3 · Balíčky | inštalátory, podpis; Microsoft Store, notarizácia; aktualizácie; web na stiahnutie | podpísané inštalátory fungujú |
| 4 · Vydanie | beta pre 5 až 10 ľudí; oprava chýb; verejné vydanie 1.0 | — |

Fáza 1 vznikne len pre Windows, pretože tam je skript overený. Mac príde vo Fáze 2, keď je jadro hotové a otestované.

## Úvodný prompt pre Claude Code

Túto špecifikáciu exportuj ako Markdown (`SPEC.md`) do prázdneho priečinka projektu spolu so súborom `prekoduj-videa.ps1`. Potom v tom priečinku spusti Claude Code a vlož:

```markdown
Postav desktopovú aplikáciu podľa SPEC.md. Referenčná implementácia logiky
je prekoduj-videa.ps1: je overená v praxi, prenes z nej všetky pravidlá
(kódovanie, kontrola, bezpečná výmena, obnova po prerušení, vylúčené priečinky).

Technológie: Tauri 2, jadro v Ruste, rozhranie v React + TypeScript,
ffmpeg a ffprobe ako sidecar, cache v SQLite.

Postupuj po fázach zo SPEC.md, začni Fázou 1. Pred kódom mi ukáž plán
(štruktúra projektu, moduly, dátový model) a počkaj na schválenie.

Pravidlá:
- Bezpečnosť dát má prednosť pred rýchlosťou. Originál sa nikdy nezmaže
  pred úspešnou kontrolou nového videa.
- Logiku jadra píš s testami na generovaných testovacích videach.
- Rozhranie v slovenčine a angličtine.
- Po každej fáze aplikáciu zostav, spusti testy a napíš, čo si overil.
```

Po Fáze 1 si aplikáciu skús na niekoľkých videách, nie na celom archíve, až potom pokračuj.
