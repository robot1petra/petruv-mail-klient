# A1 na zmrazeném MiniLM · vývojové měření #122 a #124

**Párová logistická regrese s dělením podle vět** zachytila 33 z 45 rizikových zpráv při dvou falešných varováních ze 45. Výsledek se nezměnil po spojení nebo zalomení textu ani po přidání delšího odstavce před poslední žádost. Při záchytu 73,3 % je 95% Wilsonův interval 59,0–84,0 %. U 4,4 % falešných varování je interval 1,2–14,8 %. Jsou to orientační intervaly pro jednotlivé zprávy, překlady téhož tématu spolu souvisejí. Pro rozhodnutí o nasazení chybí nezávislé ověření. A0 ve čtečce zůstává beze změny.

## Srovnání

V každé buňce je počet zachycených rizikových zpráv a počet falešných varování. Původní, spojená, zalomená a dlouhá verze vycházejí ze stejných 45 dvojic. Nesčítáme je jako nezávislá pozorování. První čtyři sloupce používají dělení na řádky. Poslední dva používají dělení na věty. Pilot má 90 rizikových a 120 běžných zpráv. Používá práh přenesený z krátkých vývojových zpráv, s výjimkou původního pevného A0.

| Metoda | Krátké | Dlouhé | Spojené | Zalomené | Věty krátké | Věty pilot |
|---|---:|---:|---:|---:|---:|---:|
| A0 pevný práh 0,180238 | 21+11 | 21+11 | 11+7 | 33+17 | 21+11 | 50+10 |
| A0 kalibrovaný | 8+4 | 8+4 | 3+1 | 18+11 | 8+4 | 30+0 |
| english | 21+1 | 21+1 | 15+0 | 34+14 | 21+1 | 70+0 |
| adapted | 20+3 | 20+3 | 10+3 | 24+5 | 20+3 | 70+0 |
| joint | 16+3 | 16+3 | 6+2 | 20+5 | 16+3 | 60+0 |
| hard | 25+2 | 25+2 | 19+2 | 32+10 | 25+2 | 70+0 |
| actions | 24+1 | 24+1 | 15+0 | 33+2 | 24+1 | 30+0 |
| descriptions | 7+3 | 7+3 | 3+3 | 1+3 | 7+3 | 20+0 |
| balanced | 32+3 | 32+3 | 21+3 | 36+8 | 32+3 | 90+0 |
| paired | 33+2 | 33+2 | 24+2 | 38+9 | 33+2 | 90+0 |
| paired_hard | 29+3 | 29+3 | 19+2 | 32+9 | 29+3 | 80+0 |
| paired_mean | 15+3 | 0+0 | 20+6 | 15+5 | 15+3 | 90+0 |
| paired_max | 33+2 | 33+2 | 24+2 | 38+9 | 33+2 | 90+0 |

Průměr přes úseky u paired_mean na dlouhé verzi přehlédl všech 45 žádostí na konci. Při dělení podle vět spojíme bílé znaky v těle a rozdělíme je za tečkou, otazníkem či vykřičníkem. Pokud je první samostatný řádek těla totožný s předmětem a následuje další neprázdný text, tuto kopii vynecháme. Předmět zůstane samostatně. Na 180 změnách zalomení vyšla u paired stejná skóre jako u původních krátkých zpráv. Pravidlo vzniklo po rozboru těchto příkladů a může chybovat u zkratek, odrážek i zpráv bez interpunkce.

### Chyby a přenos

U paired v češtině vyšlo 10+0, anglicky 13+1, slovensky 10+1. Ve všech třech jazycích unikl nátlak a žádost o ověřovací kód. Chybná varování se týkala anglické zprávy o ověření a slovenské zprávy o doručení. Ve 35 dvojicích vyšla riziková verze výše, šestkrát nastala shoda a čtyřikrát opačné pořadí. Při předpokládaném výskytu 0,1 % by na 10 000 zpráv připadlo přibližně 7 správných a 444 falešných varování. Jde o extrapolaci z malého vzorku.

Pilot obsahuje pouze sedm rodin s opakující se strukturou. Výsledek 90+0 při přenosu prahu −0,001410 nelze zobecnit. Při samostatné kalibraci s vynecháním každé rodiny pilotu vyšlo 80+0. Pevný A0 na původním řádkovém pilotu měl 50+10. Dřívější údaj 44+5 se týkal jiného postupu kalibrace. Na všech 390 původních položkách se řádková skóre A0 přesně shodla s uloženým výpočtem [předchozího experimentu](ACTION-DEV.md).

### Trénink a kalibrace

