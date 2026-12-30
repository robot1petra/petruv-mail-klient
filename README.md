# Pošta a kalendář pro Windows 11

Vývojový prototyp pro Windows 11 x64 (AMD64). Rust, Windows Reactor 0.101.0 a WinUI 3. Základem je [návrh Fluent](DESIGN.md), [produktové zadání](PRD-Posta-a-kalendar-M365.md) a [požadavky na GUI](PRD-navrh-GUI-Windows.md).

## Spuštění ukázky

Artefakt **petr-mail-demo-win11-x64** z [GitHub Actions](https://github.com/robot1petra/petruv-mail-klient/actions/workflows/windows.yml) rozbalte do samostatné složky. Prototyp je nepodepsaný a vyžaduje nainstalovaný sdílený [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) pro x64. Použitá verze [Reactoru](https://docs.rs/windows-reactor/0.101.0/windows_reactor/) cílí na 2.6.4. Runtime není přibalený. Na spravovaném počítači dodržujte pravidla organizace pro spouštění aplikací.

Spusťte `petr-mail-demo.exe` nebo zvolte jazyk v PowerShellu.

```powershell
.\petr-mail-demo.exe --lang cs
.\petr-mail-demo.exe --lang en
.\petr-mail-demo.exe --lang=auto
```

Bez parametru rozhoduje první preferovaný jazyk rozhraní Windows. Čeština včetně `cs-CZ` nastaví české rozhraní. Všechny ostatní jazyky i nedostupná předvolba vedou k angličtině. Parametr platí pouze pro jedno spuštění. Zprávy a názvy schůzek se nepřekládají.

## Co lze vyzkoušet

- Pracovní a osobní schránku přepnete vedle titulku. První má 10 000 zpráv a druhá tři. Zpráva se otevře teprve výběrem.
- Vyhledejte `HTML` nebo použijte `--fixture 1` až `--fixture 7`. Návod a očekávané chování najdete v [testech čtečky](docs/TESTING.md).
- Zkuste hledání, řazení, filtr nepřečtených, složky, adresy odesílatelů a motiv. Po zúžení okna na 680 DIP se seznam a otevřená zpráva střídají.
- Otevřete „Porada ve čtvrtek“, odpovězte a přepněte účet. Vraťte se k rozepsané odpovědi. Druhá pracovní zpráva má odlišné Reply-To.
- Tlačítka pro odeslání a hlášení spamu pracují pouze v paměti. Po ukončení zmizí koncepty i ostatní změny. Do ukázky nevkládejte skutečnou poštu ani důvěrné údaje.
- Kalendář ukazuje sedm dní včetně dneška v Agendě nebo týdenní mřížce. Kliknutím otevřete podrobnosti.

## Sestavení ze zdrojů

Předpokladem je rustup pro x64 MSVC, sestavovací nástroje Visual Studio pro C++ a Windows SDK. Rust a přímé závislosti mají pevné verze, celý strom je v `Cargo.lock`. Cílem je výhradně `x86_64-pc-windows-msvc`.

```powershell
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo run --locked --release --features demo --bin petr-mail-demo -- --lang cs
```

Volba `demo` sestaví pouze ukázku. Volba `graph` zpřístupní oddělené knihovní moduly pro budoucí přihlášení a čtení. Testy používají fiktivní data, simulovanou odpověď tokenové služby a lokální loopback. Do rozhraní není připojená žádná živá služba. Podrobnosti jsou v [plánu ověření](docs/TESTING.md) a [poznámkách k budoucímu pilotu](docs/SIGNIN.md).

## Hranice první iterace

Ukázka neumí synchronizovat účty, skutečně odesílat, hlásit spam Microsoftu, číst soubory příloh, přijímat živé HTML, používat šifrovanou offline kopii ani měnit schůzky. Běžná ukázková pošta používá prostý text. Sedm zabudovaných HTML zpráv má nativní čtečku s omezeným formátováním. Příloha je v testovací zprávě pouze popsaná. Režim týdne zatím neobsahuje úpravy, RSVP, Teams ani opakování. Přístupnost, vzhled a chování v reálném okně je nutné ověřit na Windows 11 před přijetím grafické knihovny pro distribuci.
