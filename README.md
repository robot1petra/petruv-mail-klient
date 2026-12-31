# Pošta a kalendář pro Windows 11

Jeden nativní klient pro Windows 11 x64. Používá Rust, Windows Reactor 0.101.0 a WinUI 3. Při běžném spuštění se přihlašuje přes Microsoft. Testy rozhraní a sedm HTML vzorů používají stejný program bez účtu.

[Spuštění a ověření na PC](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/WINDOWS-TEST.md) · [Přihlášení](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/SIGNIN.md) · [Testy čtečky](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/TESTING.md)

## Jednorázový test doručení

Pouze s parametrem `--test-delivery` je k dispozici [živý test odeslání sobě](docs/SIGNIN.md). Vyžaduje samostatný souhlas a po kliknutí na testovací tlačítko odešle dvě pevně dané zprávy a vytvoří jednu událost bez účastníků. Nepoužívá uložené přihlášení. Níže popsaná omezení platí pro běžný režim.

## Hlášení spamu a phishingu

V otevřené zprávě z připojené pošty vyberte **Nahlásit spam nebo phishing**. Zkontrolujte účet, předmět a odesílatele. Volba **Zrušit** nic neodesílá. Volba typu hlášení otevře prohlížeč pro samostatné přihlášení se stejným účtem. Microsoft vyžaduje `User.Read` a `Mail.ReadWrite`. Oprávnění platí pro celou schránku a souhlas u Microsoftu může zůstat platný. Klient token pro zápis neukládá a běžné přihlášení zůstává pouze pro čtení.

Po ověření účtu klient odešle jedno [hlášení Microsoftu](https://learn.microsoft.com/en-us/graph/api/message-reportmessage) bez požadavku na přesun zprávy. Výsledek se zobrazí ve stavovém řádku. Při výpadku spojení může být výsledek neznámý. Klient požadavek automaticky neopakuje. Funkce není dostupná v konceptech, ukázkách ani testu doručení. Automatické testy hlášení pracují pouze s umělými daty bez odeslání.

## Co lze vyzkoušet

- Připojte vyhrazený testovací účet Outlook.com. Po ověření primární adresy se načte nejvýše 50 nejnovějších zpráv v Doručené poště a sedm místních dní hlavního kalendáře včetně dneška.
- Seznam lze řadit a filtrovat podle přečtení. Tlačítko hledání ve schránce odešle dotaz na Graph a prohledá odesílatele, předmět a obsah. Další stránka načítá až 50 zpráv. Při 1 000 výsledcích zpřesněte dotaz. Tělo se vyžádá až po otevření zprávy. Otevření ponechá stav přečtení beze změny. Tlačítko Obnovit načte data znovu.
- Kalendář má agendu, týden, denní spirálu a detail události. Spirála používá stejné sedmidenní období. Žádné pozvánky se nepřijímají ani nevytvářejí.
- **Přihlásit a zapamatovat** obnoví přístup při dalším spuštění pod stejným účtem Windows. Okno zavřete křížkem. **Přihlásit jen jednou** neukládá novou relaci.
- Odpojit zapomene místní přihlášení, odstraní data z rozhraní a ukončí relaci klienta. Při dalším spuštění se vybírá účet znovu. Přihlášení v prohlížeči a souhlas udělený v Microsoftu mohou zůstat platné.

[Stav přejímky podle PRD](docs/ACCEPTANCE.md)

## Omezení testovacího sestavení

Používejte pouze testovací schránku s umělými daty. Balíček je nepodepsaný. Podporuje jednu relaci pro čtení a uchovává zprávy a schůzky pouze v paměti. Při zapamatování ukládá adresu a obnovovací token ve Správci pověření Windows. Kromě samostatného hlášení chybí zápis do pošty, odesílání, práce s přílohami, ukládání offline a správa schůzek. Přepnutí účtu a simulované změny lze zkoušet jen na vzorech.

Čtečka převádí HTML v odděleném procesu AppContainer na nativní odstavce, nadpisy a tabulky. Při selhání převodu žádá Graph o prostý text. Úplná detekce skrytého obsahu B12–B15 zatím chybí. Původní styly, přílohy ani vzdálené obrázky se neotevírají. Vstupy z pošty a kalendáře vždy považujte za nedůvěryhodné. Velké či nepodporované odpovědi klient odmítne. Při chybě kalendáře se zobrazí důvod místo prázdného týdne.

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