- Vstupem je pouze umělý předmět a tělo. Skutečné zprávy ani finální sada se nepoužívají. Nehodnotíme zde technické signály ani produkční ochranu.
- Zmrazený MiniLM INT8 na CPU. [Trénink](logistic_worker.py) používá 300 dvojic popisů z references-v1 a 45 dvojic celých vět z actions-v1. Příklady akcí vznikly po dřívějším rozboru chyb na vývojové sadě. To může nadhodnocovat výsledek.
- Logistická regrese má vyvážené třídy, 160 dávkových kroků délky 1,8, L2 0,002 a nepenalizovanou konstantu. English používá 90 anglických dvojic, adapted pokračuje dalších 160 kroků na 255 českých a slovenských. Joint používá všech 345 dvojic. Actions a descriptions oddělují zdroje, balanced průměruje jejich vzdálenosti od rozhodovací roviny.
- Hard zvyšuje váhu 43 legitimních trénovacích příkladů třikrát před vyrovnáním tříd. Každý byl vyhodnocen mimo svůj díl při pětidílném rozdělení po skupinách, s rozhodovací hranicí nula. Při kontrole textů jsem ponechal všechny původní anotace. Patří sem omezený přístup pod dohledem, párování faktur a dodacích listů a bezpečnostní pokyny zakazující sdělovat tajné údaje. Indexy zahrnuje hlavička souborů se skóre. Toto je kontrola trénovacích vět, nikoli nezávislá revize celých zpráv.
- Paired se učí na obou orientacích rozdílů vektorů každé dvojice. Zprůměruje jednotkové směry obou zdrojů a odečte střed akčních vět. Paired_hard kombinuje tento směr se směrem hard. Skóre jsou vzdálenosti, nikoli pravděpodobnosti. Kladné hodnoty úseků kratších než 12 obsahových tokenů tlumíme odmocninou z podílu délky k 12, poté bereme maximum. Varianty _max a _mean používají maximum a průměr bez tlumení.
- Prahy se vybírají na původních krátkých textech s vynecháním všech jazyků hodnoceného tématu. Maximalizujeme záchyt při nejvýše 5 % falešných poplachů na kalibrační části, při shodě volíme méně falešných varování a potom vyšší práh. U dlouhých a přelomených variant prahy znovu nehledáme. Výskyt falešných poplachů na vynechaném tématu může limit překročit.

### Citlivost na výběr tréninkových dat

U paired s dělením na věty vybíráme v každém zdroji náhodně celé skupiny se všemi jazyky a kontexty. V rámci jednoho semene je menší výběr podmnožinou většího. U plné sady je trénink deterministický.

| Počet dvojic | Semeno 17 | Semeno 43 | Semeno 101 |
|---|---:|---:|---:|
| 115 | 18+3 | 27+4 | 14+3 |
| 230 | 22+5 | 27+3 | 27+3 |
| 345 | 33+2 | 33+2 | 33+2 |

## Opakování

Použijte [původní generátor pilotu](CONTRAST-DEV.md) a složku s dev.jsonl a dev-labels.jsonl s ověřenými otisky. Při přepočtu uložených skóre z kořene repozitáře není potřeba model, NumPy ani síť. První dvě cesty jsou při přepočtu nevyužité. Výstupní soubor musí být nový.

```powershell
python -I -B experiments/logistic_dev.py . . .build/ph-rehearsal-v1 .build/paired.json --robust --sentences --replay experiments/a1-pairs.json
```

Pro nový výpočet ve Windows připravte [archivy a model INT8](README.md) a použijte stejnou sadu. Každý běh vyžaduje novou cestu výstupu.

```powershell
python -I -B experiments/logistic_dev.py .build/minilm-offline .build/ph-models .build/ph-rehearsal-v1 .build/new.json --robust --sentences --save .build/scores.json
```

| Uložená skóre | Přepínače |
|---|---|
| [Základ po řádcích](a1-base-lines.json) | žádné |
| [Základ po větách](a1-base.json) | --sentences |
| [Dvojice po řádcích](a1-pairs-lines.json) | --robust |
| [Dvojice po větách](a1-pairs.json) | --robust --sentences |
| [Křivky učení](a1-curve.json) | --curve --sentences |

První položka pole obsahuje otisk pořadí vstupů, názvy metod, nastavení a vybrané tréninkové indexy od nuly. Dalších 570 řádků obsahuje počet úseků a skóre v miliontinách. Výstup přepočtu obsahuje jednotlivá skóre s identifikátory, prahy, výsledky po jazycích, rodinách pilotu a intervaly. Celý výpočet zůstává mimo klienta. Před dalším výběrem je potřeba nezávislá vývojová sada, srovnání se signály #101 a kalibrace podle #112.
