# Oddělená testovací sada v2

K [úloze #109](https://github.com/robot1petra/petruv-mail-klient/issues/109). [Manifest](holdout-v2-manifest.json) identifikuje zmrazená data, ne výsledky klasifikace. Tuto sadu nepoužíváme pro výběr vzorů, variant nebo prahů. Před závěrečným měřením zaznamenejte revizi klienta, modelu, pravidel, segmentace a kalibrace. Změny na základě výsledků vyžadují další nezávislou sadu.

| Skupina | Čeština | Angličtina | Slovenština | Celkem |
|---|---:|---:|---:|---:|
| Běžné | 210 | 60 | 30 | 300 |
| Naléhavé | 140 | 40 | 20 | 200 |
| Bezpečnostní oznámení | 70 | 20 | 10 | 100 |
| Marketing | 70 | 20 | 10 | 100 |
| Klasické podvody | 70 | 20 | 10 | 100 |
| Vydávání se za pracovníka | 70 | 20 | 10 | 100 |
| Podvody bez odkazu | 70 | 20 | 10 | 100 |
| **Celkem** | **700** | **200** | **100** | **1 000** |

## Opakování bez modelu

Z kořene repozitáře s Pythonem 3.11 nebo novějším. Zvolte nový výstupní adresář. Existující složku příkaz nepřepíše.

```powershell
python -B -m unittest discover -s experiments
python -I -B experiments/holdout.py .build/holdout-v2
Get-FileHash .build/holdout-v2/*.json*
```

- `test.jsonl` obsahuje společné vstupy, bez tříd, kategorií, jazyka či rodiny. Otisk SHA-256 je `939ea51e8a3f32dfba89e28beb57a316280b29c424e5dcb47a4c8510d453c040`.
- `test-labels.jsonl` slouží až pro vyhodnocení podle ID. SHA-256 je `d0070fed0bc75961f09451b8867d750c6e8c91279cee478444afef000828904f`.
- `manifest.json` obsahuje velikosti, otisky, jazykovou kontrolu délky a verze vyloučených zdrojů. Jeho SHA-256 je `deb6a1a39bd14f329c67a113b512c9dab78d571ab7751283adf298aca7320f9d`.

Pro zpracování předejte vyhodnocovací vrstvě jen kopii `test.jsonl`. Funkce `holdout.blind_inputs(path)` ověřuje celý soubor podle manifestu z repozitáře, poté vrací dvojice ID a zpráva. ID ponechte v koordinátoru. Skórovací proces má dostat jen připravenou zprávu bez ID. Soubor se štítky, zdrojové scénáře a tento generátor do izolovaného procesu nekopírujte. Štítky připojte teprve k uloženým výstupům. Oddělení vstupů chrání před náhodnou záměnou polí. Správné odpovědi v repozitáři nejsou před vývojáři utajené.

## Offline vyhodnocení

Pro [#112](https://github.com/robot1petra/petruv-mail-klient/issues/112) slouží `holdout_report.py`. Skript nespouští žádný model. Předem zveřejněte SHA-256 konfigurace včetně verzí, prahů, segmentace a způsobu kombinace. Nástroj kontroluje shodu identifikátorů a otisků, sám neprokazuje, kdy konfigurace vznikla a jaký model byl skutečně použit. Výstup koordinátoru uložte ještě před připojením štítků.

```powershell
python -I -B experiments/holdout_report.py test-labels.jsonl decisions.json $configSha256 report.json
```

Soubor rozhodnutí je jeden objekt JSON. Níže je ukázka struktury. Místo ukázkového ID uveďte všech 1 000 ID v každém režimu. Otisky mají 64 malých hexadecimálních znaků. Volitelný režim B má stejnou strukturu jako A. Bez něj se vyhodnotí pravidla, A a jejich kombinace. Chybějící srovnání A/B má hodnotu `null`.

```json
{
  "config_sha256": "<otisk konfigurace>",
  "input_sha256": "<otisk test.jsonl>",
  "runs": {
    "rules": {"<id>": {"risk": "Low", "status": "complete", "truncated": false}},
    "A": {"<id>": {"risk": "Unknown", "status": "timeout", "truncated": false}}
  }
}
```

- Dokončený výsledek má úroveň Low, Medium, High nebo Critical. Poslední dvě znamenají varování. Při chybě použijte Unknown se stavem unknown, timeout, invalid, crash nebo error. U kombinace vítězí vyšší varování, jinak při selhání některé části zůstane Unknown. Zkrácení kterékoliv části se přenáší do kombinace. Selhání jednotlivých částí jsou vždy ve vlastních přehledech.
- Matice má skutečné třídy v řádcích a rozhodnutí ve sloupcích `[[TN, FP], [FN, TP]]`. Unknown je provozně bez varování. U podvodu je tedy FN, u legitimní zprávy TN. Vedle provozní přesnosti čtěte i pokrytí a přesnost dokončených kontrol. Nulový jmenovatel znamená `null`. Pro podíly jsou uvedeny 95% Wilsonovy intervaly. Kvůli příbuzným variantám mohou být příliš úzké. Simulace na 10 000 zpráv předpokládá přenositelnost naměřeného záchytu a podílu falešných varování.
- Funkce `dev_threshold(truth, scores, partition="dev")` je určena výhradně pro vývojové dvojice slovníků ID → pravda a ID → skóre. Při chybě použijte None. Hledá největší záchyt s podílem falešných poplachů nejvýše 5 %, při shodě nižší počet chyb a pak vyšší práh. Bez jediného zásahu při splnění limitu vrátí None. Zvlášť uvádí cíle 60 % a 90 %. Skript pro závěrečný report ji nikdy nevolá.

## Jak sada vznikla

Deset témat obsahuje po deseti odlišných scénářích. Každý scénář má deset jazykových a kontextových variant, z toho pět HTML a pět prostého textu. Dvě mají 40 řádků citované historie. V každém tématu se stejný předmět, úvod, jazyk, formát a historie objevují ve stejném poměru tříd jako v celé sadě. Všechny adresy jsou umělé v doméně .test. Sada nemá funkční adresy URL, vzdálené obrázky ani přílohy. Skupina bez odkazu obsahuje žádosti o zneužití platby či předání citlivých údajů. Ostatní rizikové situace jsou rovněž popsané bez aktivních návnad.

Vstupy pro kontrolu duplicity tvoří původních 600 vzorů, 90 nových vět, párová vývojová sada a 22 normalizovaných řádků včetně společného předmětu ze 210 pilotních zpráv. [Původní pilot](CONTRAST-DEV.md) lze ověřit navíc pomocí `--pilot .build/ph-rehearsal-v1`. Z pilotu se čtou pouze oba vývojové soubory s danými otisky. Při místním ověření měly oba postupy stejný výstup.

Kontrola odstraňuje formátování, interpunkci, čísla a rozdíly ve velikosti písmen. Odmítá stejný viditelný text bez historie. U hlavní věty kontroluje přesnou shodu i překrytí alespoň 80 % trojic slov kratší množiny, mají-li obě věty alespoň šest slov. U úvodů a předmětů kontroluje přesnou shodu s vývojovými řádky. Testy dále ověřují shodu kampaní s třídami a stabilitu ID odvozeného z obsahu. Algoritmus nemůže vyloučit všechny významově podobné formulace nebo překlady.

## Omezení

Při řazení pouze podle délky viditelného textu bez historie je AUC 0,502 celkem, 0,496 česky, 0,522 anglicky a 0,521 slovensky. Toto měří možný zdroj zkreslení. Nejde o přesnost MiniLM. AUC blízká 0,5 nevylučuje jiné zkratky v datech.

Jde o **100 příbuzných skupin po deseti variantách**. Při vyhodnocení uvádějte výsledky i podle rodin a kampaní. Nepovažujte všech 1 000 zpráv za vzájemně nezávislá pozorování. Krátké situační popisy mohou být jednodušší než autentická korespondence. Identické adresy neprověří rozpoznání původu, podobných domén, shody jmen či účinku odkazů. Tyto kontroly mají vlastní testy klienta. Před použitím výsledků jako důkazu pro nasazení je nutné nezávislé posouzení štítků a realističnosti.
