# Ověření lokálního prototypu

Používejte pouze smyšlená data. Ukázka běží bez účtu Microsoft. Sestavení a kontrola binárního formátu v CI nenahrazují vyzkoušení skutečného okna.

## Automatické kontroly

- `cargo fmt --all -- --check`
- `cargo test --locked --all-features` pro přenosnou logiku, včetně lokální simulace OAuth a vstupů Graphu
- `cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets --all-features -- -D warnings` pro rozhraní i knihovní moduly
- Sestavení jen s `--features demo`, kontrola stromu závislostí a záhlaví PE pro x64 GUI ve workflow Windows

## Ruční přejímka na Windows 11 x64

Zaznamenejte commit, build Windows, nainstalovaný Windows App Runtime, měřítko, použitý jazyk a výsledek každého bodu. Políčka nechte prázdná do ověření na počítači s Windows.

- [ ] Spusťte bez parametrů s primárním jazykem cs-CZ, sk-SK a en-US. Zkuste oba parametry a neplatnou volbu. Zkontrolujte menu, upozornění a kalendář.
- [ ] Na 1280 × 800 DIP se otevře Doručená, žádná zpráva není vybraná. Přejděte na druhou zprávu jen klávesnicí. Zaměření nesmí zprávu otevřít.
- [ ] V seznamu 10 000 zpráv vyzkoušejte posun a řazení. Ve správci úloh sledujte spotřebu paměti. V nástrojích pro přístupnost ověřte, že se nevytvořilo 10 000 řádků najednou.
- [ ] Otevřete první zprávu. Zkopírujte dva odstavce s diakritikou. Odpovězte přes Ctrl+R a zkontrolujte fokus editoru.
- [ ] Přepněte schránku během psaní. Otevřete první soukromou zprávu a vraťte se zpět. Zkontrolujte odesílatele, příjemce i rozepsaný text. Zkuste simulované odeslání a složku Odeslaná.
- [ ] Ověřte upozornění na jinou adresu u „Ověření čísla účtu“. Po novém startu nahlaste tuto zprávu přímo z řádku, nejdříve zrušte dialog, potom potvrďte. Ověřte složku Nevyžádaná a zachovaný stav nepřečtení.
- [ ] Klikněte na Kalendář. Zkontrolujte Agendu, překryv dvou schůzek v týdnu a celodenní událost. Přejděte na podrobnosti klávesnicí.
- [ ] Zopakujte při 1024, 800, 720, 680 a 465 DIP, změňte motiv i měřítko na 200 %. Zkontrolujte čitelnost adres, viditelnost fokusu, návrat z detailu a přístupnost pomocí Předčítání.
- [ ] Sledujte procesy, moduly, DNS a síťové události při čtení, hledání, hlášení a simulaci odeslání. Ověřte absenci webového vykreslování a provozu vyvolaného obsahem.
- [ ] Ukončete klienta a spusťte znovu. Zůstávají pouze původní testovací data.
