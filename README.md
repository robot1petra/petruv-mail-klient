# Pošta a kalendář pro Windows 11

Jeden nativní klient pro Windows 11 x64. Používá Rust, Windows Reactor 0.101.0 a WinUI 3. Vedle Microsoftu nabízí zkušební připojení k Proton Mail přes místní Bridge. Testy rozhraní a sedm HTML vzorů používají stejný program bez účtu.

## Proton Mail Bridge · zkušební verze

Po restartu Bridge můžete v otevřené zprávě zvolit **Načíst zprávu znovu**. Pokud selhala aktualizace seznamu, použijte **Zkusit obnovit**. Obě akce pouze čtou poštu.

Postup najdete v [návodu k přihlášení](docs/SIGNIN.md). K jednomu účtu Microsoft lze připojit jeden účet Bridge. Nabízí seznam složek, hledání v aktuální složce, čtení a odesílání prostého textu z hlavní adresy nebo z vlastních aliasů nastavených pro společný režim. Koncept zůstává v paměti. Po návratu z editoru do pošty lze přepnout na druhý připojený účet a později pokračovat v původním konceptu. Současně lze mít rozepsaný jeden koncept. Ukládání a přidávání příloh, kalendář Protonu a změny příznaků nejsou dostupné. Úplná přejímka na skutečném Bridge dosud neproběhla.

Proton v seznamu označuje zprávy s přílohami podle struktury MIME. Při otevření žádá přes IMAP jen vybranou textovou část. Pro HTML a prostý text používá stejnou izolovanou čtečku. Názvy a velikosti souborů pocházejí z metadat Bridge. U kódovaných příloh je uvedena délka po zakódování. Ta se může lišit od velikosti původního souboru. Čtečka nezobrazuje náhledy těchto souborů. Pokud chybí podporovaná textová část, neotevře místo ní přílohu.

[Spuštění a ověření na PC](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/WINDOWS-TEST.md) · [Přihlášení](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/SIGNIN.md) · [Testy čtečky](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/TESTING.md)

## Jak klient chrání vaši poštu

Pokud odpověď míří na jinou adresu, čtečka i rozepsaná odpověď zobrazí její adresu. U podobných domén se stejnou veřejnou příponou ukážou také obě registrovatelné domény ve formátu ASCII. Kontrola rozpoznává vybrané zaměnitelné znaky a rozdíl jednoho znaku u delších názvů. Funguje místně i bez modelu. Neověřuje totožnost odesílatele. Před odesláním zkontrolujte pole Komu.

https://github.com/user-attachments/assets/6ef3d89f-a958-4421-ad4d-723357068c33

Český komentář · 40 sekund · [Soubor MP4 ke stažení (8,4 MB)](docs/media/mail-security-cs.mp4?raw=true)

Podívejte se, jak klient zobrazí HTML bez webového prohlížeče, odhalí skrytý pokyn pro umělou inteligenci a ukáže skutečný cíl odkazu ještě před kliknutím.

