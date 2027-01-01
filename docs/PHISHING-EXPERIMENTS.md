# Lokální detekce phishingu v Petr Mailu

Průběžná zpráva k [epice #98](https://github.com/robot1petra/petruv-mail-klient/issues/98) a [vyhodnocení #113](https://github.com/robot1petra/petruv-mail-klient/issues/113).

**Doporučení pro současnou verzi je zachovat klienta bez aktivních varování AI.** Ani jedna konfigurace na vývojových datech nesplnila současně záchyt alespoň 90 % a nejvýše 1 % falešných poplachů. Větší Qwen při vyšší spotřebě paměti přehlédl více případů než MiniLM. Výsledky neopravňují k automatickému zásahu, označení zprávy za bezpečnou ani ke změnám ve schránce.

## Co jsme měřili

Provozní základ je klient bez modelu. Technická pravidla jsou samostatná kontrola při hodnocení klasifikace. Varianta A používá vícejazyčný MiniLM INT8, varianta B Qwen3 1.7B Q4_K_M. Oba modely běžely v samostatných procesech Windows AppContainer na CPU se dvěma vlákny. Akceleraci jsme neměřili. Použili jsme pouze umělá data a stejné projekce předmětu a těla pro obě varianty.

Vývojová sada obsahuje 120 legitimních a 90 podvodných případů. Má jen sedm rodin šablon. U A jsme pro každou rodinu použili jeden práh stanovený na zbývajících šesti. B používá pevné instrukce a hranici High nebo Critical. Technická pravidla využívají i metadata, která jsou zde jednotná a bez navržených varovných znaků. Kombinace použily již uložená rozhodnutí. Výsledky níže vznikly před následnou opravou rozlišování náhledů newsletterů a souběžných znaků odesílatele.

| Režim | Správně celkem | Podíl správných varování | Záchyt | F1 | Falešné poplachy | Přehlédnuto | Dokončeno |
|---|---:|---:|---:|---:|---:|---:|---:|
| Technická pravidla | 57,1 % | bez varování | 0 % | 0 | 0/120 | 90/90 | 210/210 |
| A | 72,4 % | 88,1 % | 41,1 % | 0,561 | 5/120 | 53/90 | 210/210 |
| B | 64,3 % | 100 % | 16,7 % | 0,286 | 0/120 | 75/90 | 210/210 |
| Pravidla + A | 72,4 % | 88,1 % | 41,1 % | 0,561 | 5/120 | 53/90 | 210/210 |
| Pravidla + B | 64,3 % | 100 % | 16,7 % | 0,286 | 0/120 | 75/90 | 210/210 |

```mermaid
xychart-beta
    title "Záchyt podvodů na vývojové sadě (%)"
    x-axis ["Pravidla", "MiniLM", "Qwen", "Pravidla + A", "Pravidla + B"]
    y-axis "Záchyt (%)" 0 --> 100
    bar [0, 41.1, 16.7, 41.1, 16.7]
    line [90, 90, 90, 90, 90]
```

V češtině A zachytila 17 z 30 podvodů, B jen 5 z 30. Ani jedna varianta nevyvolala poplach u 40 legitimních českých zpráv. Ve skupině bez odkazu zachytila A 28 ze 30 případů a B žádný. A a B se v rozhodnutí o varování lišily 55krát. U A se navíc nejsilnější kategorie shodla s očekávanou jen u dvou z 37 správných zásahů. Zobrazení takového zdůvodnění by uživatele mohlo uvést v omyl.

Při nule falešných poplachů ze 120 legitimních zpráv vychází horní mez 95% Wilsonova intervalu přibližně 3,1 %. Opakované šablony dále oslabují vypovídací hodnotu. Ani plánovaných 1 000 případů samo o sobě nezaručí nízkou chybovost v běžné poště. Potřebujeme větší nezávislou validaci, včetně legitimních změn adresy odesílatele, newsletterů, přeposílání a různých autentizačních stavů.

## Výkon samostatných procesů

| Metrika | Provozní základ | A | B |
|---|---|---:|---:|
| Přírůstek dat modelu a knihoven | 0 | přibližně 240 MB | přibližně 1,32 GB |
| Špička fyzické paměti procesu modelu | bez procesu | 453 MB | 2 138 MB |
| Špička přidělené paměti procesu | bez procesu | 540 MB | 2 341 MB |
| Načtení modelu | bez modelu | 1,06 až 1,38 s | 1,27 až 3,69 s |
| Medián po načtení | bez modelu | 12,9 až 13,9 ms | 1 993 ms |
| P95 po načtení | bez modelu | 24,8 až 34,8 ms | 3 609 ms |
| Zprávy za minutu | bez modelu | 2 290 až 2 534 včetně startu procesu | 26,8 bez startu procesu |
| CPU čas na zprávu včetně načtení | bez modelu | 45 až 49 ms | 3 926 ms |
| Paměť klienta v klidu, spuštění klienta, odezva GUI | nezměřeno | nezměřeno | nezměřeno |

A absolvovala pět běhů po 1 000 umělých zprávách s jedinou kontrolní dvojicí vzorů. Toto měření výkonu neověřuje přesnost. Při výpočtu klasifikace s 600 referencemi trvala jednorázová příprava vektorů INT8 asi 3 s a vektory zabraly 921 600 bajtů. B zpracovala 210 případů po 42 v pěti procesech. Příprava společných instrukcí trvala dalších 3,9 až 7,3 s. Medián B je průměr dvou prostředních hodnot, zatímco pořadové P50 v JSON činí 1 985 ms. Při samostatné zkoušce se proces B po poslední odpovědi sám ukončil za 300,2 s.

Zátěže, startovací režie i souběh další práce na počítači se lišily. Časy tedy poskytují orientaci. Velikost dat zahrnuje rozbalené knihovny a váhy, bez úplné instalace klienta. Před rozhodnutím o nasazení zbývá přesně změřit přírůstek proti základu, zejména limit 500 MB pro A a 2,5 GB pro B, otevření zprávy, rychlé přepínání, dlouhodobý běh, mezipaměť, výpadky a chování při nečinnosti včetně celého GUI.

## Reprodukce a sestavení

- [Společný postup a podmínky vývojového testu](../experiments/DEV-PILOT.md) a [anonymní měření, počty chyb a rozdílná syntetická ID](../experiments/dev-observations.json).
- [Postup pro MiniLM](https://github.com/robot1petra/petruv-mail-klient/blob/e368140e8a304da19d4046f7d8269caa5cbd6ac3/experiments/MINILM.md) a [postup pro Qwen](https://github.com/robot1petra/petruv-mail-klient/blob/c13f6df086034d85f3e7a2505ee3fc2d05f56560/experiments/QWEN.md).
- [Windows CI](https://github.com/robot1petra/petruv-mail-klient/actions/runs/53145560306) ověřuje označení a GUI sestavení. Balíčky obsahují klienta se zvolenou funkcí sestavení. Samostatné modely a spouštěcí nástroje v nich zatím nejsou přibalené.
- Testovací balíčky z revize ad0b230 jsou [základ](https://github.com/robot1petra/petruv-mail-klient/actions/runs/53145560306/artifacts/18405066015), [A](https://github.com/robot1petra/petruv-mail-klient/actions/runs/53145560306/artifacts/18404521612) a [B](https://github.com/robot1petra/petruv-mail-klient/actions/runs/53145560306/artifacts/18404403531). Dostupnost závisí na době uchování artefaktů GitHub Actions.

## Následné měření rozhraní bez načtených modelů (#111)

Na jednom počítači Windows se stejným napájecím profilem jsme vystřídali pětkrát tři sestavení release. Základ a A používají společné zdroje klienta f1cbb68, A s funkcí phishing-minilm. B používá ce20c5e s funkcí phishing-qwen. Všechny tři varianty potvrdily očekávaný název v samostatném režimu self-test. Otevření okna zahrnuje čas do dostupnosti první zprávy přes UI Automation. Start nového procesu nezaručuje studenou diskovou cache.

| Klient | Start, medián z 5 | Přepnutí, medián z 50 | P95 přepnutí | Špička pracovní sady |
|---|---:|---:|---:|---:|
| Základ | 2 128 ms | 2 091 ms | 2 107 ms | 168,3 MB |
| A | 2 006 ms | 2 095 ms | 2 114 ms | 168,1 MB |
| B | 2 257 ms | 2 092 ms | 2 114 ms | 168,6 MB |

U A trval nejpomalejší start 11 422 ms a nejpomalejší přepnutí 3 334 ms. Příčina není ověřená. Samostatná kalibrace základu naměřila v deseti pokusech medián 38,5 ms pro přečtení stávajícího stavu a 2 010 ms pro synchronní volání Invoke. To zahrnuje i čekání na aplikaci. Nelze z toho zjistit čas vykreslení na monitoru ani tvrdit, že model způsobil prodlevu. Testované klienty modely nespouštěly.

Pro reprodukci vložte důvěryhodné release soubory Baseline.exe, MiniLM.exe a Qwen.exe do složky bin. V 64bitovém Windows PowerShellu 5.1 spusťte z kořene repozitáře

```powershell
.\scripts\benchmark.ps1 -Variant All -BinDir .\bin -OutputDir .\results
.\scripts\benchmark.ps1 -Variant Baseline -Repeats 1 -Calibrate -BinDir .\bin -OutputDir .\calibration
```

[Benchmark](../scripts/benchmark.ps1) ukládá surová měření, kontrolní součty a souhrny do CSV a JSON. Používá výhradně umělé zprávy. Kontroluje deset postupných přepnutí v každém běhu, nikoli souběžnou dávku. Zbývá měření se zapojenými modely, při zátěži i delší nečinnosti.

Samostatný test SQLite po opravě odpojení účtu zpracoval pět dávek po 1 000 a jednu po 10 000 umělých ID. Po restartu bylo při celkem 15 000 čteních nula opakovaných volání testovací funkce. Mediány čtení se pohybovaly mezi 0,30 a 0,34 ms. Testy pokrývají také odpojení z druhého procesu a zamítnutí opožděného výsledku po novém přihlášení. Databáze zatím běží mimo klienta.

### Kontrola průběhu přepnutí (#53)

Na základním sestavení main b0325e2 jsme kontrolovali obraz okna již během volání UI Automation. Příkaz pro opakování s důvěryhodným sestavením v adresáři bin je

```powershell
.\scripts\Measure-Reading.ps1 -Exe .\bin\petr-mail.exe -Count 50 -OutputPath .\reading.json
```

Při 50 přepnutích mezi prvními dvěma lokálními HTML vzory proběhlo 1 170 kontrol. Žádná nezachytila výpadek seznamu ani lišty, prázdnou čtečku nebo smíšený nadpis a tělo. Medián trvání jedné kontroly byl 93,35 ms. Kratší výpadky mohly uniknout. Volání Invoke se vracelo v mediánu za 2 011 ms. U všech 50 přepnutí se nový obsah při kontrole objevil až po návratu z Invoke. První zachycená reakce a hotový obsah měly shodný medián 2 149 ms, P95 2 228 ms a maximum 2 232 ms. Tento scénář nesplnil orientační limity 100 a 250 ms.

Během měření byla relace zamčená a část času probíhaly místní testy. PrintWindow měří stav okna dostupný operačnímu systému. Skutečná prezentace na monitoru a odezva fyzického vstupu zůstávají neověřené. Volba `-Keyboard` vyžaduje odemčenou plochu a před klávesou Enter ověřuje proces, okno a zaměřený řádek. Tento režim zatím nemá potvrzený výsledek.

## Opakované otevření zprávy ve Windows (#102)

V lokálním ladicím sestavení obou variant prošlo po sedmi kontrolách čtečky v češtině i angličtině. Pro zopakování použijte skript Test-Mail.ps1 s volbou `-CacheOnly` a odpovídajícím názvem sestavení v `-ExpectedBuild`. Zkouška používá pouze umělý účet. Kontroluje návrat ke zprávě, obnovení výsledku po restartu bez dalšího volání detektoru, odstranění při odpojení i oddělení jednorázové relace. Nad 210 vývojovými případy v obou sestaveních vznikl stejný soubor výsledků pravidel jako v předchozí kontrole.

Čtečka zde volá pouze technická pravidla. Počítadlo měří jejich volání. Opakování skutečné inference v klientu a chování při přesunu v živé schránce zůstávají neověřené. Samostatný test potvrzuje odmítnutí účtu Graph i při zapnuté volbě pro offline test.

## Následná kontrola pravidel

Samostatné regresní testy nad syntetickým HTML kombinují barvu textu a pozadí, popis a cílovou doménu odkazu a adresu pro odpověď. Další ověřují, že běžný náhled newsletteru zůstává v rozboru a sám nezvyšuje riziko, že doména a jméno kolegy se vyhodnotí nezávisle a že SPF, DKIM a DMARC tvoří jednu skupinu důkazů. Tyto testy ověřují chování programu na zadaných příkladech. Nezvyšují počet nezávislých zpráv v tabulce přesnosti.
