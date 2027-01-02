# MiniLM v Petr Mailu

Ve schránce klikněte dole vedle upozornění na **MiniLM**. Prohlížeč funguje i bez účtu přes `petr-mail.exe --minilm --lang cs`. V běžném balíčku jsou jen pevné ukázky a jejich skóre. Model a interpret se nespouštějí při čtení pošty.

Ve čtečce po ruční kontrole uvidíte při překročení nebo dosažení prahu téma a konkrétní doporučení. Například u žádosti o ověřovací kód vás klient upozorní, abyste ho nikomu nesdělovali. Téma je odhad podle podobnosti textu. Pod prahem se nezobrazuje potvrzení bezpečnosti. Číselné skóre a práh rozbalíte přes **Jak A0 hodnotí text**. Při změně zprávy se starší výsledek nepřenese na novou zprávu.

[Zmrazená sada 1 000 syntetických zpráv](HOLDOUT.md) má oddělené vstupy a štítky. Slouží pro závěrečné měření po uzavření konfigurací. Nepoužívejte ji ke kalibraci.

[Porovnání A1 na vývojových datech](LOGISTIC-DEV.md) obsahuje postup, naměřená skóre pro přepočet bez modelu a citlivost na výběr trénovacích skupin. Čtečka nadále používá A0.

## Co skóre znamená

Multilingual MiniLM L12 v2 v provedení INT8 AVX2 porovnává úseky zprávy o nejvýše 128 tokenech s 20 podvodnými a 20 běžnými formulacemi pro každé z 15 témat. Pro každý úsek odečte nejvyšší kosinovou podobnost s běžnými vzory od nejvyšší podobnosti s podvodnými. V každém tématu zobrazíme největší rozdíl ze všech úseků. Vzory vznikly kombinací čtyř dvojic formulací s pěti kontexty. Šest ilustrací v okně nepoužíváme jako test přesnosti.

