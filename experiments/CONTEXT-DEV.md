# Umělé dvojice zpráv pro MiniLM

Pevný A0 na CPU INT8 zachytil **21/45** rizikových textů (46,7 %, Wilsonův 95% interval 32,9–60,9 %) a označil **11/45** běžných (24,4 %, 14,2–38,7 %). Žádná z variant nesplnila vývojový cíl 60 % při nejvýše 5 % falešných poplachů. Nastavení čtečky se nemění.

Každé číslo v tabulce uvádí počet zachycených rizikových a počet nesprávně označených běžných zpráv. Každá skupina má 45 zpráv. Delší verze týchž zpráv slouží jen ke kontrole konce, nelze je započítat jako nezávislé příklady.

| Metoda | INT8 krátké | INT8 dlouhé | FP32 krátké | FP32 dlouhé |
|---|---:|---:|---:|---:|
| A0, práh 0,180238 | 21 / 11 | 21 / 11 | 20 / 9 | 20 / 9 |
| paragraph | 8 / 4 | 8 / 4 | 4 / 4 | 4 / 4 |
| paragraph_pool | 11 / 3 | 11 / 3 | 11 / 3 | 11 / 3 |
| joined | 9 / 1 | 13 / 6 | 7 / 3 | 12 / 6 |
| joined_pool | 4 / 4 | 8 / 2 | 6 / 3 | 7 / 2 |

U obou modelů se téma s nejvyšším skóre A0 shodlo se zamýšleným tématem jen u osmi zachycených krátkých zpráv. Témata se překrývají, přesto je to důvod zacházet s konkrétní radou opatrně. INT8 označil všechny tři běžné texty o MFA a přehlédl všechny rizikové texty o platbách. U dlouhých českých zpráv obě spojené varianty minuly všech 15 rizikových případů.

## Postup

Každá dvojice má stejný předmět a úvod. Změní se pouze poslední odstavec. Jde o krátké umělé popisy situací ve třech jazycích, nikoli odhad účinnosti na osobní poště. Překlady jsou příbuzné a intervaly pouze orientační. Dlouhá varianta vloží před závěr 32 stejných vět. Model dostane jen texty seřazené podle otisku. Testovací sada 1 000 zpráv ani technické kontroly do měření nevstupují.

A0 i paragraph počítají rozdíl nejlepších podobností v rámci tématu v každém úseku. Přípona pool vybírá běžný vzor napříč tématy. Joined nejdřív spojí řádky mezerou. Dělení do 128 tokenů včetně speciálních zůstává aktivní. Kromě pevného A0 vynechává kalibrace vždy celé hodnocené téma ve všech jazycích a všechny dlouhé verze. Ze zbývajících 42 + 42 vybírá práh s nejvíce zásahy při nejvýše dvou falešných poplaších, při shodě méně poplachů a poté vyšší práh. Limit se na vynechané skupině může překročit. Bez použitelného prahu je výsledek neznámý. Při chybě procesu nebo schématu se celý běh odmítne.

## Reprodukce ve Windows

Po [přípravě archivu a INT8](README.md) doplňte FP32. Příkazy spusťte z kořene projektu v PowerShellu 7.

```powershell
$fp = (Get-Content experiments/models.json -Raw | ConvertFrom-Json) | Where-Object file -eq minilm.onnx
Invoke-WebRequest $fp.url -OutFile .build/ph-models/minilm.onnx
python -B -m unittest discover -s experiments
foreach ($v in 'int8','fp32') {
    python -I -B experiments/context_dev.py .build/minilm-offline .build/ph-models --variant $v > ".build/report-$v.json"
    if ($LASTEXITCODE) { throw "MiniLM $v" }
}
```

Výstup obsahuje prahy, změny proti A0, členění podle jazyka a tématu a skóre ve formátu [index tématu od nuly podle bank.py, rozdíl, počet úseků]. Podíly jsou trojice [odhad, dolní mez, horní mez]. Accuracy počítá známé výsledky, recall a FPR všechny příslušné zprávy. Simulace uvádí [správná, falešná varování] na 10 000 zpráv pro 10 či 100 rizikových. Nejde o pozorované počty.
