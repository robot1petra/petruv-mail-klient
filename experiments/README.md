# MiniLM v Petr Mailu

Ve schránce klikněte dole vedle upozornění na **MiniLM**. Prohlížeč funguje i bez účtu přes `petr-mail.exe --minilm --lang cs`. V běžném balíčku jsou jen pevné ukázky a jejich skóre. Model a interpret se nespouštějí při čtení pošty.

Ve čtečce po ruční kontrole uvidíte při překročení nebo dosažení prahu téma a konkrétní doporučení. Například u žádosti o ověřovací kód vás klient upozorní, abyste ho nikomu nesdělovali. Téma je odhad podle podobnosti textu. Pod prahem se nezobrazuje potvrzení bezpečnosti. Číselné skóre a práh rozbalíte přes **Jak A0 hodnotí text**. Při změně zprávy se starší výsledek nepřenese na novou zprávu.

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

Po návratu ke stejné zprávě se dřívější výsledek zobrazí i při vypnuté automatické kontrole. Musí souhlasit ID, předmět i text pro citaci. Chybu můžete ručně zkusit znovu. Automatická kontrola ji při dalším otevření neopakuje. Každý účet má v paměti až 4 096 výsledků včetně chyb, s číselným skóre a otiskem se samostatnými náhodnými klíči pro relaci. Při zaplnění se uvolní nejstarší nepoužívaná položka. Po odpojení ani restartu se výsledky neobnovují.

Spouštěč připraví dočasné soubory runtime a vektory 600 umělých vzorů. Obsah vybrané zprávy předá pouze v paměti anonymními rourami do izolovaného procesu Windows AppContainer bez síťových schopností. Čtečka nezmění zprávu, neotevírá odkazy a na výpočet čeká na pozadí. Běžné spuštění EXE žádný model nespouští. Pro každou novou kontrolu se dopředu načte nový izolovaný proces. První kontrola i dvě rychlé kontroly za sebou mohou čekat na načtení. Po zavření klienta se ukončí i čekající proces.

Test bez přihlášení s místním modelem spustíte přes `scripts\Test-A0.ps1 -Exe .\petr-mail.exe -Archives .build\minilm-offline -Models .build\ph-models -Lang cs` ve Windows PowerShellu 5.1. Pro anglické rozhraní použijte `-Lang en`.

Použitý runtime zahrnuje CPython 3.11.9 (PSF), NumPy (BSD), ONNX Runtime (MIT), tokenizers (Apache-2.0) a packaging (Apache-2.0 nebo BSD). Pro kontrolu bez stažení modelu spusťte `python -B -m unittest discover -s experiments`. Kontrolu izolace spouští také Windows CI.
