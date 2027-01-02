# Stav přejímky klienta pro Windows 11

Větev je určena pro vývojové ověření. Zelený běh sestavení nezastupuje přejímku PRD. Uvedené výsledky platí pro konkrétní zkoušku. Do veřejných protokolů nevkládejte poštu, adresy, autentizační data ani snímky živé schránky.

## Kontrola citlivých polí v e-mailu

V místní ukázce Pilot · 123 ověřte v češtině a angličtině samostatné upozornění na zablokovaná pole pro heslo a jednorázový kód. Stejná informace patří do přehledu inspektoru zprávy a zůstává dostupná bez AI. Test s místním simulátorem Bridge a přepínačem `-CheckA0` má rozpoznat pole platební karty bez předání jeho hodnoty modelu. Po změně zprávy se důvod nesmí přenést. Formulář je vždy neaktivní.

Kontrola vychází z deklarovaných účelů polí input (typ password nebo údaje autocomplete). Nerozpoznává žádosti v obrázcích ani v samotném textu. Běžný formulář či cizí doména samy ke spuštění tohoto upozornění nestačí. Nepřítomnost upozornění nezaručuje bezpečnost zprávy.

## Doložené dílčí výsledky

- Odeslání přes místní simulátor Proton Bridge prošlo ve Windows v obou jazycích, vždy zvlášť s potvrzením a s výpadkem po předání dat. Před posledním krokem simulátor odpověděl nejprve 451 a pak 550. V obou případech zůstal text v konceptu a další pokus vyžadoval kliknutí. Po 250 klient zavřel koncept. Po výpadku zůstalo odeslání blokované i po úpravě textu a opětovném otevření. Simulátor ověřil adresu odesílatele, příjemce, počet předání a nepřítomnost dalšího spojení IMAP během testu. Skutečné doručení a počet kopií v Odeslané poště placeného Protonu zbývá ověřit.
- Opakování v PowerShellu 7 vyžaduje uloženou relaci testovacího Microsoft účtu. Pro každou kombinaci `-Lang cs` nebo `-Lang en` a `-SimulatedDelivery Accept` nebo `-SimulatedDelivery Drop` spusťte `.\scripts\Test-BridgeUI.ps1 -Exe .\petr-mail.exe -Live -Lang cs -SimulatedDelivery Drop` s příslušnými parametry. Test otevře odpověď pouze na umělou zprávu v jednorázovém profilu místního simulátoru s vlastním certifikátem. Simulátor nepředává data dalším serverům. Bez `-SimulatedDelivery` zůstává test bez pokusu o odeslání.

