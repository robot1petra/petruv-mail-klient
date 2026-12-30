# Obranné testy čtečky podle kategorií chyb Outlooku v roce 2026

Jde o tři nezávadné místní zprávy. Žádná neobsahuje reprodukci chyby Outlooku. Záznamy uvádějí jednotlivé třídy chyb. Volba formuláře a tabulek je naše a nepopisuje mechanismus útoku na Outlook. Není doloženo, že se uvedené chyby v roce 2026 zneužívaly v doručených zprávách.

| Veřejný záznam | Vzorek a kontrola Petr Mailu | Kód neúspěšné kontroly obsahu |
|---|---|---|
| [CVE-2026-124194](https://nvd.nist.gov/vuln/detail/CVE-2026-124194) – chybějící upozornění na nebezpečnou akci | [Oznámení](../fixtures/safety/notice.html) vyžaduje upozornění na neaktivní formulář a tlačítko. Popisek odkazu se liší od cílové domény. Do citace se přebírá jen popisek. | 30 |
| [CVE-2026-141654](https://www.cve.org/CVERecord?id=CVE-2026-141654) – čtení mimo hranice | [Okraj tabulky](../fixtures/safety/edge.html) zachová poslední buňku. Jednotkový test zvlášť ověří odmítnutí řádku i sloupce za hranicí tabulky. | 31 |
| [CVE-2026-141656](https://www.cve.org/CVERecord?id=CVE-2026-141656) – celočíselné přetečení | [Rozměry](../fixtures/safety/size.html) zachovají 12 sloupců a dvě sloučené oblasti. Jednotkový test předá validátoru nadlimitní rozměry i rozsahy buněk a očekává odmítnutí. | 32 |

## Opakování

- `cargo test html::safety` ověřuje obě jazykové varianty i odmítnutí neplatných dat v paměti.
- `petr-mail.exe --probe-reader` spouští každý vzorek v samostatném izolovaném převodníku. Kontroluje anglický výstup včetně koncové značky. Nula označuje úspěch. Chyby spuštění a převodu mají vlastní kódy.
- `Test-Mail.ps1 -Lang cs` a `Test-Mail.ps1 -Lang en` tuto sondu spouštějí při lokálním testu. Vzorky se neodesílají, nepřidávají se do schránky a cíle odkazů se neotvírají.

Úspěch dokládá popsané vlastnosti datového modelu čtečky a průchod přes izolovaný proces. Neprokazuje imunitu vůči konkrétním CVE, bezpečnost všech formátů ani skutečný vzhled varování na obrazovce. Nezahrnuje síťové trasování ani audit paměti.
