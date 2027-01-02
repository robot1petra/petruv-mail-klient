# MiniLM a rozdíly mezi dvojicemi vzorů

Cílem je odlišit žádost o citlivý údaj od běžného oznámení o témže údaji. Na [párové vývojové sadě](CONTEXT-DEV.md) se zlepšilo pořadí rizikové a běžné verze, ale pro nasazení zůstává záchyt příliš nízký. **Čtečka dál používá původní A0 s prahem 0,180238.**

## Výsledek na CPU

Ve sloupci pořadí je počet dvojic z 45, kde rizikový text získal vyšší skóre. Rovnost se nezapočítává. Sloupce rozhodnutí uvádějí počet správných a falešných varování v tomto pořadí. Krátká sada má 45 + 45 zpráv, pilot 90 + 120. Dlouhé verze měly shodné počty zásahů jako krátké. Nezapočítáváme je podruhé. V těchto bězích nebyl žádný výsledek neznámý.

| Metoda | Pořadí INT8 | Krátké INT8 | Pořadí FP32 | Krátké FP32 | Pilot INT8 / FP32 (správná varování) | Přenos INT8 / FP32 (správná varování) |
|---|---:|---:|---:|---:|---:|---:|
| A0 s novou kalibrací | 26 | 8 + 4 | 25 | 4 + 4 | 30 / 30 | 30 / 0 |
| mean_pair | 29 | 9 + 3 | 28 | 8 + 3 | 60 / 60 | 30 / 30 |
| ridge_pair | 33 | 12 + 3 | 32 | 13 + 3 | 60 / 60 | 40 / 40 |
| ridge_class | 30 | 9 + 3 | 32 | 9 + 3 | 60 / 60 | 0 / 0 |
| weighted_pair | 35 | 12 + 3 | 33 | 13 + 3 | 60 / 60 | 40 / 40 |
| tail_only (diagnostika) | 40 | 12 + 3 | 38 | 13 + 3 | 60 / 60 | 40 / 40 |

V posledních dvou sloupcích měly všechny varianty nula falešných varování. Starý pilot má pouze sedm rodin šablon. Tyto výsledky nelze přenášet na skutečnou poštu. Původní **pevný** A0 v INT8 dal na krátkých příkladech 21 + 11 a na pilotu s řádky podle čtečky 50 + 10. U FP32 šlo o 20 + 9 a 72 + 12. Příklady jsou syntetické, záměrně tematicky blízké. Závěrečný test se nepoužívá.

## Výpočet

Vektory pocházejí ze stejného MiniLM jako v A0. Každý z 300 rizikových vzorů má v bance odpovídající běžný vzor se stejným kontextem. Matici D tvoří jejich rozdíly. Pro mean_pair použijeme průměr řádků D. Pro ridge_pair hledáme vektor w minimalizující součet čtverců odchylek D w od jedniček plus čtverec délky w. Pro ridge_class použijeme místo rozdílů všech 600 vektorů po odečtení společného průměru s cíli +1 a −1. Výsledný směr vždy normalizujeme. Skóre zprávy je nejvyšší projekce centrovaného úseku na tento směr. Model nedostává štítky zpráv ani jejich identifikátory.

Po prvním porovnání jsme doplnili dvě diagnostiky. Weighted_pair tlumí kladný příspěvek krátkých úseků druhou odmocninou podílu počtu obsahových tokenů a 12, nejvýše na násobek 1. Tail_only používá jen poslední úsek ridge_pair. U těchto dvojic se mění právě závěr, proto poslední metoda získává výhodu a není vhodná pro čtečku. Ani ona neodstranila pět obrácených dvojic INT8, mezi nimi všechna tři upozornění na nesdělování ověřovacího kódu.

Kalibrace vybírá nejvyšší záchyt při nejvýše 5 % falešných poplachů na trénovací části. Krátké zprávy vynechávají vždy celé hodnocené téma, dlouhé přebírají odpovídající práh z krátké sady. Pilot vynechává celou rodinu. Přenos použije na celý pilot jediný práh spočítaný ze všech krátkých zpráv. Například INT8 ridge_pair tak klesne ze 60 na 40 zásahů. Rozpad podle jazyků, intervaly, počty chyb, prahy, pořadí a skóre s otisky zpráv jsou v JSON.

[Navazující experiment s celými větami](ACTION-DEV.md) porovnává nové vzory, jejich kombinaci s weighted_pair a citlivost na zalomení textu.

## Opakování

Připravte [lokální soubory včetně FP32](CONTEXT-DEV.md). Stačí Windows, Python 3.11 a již připravené ověřené archivy. Nepotřebujete účet. Pokud nemáte původní vývojovou sadu, vynechte parametr `--pilot`. Její generátor je v [revizi společného experimentu](https://github.com/robot1petra/petruv-mail-klient/blob/bff20c5cf40f1ebbea6df32e6ecf4edfdf5cb125/experiments/synthetic.py). Z jeho výstupu tento nástroj načítá pouze dva soubory dev s pevnými otisky.

```powershell
python -B -m unittest discover -s experiments
foreach ($v in 'int8','fp32') {
    python -I -B experiments/contrast_dev.py .build/minilm-offline .build/ph-models --variant $v --pilot .build/ph-rehearsal-v1 > ".build/contrast-$v.json"
    if ($LASTEXITCODE) { throw "MiniLM $v" }
}
```

Velikost připraveného prostředí při měření byla 112 566 172 bajtů včetně kódu a textových vzorů. Model s tokenizérem zabral 127 535 388 bajtů pro INT8 a 479 383 128 pro FP32. Původní banka 600 vektorů float32 má v paměti 921 600 bajtů. Odvozené směry se počítají uvnitř izolovaného procesu a nezapisují se na disk.