- [Revize 98ca4ef](https://github.com/robot1petra/petruv-mail-klient/commit/98ca4ef8c8a65885dc0a62aef6f5c007192b424d) prošla místním testem `Test-BridgeUI.ps1` v češtině a angličtině. Microsoft obnovil testovací relaci. Připojení k simulovanému Bridge, otevření HTML a přepnutí účtů s rozepsanou odpovědí prošly bez odeslání. Integrační test `cargo test --locked --test bridge` prověřil i SMTP v místním simulátoru a odmítnutí jiného certifikátu. Doručení v Protonu nebylo ověřeno.
- U stejné revize prošla kontrola A0 na umělých zprávách v obou jazycích, bez přenosu pošty do cloudu AI. Vizuálně bylo ověřeno světlé české rozhraní a tmavé anglické rozhraní při šířce 465 DIP. Po změně na neověřený prostý text zmizel předchozí výsledek. Po návratu ke zdrojové zprávě se skóre nezměnilo. Vývojový záchyt 48,9 % nesplňuje 60% cíl, proto zůstává analýza experimentální a ruční.

- [Běh 52849133589](https://github.com/robot1petra/petruv-mail-klient/actions/runs/52849133589) obsahuje české snímky sedmi syntetických zpráv při šířkách 465 a 1024 DIP. Ve všech 14 případech se našlo tělo i předmět. Vzor 5 má panel se třemi nálezy. Snímky zahrnují posun na konec.
- [Běh 52849721496](https://github.com/robot1petra/petruv-mail-klient/actions/runs/52849721496) prošel 51 jednotkovými testy. Na Windows byla zkontrolována shoda SHA-256 a v samostatné schránce proběhla kontrola doručených i odeslaných zpráv, kalendáře, obnovení účtu a předvyplnění adresy. V referenční zprávě zůstalo 28 nativních odstavců a 14 obsahových kontrol.
- Kontroly čtení neodesílají zprávy. Pouze explicitní režim `--test-delivery` po uživatelském souhlasu vytváří testovací data podle [návodu](SIGNIN.md). Opakovaně kontrolujte stejný identifikátor.

## Otevřené podmínky vydání

| Test | Aktuální pokrytí a zbývající práce |
|---|---|
| T01 | Částečně. Ověřen návrat k odpovědi po přepnutí mezi Microsoftem a simulovaným Bridge. Zbývají dvě skutečné schránky, kontrola aliasů, adresátů a oddělení výsledků hledání. |
| T02 | Ověřeno osobní přihlášení a automatická obnova. Chybí Exchange Online, WAM, MFA, passkey a podnikové zásady. |
| T03 | Odeslání sobě je samostatný test. Ověřit skutečné koncepty, odpovědi, odlišné Reply-To, souběh a výpadky. |
| T04 | Hlášení funguje jen v místní simulaci. Ověřit skutečnou klasifikaci a opravy. |
| T05 | Obsah je neaktivní. Zbývá nezávislé měření sítě pro všechny scénáře. |
| T06 | Chybí úplná práce s přílohami, ověřený dekodér a testy rozhodnutí Windows. |
| T07 | Ověřit zpracování pozvánek a všechny odpovědi. |
| T08 | Založení testovací události bez hostů je ověřeno. Ověřit správu schůzek s hosty ve schváleném testovacím prostředí. |
| T09 | Doplnit a ověřit správu sérií a výjimek přes změnu času. |
| T10–T12 | Zatím bez úplné šifrované offline synchronizace, limitů jednotlivých účtů a obnovy. |
| T13 | Zbývá průchod klávesnicí a čtečkou obrazovky. |
| T14 | Ověřeno x64. Prověřit závislosti a dokumentační kontrolu ARM64. |
| T15 | [Běh 52916449213](https://github.com/robot1petra/petruv-mail-klient/actions/runs/52916449213) ověřil přetažení přes dva formátované odstavce a Ctrl+C, zrušení kontroly cíle a zobrazení syntetického PNG na vyžádání. Zbývá ověřit čtení asistivní technologií, aktivaci odkazů všemi cestami, živé načtení CID a T05. Výběr přes hranice samostatných bloků používá zvláštní pole. |
| T16 | Modelový test s 10 000 položkami ověřuje identitu výběru a odstranění. Zbývá měření posunu v GUI a souběh přepnutí účtů. |
| T17 | Ověřit Předčítání a NVDA ve třech měřítkách a vysokém kontrastu. |
| T18 | Balíček je nepodepsaný. Zbývá podepsané nasazení a trasování na čistém spravovaném systému. |
| T19 | Prošly přepínače cs a en. Zbývá kombinace systémových jazyků a regionů. |
| T20 | Snímky samy nedokládají úplnost. Ověřit každý prvek, oba motivy, jazyky a dolní části zpráv po každé změně. |
| T21 | Ověřeny jednoduché selektory, pořadí pravidel, priorita !important, zděděné pozadí, změna barvy uvnitř skrytého textu a odmítnutí citace při nevyhodnotitelném stylu. Zbývá širší sada CSS v obou motivech. |
| T22 | U testovaných řídicích znaků se vypisují kódy. Ověřit všechny kontexty včetně příloh a legitimní kombinace napříč textovými uzly. |
| T23 | Panel je oddělený od těla. Zbývá ověřit asistivní technologie, offline a přepnutí účtu. |
| T24 | [Běh 52863983726](https://github.com/robot1petra/petruv-mail-klient/actions/runs/52863983726) ověřil celý výběr v poli pro kopírování přes Ctrl+A a Ctrl+C před prohlédnutím nálezů i po něm. Zbývá ověřit jednotlivé prvky formátovaného těla a cesty do konceptů a odeslaných dat. |
| T25 | Ověřit výběr na obou závitech, překryvy, datum, půlnoc a změnu času v online i offline režimu. |

Zbývá také uživatelská zkouška podle PRD se skupinou pěti nových uživatelů.
