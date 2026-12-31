# Obranné testy čtečky podle kategorií chyb Outlooku v roce 2026

Jde o tři nezávadné místní zprávy. Žádná neobsahuje reprodukci chyby Outlooku. Záznamy uvádějí jednotlivé třídy chyb. Volba formuláře a tabulek je naše a nepopisuje mechanismus útoku na Outlook. [NVD u CVE-2026-124194](https://nvd.nist.gov/vuln/detail/cve-2026-124194) uvádí zařazení do katalogu zneužívaných zranitelností CISA. Z toho nevyplývá způsob doručení. U dalších dvou zde neprokazujeme zneužití v praxi.

| Veřejný záznam | Vzorek a kontrola Petr Mailu | Kód neúspěšné kontroly obsahu |
|---|---|---|
| [CVE-2026-124194](https://nvd.nist.gov/vuln/detail/CVE-2026-124194) – chybějící upozornění na nebezpečnou akci | [Oznámení](../fixtures/safety/notice.html) vyžaduje upozornění na neaktivní formulář a tlačítko. Popisek odkazu se liší od cílové domény. Do citace se přebírá jen popisek. | 30 |
| [CVE-2026-141654](https://www.cve.org/CVERecord?id=CVE-2026-141654) – čtení mimo hranice | [Okraj tabulky](../fixtures/safety/edge.html) zachová poslední buňku. Jednotkový test zvlášť ověří odmítnutí řádku i sloupce za hranicí tabulky. | 31 |
| [CVE-2026-141656](https://www.cve.org/CVERecord?id=CVE-2026-141656) – celočíselné přetečení | [Rozměry](../fixtures/safety/size.html) zachovají 12 sloupců a dvě sloučené oblasti. Jednotkový test předá validátoru nadlimitní rozměry i rozsahy buněk a očekává odmítnutí. | 32 |

## Opakování

- `cargo test html::safety` ověřuje obě jazykové varianty i odmítnutí neplatných dat v paměti.
- `petr-mail.exe --probe-reader` spouští každý vzorek v samostatném izolovaném převodníku. Kontroluje anglický výstup včetně koncové značky. Nula označuje úspěch. Chyby spuštění a převodu mají vlastní kódy.
- `Test-Mail.ps1 -Lang cs` a `Test-Mail.ps1 -Lang en` tuto sondu spouštějí při lokálním testu. Vzorky se neodesílají, nepřidávají se do schránky a cíle odkazů se neotvírají.

- `scripts/Capture-Html.ps1 -Fixture 9,10,11 -Width 1024,465 -FullScroll -AllVariants` ověřuje v okně obě jazykové verze varování, cílovou doménu a obsah tabulek ve světlém i tmavém motivu. Výsledkem jsou snímky a report.json. Jednotlivé příklady otevře `petr-mail.exe --fixture 9`, případně 10 nebo 11.

Úspěch dokládá popsané vlastnosti datového modelu čtečky a průchod přes izolovaný proces. Neprokazuje imunitu vůči konkrétním CVE, bezpečnost všech formátů ani úplnou čitelnost všech znaků. Nezahrnuje síťové trasování ani audit paměti.