Pevný práh A0 je **0,180238**. Rozhoduje nejvyšší skóre z 15 témat včetně rovnosti. Při [ověření se střídáním sedmi rodin šablon](https://github.com/robot1petra/petruv-mail-klient/blob/22a6d2ceb55dc0fcf6891acd37e0e1d686d7ea27/experiments/FROZEN-PILOT.md) s povolenými 5 % falešných poplachů při kalibraci vyšel záchyt 44/90 (48,9 %) a 5/120 (4,2 %) falešných poplachů. Každá skupina měla svůj práh. Pevný práh vybraný na všech 210 umělých příkladech na stejných datech zachytil 45/90 při 5/120 falešných poplaších. To je výsledek ladění. Přesnost na reálné poště neznáme. Skóre není pravděpodobnost a výsledek pod prahem nepotvrzuje bezpečnost.

[Párová kontrola kontextu](CONTEXT-DEV.md) porovnává A0 s dalšími způsoby vyhodnocení na krátkých i dlouhých umělých zprávách.

[Párová regrese](CONTRAST-DEV.md) porovnává učení z rozdílů mezi dvojicemi vzorů s A0. Zkouší také přenos prahu mezi dvěma vývojovými sadami.

## Nový místní výpočet

Na Windows x64 s AVX2, Pythonem 3.11 x64 a PowerShellem 7 spusťte z kořene důvěryhodné kopie projektu. Jen příprava souborů potřebuje síť. Manifest uvádí verze, zdroje, licence a SHA-256. Kód odmítne změněné archivy a modely. Při distribuci závislostí je potřeba znovu posoudit verze a licence.

```powershell
New-Item -ItemType Directory -Force .build/minilm-offline,.build/ph-models | Out-Null
Invoke-WebRequest https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip -OutFile .build/minilm-offline/python-3.11.9-embed-amd64.zip
python -m pip download --only-binary=:all: --no-deps --require-hashes -r experiments/wheels.txt -d .build/minilm-offline
Get-Content experiments/models.json -Raw | ConvertFrom-Json | ForEach-Object {
    foreach ($asset in $_) {
        if ($asset.file -ne 'minilm.onnx') {
            Invoke-WebRequest $asset.url -OutFile (Join-Path .build/ph-models $asset.file)
        }
    }
}
```

Dále lze pracovat bez sítě. Upravte cestu k aktuálnímu sestavení. Výpočet chvíli trvá, okno se otevře po dokončení. Verze EXE musí odpovídat zdrojovým datům.

```powershell
python -B experiments/demo.py .build/minilm-offline .build/ph-models --exe .\petr-mail.exe --lang cs
```

Výpočet používá jen `examples.json` a `references-v1.txt`. Rodič předá texty anonymní rourou izolovanému procesu Windows AppContainer bez síťových schopností. Po kontrole schématu předá EXE pouze matici 6 × 15 čísel. Přepnutí ukázek model znovu nespouští. Při chybě výpočtu se žádné náhradní výsledky neotevřou. Pro porovnání s uloženými čísly nahraďte `--exe .\petr-mail.exe --lang cs` volbou `--export .build/new-scores.json` s novou cestou.

## Místní kontrola otevřené zprávy

Po přípravě výše spusťte klienta přes místní spouštěč v důvěryhodné kopii projektu.

```powershell
python -I -B experiments/reader_a0.py .build/minilm-offline .build/ph-models --exe .\petr-mail.exe --lang cs
```

U otevřené zprávy vyberte **Zkontrolovat phishing**. Klient předá místnímu procesu předmět a čitelný text připravený pro citaci, vynechá řádky s úvodním znakem > a historii za známým oddělovačem. Citace bez rozpoznaného označení mohou zůstat. Do modelu se nepřidávají přílohy ani skrytý obsah. Model neposuzuje pravost odesílatele. Při nedostupném ověřeném textu, překročení limitu nebo chybě výpočtu nevznikne příznivý verdikt. U náhradního textu bez HTML se kontrola nenabízí.

Pro otevřený účet lze zvolit **Kontrolovat při otevření · tento účet a relace**. Volba zkontroluje i právě otevřenou zprávu. Platí jen pro zprávy s ověřeným HTML při tomto připojení. Neprochází schránku na pozadí. Při přepnutí účtu se nastavení ani výsledky nepřenášejí. **Vypnout automatické kontroly A0** zastaví nové kontroly. Probíhající výpočet může doběhnout.

Ve čtečce vyberte **••• → Inspektor zprávy** (anglicky **More message actions → Message inspector**). Panel v místě čtečky ukáže dostupné údaje k otevřené zprávě. Zobrazí i cíle odkazů jako neaktivní text. Mohou obsahovat soukromé parametry. Nesdílejte snímky skutečné pošty. Escape nebo křížek vrátí fokus do nabídky akcí. Přechodem k jiné zprávě se panel zavře.

Při dostupném výsledku A0 lze rozbalit všech 15 skóre a rozdíly od prahu. U nového výpočtu se zobrazí počet segmentů, počty obsahových tokenů bez CLS a SEP za celou zprávu a délky prvních 64 segmentů. Délky vznikají při skutečném průchodu modelem. Limit 64 omezuje výpis, nikoli výpočet. Počet vynechaných řádků zahrnuje citace začínající znakem > a historii od rozpoznaného oddělovače včetně. Vstup před segmentací lze rozbalit pouze při shodě s otiskem skutečného vstupu v paměti. Doba kontroly zahrnuje čekání na izolovaný proces.

Výsledek z paměťové nebo diskové cache neobsahuje původní vstup ani diagnostiku segmentů. Panel v takovém případě text nedopočítává z aktuální zprávy. Sám nespouští analýzu, nezapisuje obsah ani nevytváří síťové požadavky. Bez modelu zůstanou k dispozici technické údaje. Chybějící ověření původu ani nedostupný výsledek neznamenají bezpečnou zprávu.

Spouštěč a EXE používejte ze stejného sestavení. Protokol PM-A0-v2 posílá vedle skóre omezený souhrn délek, bez textu nebo identifikátorů tokenů. Starší verze protokolu není kompatibilní.

Po návratu ke stejné zprávě se dřívější výsledek zobrazí i při vypnuté automatické kontrole. Musí souhlasit ID, předmět i text pro citaci. Chybu můžete ručně zkusit znovu. Automatická kontrola ji při dalším otevření neopakuje. Každý účet má v paměti až 4 096 výsledků včetně chyb, s číselným skóre a otiskem se samostatnými náhodnými klíči pro relaci. Při zaplnění se uvolní nejstarší nepoužívaná položka.

### Obnova výsledků po restartu

Při spuštění s A0 může klient pro zapamatované připojení Microsoftu nebo Protonu použít místní databázi `%LOCALAPPDATA%\PetrMail-A0-v1\verdict.db`. Při dalším otevření stejné zprávy se načte i dřívější výsledek bez nové kontroly. Nastavení automatické kontroly se po restartu opět vypne. Spuštění bez A0 nic nevyhodnotí. Jednorázový účet, ukázkové schránky a režim testovacího odeslání výsledky na disk nezapisují.

Každý poskytovatel má pro zapamatovaný účet vlastní náhodný klíč chráněný [Windows DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) v kontextu uživatele. Uložení je podmíněno kontrolou vlastníka a přístupových práv místního adresáře i souborů. Databáze obsahuje číslo poskytovatele, neprůhledné otisky a chráněné hodnoty. Neukládáme předmět, tělo, adresy, původní ID zprávy ani tokeny. Počet záznamů a velikost souboru nejsou skryté. Ochrana nepokrývá škodlivý program spuštěný pod stejným uživatelem.

Pro vyhledání se používá varianta A0, identifikátor zprávy v účtu, předmět a text pro citaci. U Microsoftu se používá Immutable ID, u Bridge se při změně složky či UIDVALIDITY může změnit totožnost zprávy. Verze modelu je součástí chráněného záznamu. Aktualizace sama nevyhodnotí historii. Uložený neúspěch vyžaduje ruční opakování. Pokud při přihlášení úložiště není dostupné, zůstává k dispozici paměť relace. Při odpojení klient odstraní z databáze výsledky a klíč daného poskytovatele. Pozdní výsledek staré relace se po odpojení nemůže zapsat do nové generace.

Pokud u zapamatovaného účtu otevřete tutéž zprávu ve dvou procesech současně, druhý počká na výsledek prvního. Čekání probíhá na pozadí nejvýše 95 sekund. Při překročení limitu klient nezahájí souběžný výpočet. Po ukončení prvního procesu bez zápisu může druhý provést vlastní kontrolu. Sdílení vyžaduje funkční místní úložiště. U jednorázových připojení se paměť mezi procesy nesdílí.

Název [zámku Windows](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw) vychází z odděleného otisku s klíčem účtu. Proces po získání zámku znovu ověří připojení a přečte výsledek. Po dobu výpočtu nedrží otevřenou transakci SQLite.

Spouštěč připraví dočasné soubory runtime a vektory 600 umělých vzorů. Obsah vybrané zprávy předá pouze v paměti anonymními rourami do izolovaného procesu Windows AppContainer bez síťových schopností. Čtečka nezmění zprávu, neotevírá odkazy a na výpočet čeká na pozadí. Běžné spuštění EXE žádný model nespouští. Pro každou novou kontrolu se dopředu načte nový izolovaný proces. První kontrola i dvě rychlé kontroly za sebou mohou čekat na načtení. Po zavření klienta se ukončí i čekající proces.

Při prvním spuštění A0 se vedle modelu může uložit `minilm-a0-9fa5df9bd5da6092.f32` (921 600 bajtů). Obsahuje výhradně vektory 600 syntetických vzorů. Je oddělený od uložených výsledků zpráv chráněných DPAPI. Před použitím se kontroluje otisk zdrojů výpočtu, délka a SHA-256 vektorů (`9fa5df9bd5da60929cafee84a748c5685959ba9089c35751c1bd53e82db56eb0`). Kontroly modelu a prostředí zůstávají aktivní. Pokud soubor chybí nebo nevyhoví, vektory se spočítají pro aktuální relaci. Existující soubor se nepřepisuje. Při zákazu zápisu nebo odlišných bajtech výsledku na jiném procesoru může být příprava pomalejší. Pro obnovení poškozeného souboru po zavření klienta smažte pouze uvedený soubor .f32.

Měření z kořene repozitáře s připravenými offline soubory a novou výstupní složkou:

```powershell
python -I -B experiments/benchmark_bank.py .build/minilm-offline .build/ph-models .build/bank-comparison
```

Na testovacím Windows x64 v pěti dvojicích se střídáním pořadí klesl medián přípravy vektorů ze 7 826 na 12 ms a čas od začátku přípravy prostředí po první výsledek z 13,21 na 7,31 s. Měření používá dočasnou složku a ověřuje přesnou shodu všech 15 skóre na každé ze čtyř umělých zpráv. Čas zahrnuje načtení prostředí a ukončení prvního výpočetního procesu. Dobu čekání v GUI ani přesnost detekce tento test neměří.

Test bez přihlášení s místním modelem spustíte přes `scripts\Test-A0.ps1 -Exe .\petr-mail.exe -Archives .build\minilm-offline -Models .build\ph-models -Lang cs` ve Windows PowerShellu 5.1. Pro anglické rozhraní použijte `-Lang en`.

Použitý runtime zahrnuje CPython 3.11.9 (PSF), NumPy (BSD), ONNX Runtime (MIT), tokenizers (Apache-2.0) a packaging (Apache-2.0 nebo BSD). Pro kontrolu bez stažení modelu spusťte `python -B -m unittest discover -s experiments`. Kontrolu izolace spouští také Windows CI.
