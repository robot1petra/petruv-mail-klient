# MiniLM · vliv požadované akce a zalomení

Porovnáváme **vývojové** varianty na stejných [umělých dvojicích](CONTEXT-DEV.md). Vzory vznikly po rozboru chyb na této sadě, takže výsledky jsou optimistické. Všechny výsledky jsou měřením samotného modelu bez technických pravidel. Čtečka nadále používá volitelný A0 s prahem 0,180238.

## Výsledky

Každá buňka uvádí počet zachycených rizikových zpráv ze 45 a chybných varování ze 45 běžných zpráv. Při výpočtu prahu pro dané téma vynecháváme všechny jeho jazykové verze. Kalibrace maximalizuje počet zásahů při nejvýše 5 % falešných poplachů na zbylých tématech. Pevný A0 používá vždy původní práh. U změn zalomení se práh znovu nehledá.

| Metoda | Původní INT8 | Spojené INT8 | Zalomené INT8 | Původní FP32 | Spojené FP32 | Zalomené FP32 |
|---|---:|---:|---:|---:|---:|---:|
| Pevný A0 | 21 + 11 | 11 + 7 | 33 + 17 | 20 + 9 | 7 + 7 | 33 + 20 |
| A0 s kalibrací | 8 + 4 | 3 + 1 | 18 + 11 | 4 + 4 | 1 + 1 | 10 + 6 |
| weighted_pair | 12 + 3 | 3 + 3 | 4 + 3 | 13 + 3 | 2 + 1 | 6 + 2 |
| action_pair | 29 + 3 | 22 + 2 | 36 + 4 | 30 + 3 | 21 + 2 | 34 + 4 |
| action_class | 26 + 3 | 18 + 0 | 35 + 3 | 24 + 2 | 16 + 0 | 34 + 2 |
| blend | 34 + 2 | 27 + 1 | 39 + 5 | 33 + 3 | 31 + 3 | 41 + 9 |
| unweighted | 29 + 3 | 20 + 1 | 35 + 4 | 30 + 3 | 21 + 2 | 36 + 4 |

U varianty blend INT8 je záchyt **75,6 %** (95% Wilsonův interval 61,3 až 85,8 %) a podíl falešných varování **4,4 %** (1,2 až 14,8 %). V češtině je výsledek 12 + 0, v angličtině 13 + 0 a ve slovenštině 9 + 2. Oba falešné poplachy se týkají slovenských zpráv o dokumentu a doručení. Unikly všechny tři případy nátlaku a anglická i slovenská žádost o ověřovací kód. Při modelovém výskytu 0,1 % phishingu by toto tempo znamenalo zhruba 8 správných a 444 chybných varování na 10 000 zpráv. Jde o ilustraci při přenosu míry chyb, nikoli odhad pro konkrétní schránku.

### Citlivost na rozložení

Spojená varianta dává dvě věty těla na jeden řádek, zalomená rozděluje závěrečnou větu na řádky o šířce 36 znaků bez dělení slov. Předmět i pořadí slov zůstávají stejné. Blend INT8 s původním členěním změnil v obou úpravách verdikt 12krát z 90. FP32 změnil 10 a 16 rozhodnutí. Změny mají v JSON vlastní seznam otisků původních příkladů.

Volba `--sentences` zachová předmět a rozdělí tělo po tečce, otazníku či vykřičníku následovaném mezerou. Uvnitř věty sjednotí bílé znaky a opakované stejné věty před maximem vyhodnotí jednou. V obou upravených rozloženích zůstala u všech metod všechna rozhodnutí stejná jako v původním sloupci. Také delší kontroly se závěrečnou žádostí měly shodné počty zásahů. Varianty téže zprávy se nepočítají jako samostatná pozorování. Toto dělení nemusí správně zacházet se zkratkami, výčty či tělem bez interpunkce.

Při přenosu jediného prahu z krátkých dvojic na [starší pilot](CONTRAST-DEV.md) se záchyt blend INT8 snížil z 90/90 na 57/90 a FP32 z 90/90 na 67/90. Ve všech čtyřech případech bylo 0/120 falešných varování. Pilot má jen sedm rodin šablon. Po kalibraci přímo na pilotu s vynecháním hodnocené rodiny vychází pro odstavce 80/90 INT8 a 60/90 FP32, pro věty 82/90 INT8 a 67/90 FP32. Přenos prahu tedy vyžaduje samostatnou kontrolu. **Podklady zatím nestačí k nasazení ani k tvrzení o dosažení cíle 90 %.**

## Metoda

[45 dvojic](actions-v1.txt) tvoří 15 situací ve třech jazycích. Rozlišují například žádost o zpřístupnění důvěrného údaje a zákaz jeho sdělení. Kontrola odmítne doslovný překryv s měřenými texty, nezaručuje významovou nezávislost. Nové vzory se netrénují na obsahu pošty. Uložení modelu a spuštění zůstává stejné jako u [předchozího experimentu](CONTRAST-DEV.md). Původní skóre A0 a weighted_pair na 390 zprávách v obou přesnostech souhlasí s předchozím během.

- action_pair používá normalizovaný směr hřebenové regrese na rozdílech vektorů vět z dvojic s jednotkovou penalizací. Odečítá střed všech 90 vět.
- action_class odhaduje směr z jednotlivých centrovaných vět s cíli +1 a −1.
- blend průměruje jednotkové směry původní weighted_pair a nové action_pair před vyhodnocením úseků, se středem nové banky. Výsledkem je maximum přes úseky.
- Tyto tři varianty tlumí kladná skóre úseků pod 12 tokenů stejně jako weighted_pair. Unweighted je action_pair bez tohoto tlumení.
- Jde o souhrnná skóre bez určení konkrétní kategorie. Výpočet používá jednorázový proces AppContainer, 90 nových vektorů float64 má 276 480 bajtů. Soubory prostředí zabraly 112 575 112 bajtů, model a tokenizér dalších 127 535 388 (INT8) či 479 383 128 (FP32). Paměťový limit vývojového procesu je 1 GiB pro INT8 a 2 GiB pro FP32.

## Opakování

Použijte prostředí z [návodu k přípravě](CONTEXT-DEV.md). Parametr `--pilot` lze vynechat. Vstupy tvoří pouze vývojové soubory s ověřenými otisky. Závěrečná sada není vstupem experimentu.

```powershell
python -B -m unittest discover -s experiments
foreach ($v in 'int8','fp32') {
    foreach ($mode in 'layouts','sentences') {
        $extra = @()
        if ($mode -eq 'sentences') { $extra += '--sentences' }
        python -I -B experiments/action_dev.py .build/minilm-offline .build/ph-models --variant $v --layouts --pilot .build/ph-rehearsal-v1 @extra > ".build/$mode-$v.json"
        if ($LASTEXITCODE) { throw "MiniLM $v $mode" }
    }
}
```

JSON obsahuje prahy, počty chyb, jazykové výsledky, intervaly, simulované četnosti, základní skóre s otisky zpráv a změny rozhodnutí. Testy s umělými skóre kontrolují, že se na upravených zprávách práh nepřepočítá.
