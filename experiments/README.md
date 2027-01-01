# MiniLM v Petr Mailu

Ve schránce klikněte dole vedle upozornění na **MiniLM**. Prohlížeč funguje i bez účtu přes `petr-mail.exe --minilm --lang cs`. V běžném balíčku jsou jen pevné ukázky a jejich skóre. Model a interpret se nespouštějí při čtení pošty.

## Co skóre znamená

Multilingual MiniLM L12 v2 v provedení INT8 AVX2 porovnává úseky zprávy o nejvýše 128 tokenech s 20 podvodnými a 20 běžnými formulacemi pro každé z 15 témat. Pro každý úsek odečte nejvyšší kosinovou podobnost s běžnými vzory od nejvyšší podobnosti s podvodnými. V každém tématu zobrazíme největší rozdíl ze všech úseků. Vzory vznikly kombinací čtyř dvojic formulací s pěti kontexty. Šest ilustrací v okně nepoužíváme jako test přesnosti.

Na [vývojové sadě se sedmi rodinami šablon](https://github.com/robot1petra/petruv-mail-klient/blob/593253541c6dc37e054599041e3d2fd83b08b1ac/docs/PHISHING-EXPERIMENTS.md) byl záchyt 41,1 % a podíl falešných poplachů 4,2 %. Cíle jsou 90 % a nejvýše 1 %. Uvedené počty se týkají dřívějšího vývojového měření s vynecháním jedné rodiny při kalibraci. Výsledky nelze přenést na běžnou schránku. Skóre nejsou pravděpodobnosti. Automatická varování zůstávají vypnutá.

## Nový místní výpočet

Na Windows x64 s AVX2, Pythonem 3.11 x64 a PowerShellem 7 spusťte z kořene důvěryhodné kopie projektu. Jen příprava souborů potřebuje síť. Manifest uvádí verze, zdroje, licence a SHA-256. Kód odmítne změněné archivy a modely. Při distribuci závislostí je potřeba znovu posoudit verze a licence.

```powershell
New-Item -ItemType Directory -Force .build/minilm-offline,.build/ph-models | Out-Null
Invoke-WebRequest https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip -OutFile .build/minilm-offline/python-3.11.9-embed-amd64.zip
python -m pip download --only-binary=:all: --no-deps --require-hashes -r experiments/wheels.txt -d .build/minilm-offline
Get-Content experiments/models.json -Raw | ConvertFrom-Json | ForEach-Object {
    foreach ($asset in $_) { Invoke-WebRequest $asset.url -OutFile (Join-Path .build/ph-models $asset.file) }
}
```

Dále lze pracovat bez sítě. Upravte cestu k aktuálnímu sestavení. Výpočet chvíli trvá, okno se otevře po dokončení. Verze EXE musí odpovídat zdrojovým datům.

```powershell
python -B experiments/demo.py .build/minilm-offline .build/ph-models --exe .\petr-mail.exe --lang cs
```

Výpočet používá jen `examples.json` a `references-v1.txt`. Rodič předá texty anonymní rourou izolovanému procesu Windows AppContainer bez síťových schopností. Po kontrole schématu předá EXE pouze matici 6 × 15 čísel. Přepnutí ukázek model znovu nespouští. Při chybě výpočtu se žádné náhradní výsledky neotevřou. Pro porovnání s uloženými čísly nahraďte `--exe .\petr-mail.exe --lang cs` volbou `--export .build/new-scores.json` s novou cestou.

Použitý runtime zahrnuje CPython 3.11.9 (PSF), NumPy (BSD), ONNX Runtime (MIT), tokenizers (Apache-2.0) a packaging (Apache-2.0 nebo BSD). Pro kontrolu bez stažení modelu spusťte `python -B -m unittest discover -s experiments`. Kontrolu izolace spouští také Windows CI.