V ukázce a při spuštění s `--self-test` je hlášení simulované. V připojené poště Microsoftu vyžaduje [ruční hlášení](docs/SIGNIN.md#ruční-hlášení-a-přesun) výslovné potvrzení a jednorázový přístup k zápisu. Detekce skrytého obsahu zatím nepokrývá všechny případy.

## Experiment s rozpoznáváním phishingu

Při čtení zprávy klient porovná adresu uvedenou v popisku odkazu se skutečným cílem. U prvního zjištěného rozdílu zobrazí nad zprávou obě jména hostitelů. Kontrola se týká viditelných odkazů HTTPS dostupných k ověření, jejichž popisek je sám adresou HTTP nebo HTTPS. Přesměrování nerozbaluje. Rozdíl může vzniknout i u poštovní služby, která adresy přepisuje. Varování funguje bez MiniLM a zůstává viditelné i při nízkém skóre modelu.

Tlačítkem **MiniLM** vedle upozornění ve schránce otevřete šest umělých zpráv a výsledky pro 15 témat. Stejnou ukázku spustí `petr-mail.exe --minilm --lang cs` i bez přihlášení. Klient zobrazuje uložené výsledky. [Návod pro nový místní výpočet](experiments/README.md) používá izolovaný MiniLM INT8 na CPU.

Při ověřování po skupinách zachytila varianta A0 celkem 44 z 90 umělých podvodů a chybně označila 5 ze 120 legitimních zpráv. [Volitelná kontrola zpráv v místní čtečce](experiments/README.md#místní-kontrola-otevřené-zprávy) používá pevný práh 0,180238. Výchozí kontrola je ruční. Volitelně lze pro tento účet do konce relace zapnout kontrolu při otevření zprávy. U zapamatovaného účtu může spouštěč A0 obnovit předchozí výsledek i po restartu. Klient ukládá výsledky přes Windows DPAPI do místní databáze SQLite. U jednorázového účtu zůstávají pouze v paměti. Odpojení odstraní uložené výsledky daného poskytovatele. Výsledek nepotvrzuje bezpečnost a klient nic automaticky nepřesouvá.

## Jednorázový test doručení

Pouze s parametrem `--test-delivery` je k dispozici [živý test odeslání sobě](docs/SIGNIN.md). Vyžaduje samostatný souhlas a po kliknutí na testovací tlačítko odešle dvě pevně dané zprávy a vytvoří jednu událost bez účastníků. Nepoužívá uložené přihlášení. Níže popsaná omezení platí pro běžný režim.

## Co lze vyzkoušet u Microsoftu

- Pro čtení zadejte adresu Outlook.com nebo adresu či přihlašovací jméno Microsoft 365. Podpora organizačních účtů čeká na ověření v testovacím tenantu. Po ověření profilu se načte nejvýše 50 nejnovějších zpráv v Doručené poště a sedm místních dní hlavního kalendáře včetně dneška. Test doručení zůstává omezený na primární adresu @outlook.com.
- Seznam lze řadit a filtrovat podle přečtení. Tlačítko hledání ve schránce odešle dotaz na Graph a prohledá odesílatele, předmět a obsah. Další stránka načítá až 50 zpráv. Při 1 000 výsledcích zpřesněte dotaz. Tělo se vyžádá až po otevření zprávy. Otevření ponechá stav přečtení beze změny. Tlačítko Obnovit načte data znovu.
- Kalendář má agendu, týden, denní spirálu a detail události. Spirála používá stejné sedmidenní období. Žádné pozvánky se nepřijímají ani nevytvářejí.
- **Přihlásit a zapamatovat** obnoví přístup při dalším spuštění pod stejným účtem Windows. Okno zavřete křížkem. **Přihlásit jen jednou** neukládá novou relaci.
- Odpojit zapomene místní přihlášení, odstraní data z rozhraní a ukončí relaci klienta. Při dalším spuštění se vybírá účet znovu. Přihlášení v prohlížeči a souhlas udělený v Microsoftu mohou zůstat platné.

[Stav přejímky podle PRD](docs/ACCEPTANCE.md)

## Omezení testovacího sestavení

Používejte pouze testovací schránky s umělými daty. Balíček je nepodepsaný. Lze připojit jeden účet Microsoft a jeden účet Proton Mail. Zprávy a schůzky zůstávají v paměti. Při zapamatování se přihlašovací údaje obou poskytovatelů ukládají odděleně do Správce pověření Windows.

U Microsoftu lze po dalším souhlasu ukládat textové koncepty. Odesílání běžných zpráv je v této verzi dostupné jen přes SMTP služby Bridge. Zatím chybí přidávání příloh, ukládání pošty offline a správa schůzek.

Čtečka převádí HTML v odděleném procesu AppContainer na nativní odstavce, nadpisy a tabulky. Při selhání převodu může u Microsoftu požádat Graph o prostý text. U Protonu oznámí chybu čtení. Úplná detekce skrytého obsahu B12–B15 zatím chybí. Původní styly, přílohy ani vzdálené obrázky se neotevírají. Vstupy z pošty a kalendáře vždy považujte za nedůvěryhodné. Velké či nepodporované odpovědi klient odmítne. Při chybě kalendáře se zobrazí důvod místo prázdného týdne.

## Spuštění

Rozbalte artefakt **petr-mail-win11-x64** z [GitHub Actions](https://github.com/robot1petra/petruv-mail-klient/actions/workflows/windows.yml). Součástí je návod WINDOWS-TEST.md. Je potřeba [Windows App Runtime x64 řady 2](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) alespoň 2.6.4. Na testovacím počítači pro spuštění nepotřebujete Rust.

```powershell
.\petr-mail.exe
.\petr-mail.exe --lang cs
.\petr-mail.exe --lang en
.\petr-mail.exe --self-test
.\petr-mail.exe --fixture 2 --width 465
```

Bez parametru nebo při `--lang auto` se použije čeština, pokud je první jazyk rozhraní Windows čeština. V ostatních případech se použije angličtina. Jazyk zpráv zůstane beze změny. Parametry `--fixture 1` až `--fixture 7` a `--self-test` vylučují síťové přihlášení a nelze je kombinovat.

## Sestavení ze zdrojů

Předpokladem je rustup pro x64 MSVC, sestavovací nástroje Visual Studio pro C++ a Windows SDK. Rust a přímé závislosti mají pevné verze, celý strom je v `Cargo.lock`.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --target x86_64-pc-windows-msvc --release
.\scripts\Test-Mail.ps1 -Exe .\target\x86_64-pc-windows-msvc\release\petr-mail.exe
```

[Design](DESIGN.md) · [PRD](PRD-Posta-a-kalendar-M365.md) · [Požadavky na GUI](PRD-navrh-GUI-Windows.md)
