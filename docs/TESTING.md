# Ověření na místních vzorech

## Proton Mail Bridge · #97

V průvodci simulátoru jsou dvě další vlastní adresy. Ověřte předvýběr jediného odpovídajícího aliasu, ruční změnu pole Od a uchování po návratu z účtu Microsoft. S přepínačem `-CheckA0` simulátor přidá do kopie druhý alias. Dokud uživatel nevybere odesílatele, musí zůstat tlačítko Odeslat vypnuté. Skript zahodí pouze svůj syntetický koncept. Integrační simulátor zkontroluje shodu hlavičky From a příkazu MAIL FROM u aliasu i hlavní adresy a odmítnutí cizí adresy klientem ještě před připojením. Na skutečném Bridge zvlášť ověřte oprávnění pro odesílání z každé vlastní adresy, nejednoznačnou odpověď, režim oddělených adres a uložení po restartu.

Ověřte v obou jazycích značku přílohy v seznamu, jméno, samostatnou příponu a délku v detailu. Simulátor pro test `local_tls_bridge` nabízí multipart/mixed obsahující multipart/alternative a 24 000 000 B zakódovaného PDF. Povolí pouze dotaz na hlavičky a BODYSTRUCTURE, následně BODY.PEEK[1.2] na HTML. Data PDF simulátor neposkytuje. Celá zpráva, příloha i souběžné stažení obou alternativ jsou chybou testu. Při stránkování se samostatná HTML část vyžádá jako BODY.PEEK[1]. Ověřte na skutečném Bridge také textové soubory se stejným typem jako tělo, vložené obrázky, přílohy s českými jmény a zprávu bez textové části. Velikost kódované části uvádějte jako přenosovou, nikoli jako délku dekódovaného souboru.

Pro společný test A0 a Bridge přidejte k `Test-BridgeUI.ps1 -Live` přepínače `-CheckA0 -Archives .\.build\minilm-offline -Models .\.build\ph-models`. Použijte stejná omezení testovacího účtu jako u přepínání níže. Spusťte v češtině i angličtině. Simulátor přidává skrytý odstavec, bílý text na bílém pozadí a citaci. Testovací režim lokálního modelu povolí pouze jediný požadavek s předem známým umělým předmětem a viditelnou větou. Jiný vstup odmítne ještě před předáním modelu. Po uzavření aplikace musí skončit i přednačtený proces a správce A0 s kódem nula. Stejnou kontrolu ukončení provádí samostatný `Test-A0.ps1`.

Automatizované přepnutí spouštějte jen s již zapamatovaným testovacím účtem Microsoft a bez uloženého Protonu. Ve Windows PowerShellu 5.1 použijte `scripts\Test-BridgeUI.ps1 -Exe .\petr-mail.exe -Lang cs -Live` a zopakujte s `-Lang en`. Skript obnoví relaci Microsoftu, vyzkouší chybné nastavení, připojí simulovaný Bridge, otevře syntetickou zprávu a ověří návrat k odpovědi po přepnutí účtu. Nic neodesílá. Vyžaduje PowerShell 7 pro místní simulátor. Při prvním otevření simulátor změní UIDVALIDITY a přidělí stejné UID jiné zprávě. Zkontrolujte, že čtečka zahodí původní výběr, obnoví seznam a otevře novou zprávu teprve na další kliknutí.

Po chybě průvodce musí zůstat vyplněné jméno, porty, režimy TLS a cesta k certifikátu. Heslo se vymaže. Pro ruční test použijte samostatný profil Windows a zapamatovaný zkušební účet Bridge. Změňte porty Bridge a znovu spusťte klienta. Při chybě obnovy otevřete Proton Mail, opravte porty a ponechte heslo i cestu k certifikátu prázdné. Ověřte zachování identity, kontrolu obou služeb a obnovu po restartu. Při změně certifikátu zadejte nový export a nové heslo z Bridge společně. Vyzkoušejte i neplatný port, neúplnou dvojici a chybný certifikát. Původní připojení musí zůstat uložené až do úspěšného ověření. Do protokolu neuvádějte údaje účtu.

- Na Windows s PowerShellem 7 spusťte `cargo test --locked --test bridge`. Simulátor na 127.0.0.1 používá náhodné porty a dočasný certifikát v paměti. Ověřte STARTTLS, implicitní TLS, čtení bez změny příznaků, SMTP, odmítnutí hesla a výměnu certifikátu. Simulátor zprávy nedoručuje. Test `scoped_paging_and_generation_reset` načítá 51 hlaviček ve dvou stránkách. Prověří izolaci dvou relací se stejnou adresou, změnu hledaného výrazu, obrácené pořadí vrácených řádků a změnu UIDVALIDITY při otevření těla i při stránkování.
- V češtině i angličtině ověřte jednorázovou a uloženou relaci na testovacím Bridge. Po restartu zkontrolujte samostatné obnovení účtů. Vyzkoušejte změnu portu, restart Bridge a chybný certifikát. Ověřte, že odpojení Protonu neodhlásí Microsoft a jeho kalendář.
- V obou režimech adres a s vlastní doménou zkontrolujte stránku 51 zpráv, vlastní složky, nezměněný příznak přečtení, práci s HTML i prostým textem, rychlé přepnutí účtu a oddělené výsledky hledání. Ověřte, zda se správně zachová odesílatel a citace při odpovědi. Odeslání ověřujte pouze do výslovně povolené testovací schránky. Zkontrolujte právě jednu kopii v odeslané poště. Nezaznamenávejte obsah, adresy ani přihlašovací údaje.

## Výběr a citace po rozboru skrytého textu (část T24)

Spusťte ve Windows PowerShellu 5.1 `scripts\Test-Mail.ps1 -Exe .\dist\petr-mail.exe -Lang cs` a zopakujte s `-Lang en`. Bez `-Live` test porovná obsah pole pro kopírování před prvním otevřením rozboru a po jeho zavření. Čte i pole mimo viditelnou část dokumentu. U vzoru 5 musí rozbor obsahovat bílý text a skrytý odkaz. Výběr má zachovat viditelné potomky skrytých prvků a popisek odkazu, vynechat skryté úseky a cílové adresy.

V každém ze tří nových oken test po rozboru otevře odpověď, odpověď všem nebo přeposlání. V místním konceptu oddělí první řádek s autorem a předmětem a porovná zbytek s výběrem po přidání předpony `> ` na každý řádek a sjednocení konců řádků. Test nic neodešle. Místní běh nepoužívá schránku Windows. Formáty ve schránce, data k odeslání a změny konceptu na serveru vyžadují samostatné ověření.

## Klávesnice v seznamu · issue #55

V odemčené interaktivní relaci bez jiných běžících testů spusťte ve Windows PowerShellu 5.1 x64 `scripts\Test-ListKeys.ps1 -Exe .\dist\petr-mail.exe -Lang cs` a potom stejný příkaz s `-Lang en`. Skript otevře vlastní okno `--fixture 1` s umělými daty. Během měření nechte toto okno v popředí. Před každou klávesou kontroluje okno, PID a zaměřený prvek. Při ztrátě zaměření test zastaví. Skript se nepřipojuje k živému účtu a nezapisuje do schránky Windows.

| Oblast | Kontrola |
|---|---|
| Doručená | Tab z řazení, první řádek, dvanáct kroků dolů a zpět přes okraj bez otevření zprávy. Dvě archivace přes Backspace a přesun přes Delete do koše, zaměření na následníkovi. |
| Archiv | Tab, šipky, poslední řádek, Backspace beze změny. Delete posledního řádku vrátí zaměření na předchozí. Po přesunu poslední zbývající zprávy je složka prázdná. |
| Odstraněná | Tab a šipky mezi třemi přesunutými řádky. Delete ani Backspace zprávy trvale nemažou. |
| Hledání | V poli změnit XHTMLY na HTML pomocí Delete a Backspace. Ověřit šipky mezi prvními dvěma výsledky. |
| Připojený účet | Pouze ruční kontrola čtení. Tab z řazení a šipkami na druhou zprávu a zpět. Zkontrolovat zaměření, stav přečtení, neotevřený detail a stejné položky po obnovení. Přesuny zkoušet výhradně v simulaci. |

Jednotkové testy `focused_moves_preserve_identity_and_follow_display_order` a `shortcuts_skip_hidden_rows_and_ignore_stale_or_read_only_targets` v mailbox.rs kontrolují identitu zprávy, pořadí při filtrování, oddělení otevřené a zaměřené zprávy a odmítnutí změn při neaktuálním seznamu nebo v režimu čtení. Fyzické zaměření a viditelnost řádku ověřuje až test GUI.

## Přepínání zpráv a stabilita čtečky

Ve Windows PowerShellu 5.1 x64 na odemčené ploše spusťte `scripts\Measure-Reading.ps1 -Exe .\dist\petr-mail.exe -OutputPath .\reading.json`. Vyberte nový název výstupu. Skript spouští vlastní okno 1280 DIP s místními HTML vzory 1 a 2. Během měření nehýbejte oknem ani ukazatelem nad klientem. Účet, schránku Windows ani záznam celé plochy nepoužívá. Okno po skončení zavře.

Po čtyřech zahřívacích přepnutích porovná dva referenční obrazy. Na místech, kde se liší, měří shodu s očekávaným výběrem řádku, nadpisem a spodní částí čtečky. Zvlášť sleduje stabilní hrany v seznamu a jeho liště. Do JSON zapisuje časy, procenta shody a parametry prostředí bez obrazových dat. Výchozí režim vzorkuje čtečku souběžně s UI Automation Invoke. Volba `-Keyboard` místo toho měří od stisku Enter na předem zaměřeném řádku. Příprava zaměření není součástí času. Před stiskem se ověřuje proces, aktivní okno a identifikátor řádku. Rychlá dávka na konci používá v obou režimech Invoke. Výsledky porovnávejte vždy ve stejném režimu. První reakce znamená alespoň 90 % shody u některého z obou pruhů výběru nebo nadpisu. Připravený obsah vyžaduje alespoň 95 % ve všech čtyřech měněných oblastech a ověření předmětu přes UI Automation. Po dalších 21 rychlých přepnutích se kontroluje výsledná zpráva. Test nezjišťuje doručení každého mezilehlého vstupu v této dávce.

Vyhodnocuje se konec měření vzorku přes PrintWindow včetně jeho režie. Tu uvádí samostatně 20 kontrolních měření. P95 je hodnota na pořadí zaokrouhleném nahoru. Limity 100 a 250 ms z [issue #53](https://github.com/robot1petra/petruv-mail-klient/issues/53) jsou orientační. Pro verdikt od fyzického vstupu k prezentaci na displeji je potřeba samostatně synchronizovat vstup s prezentovanými snímky. Vzorkování může přeskočit krátké bliknutí. Časy rolování se tímto skriptem neměří.

## OneDrive · Kontrola obrysů při posunu

Volitelný příkaz `Test-Mail.ps1 -Live -ProcessId 1234 -MeasureOutlines` zahrnuje kontroly `-MeasureNewsletter`. Použijte PID přihlášeného klienta v interaktivní relaci, referenční výřez 702,4 DIP a původní rozestupy obrázků. Při posunu v krocích po 5 % test vyhodnotí plně viditelná hlavní tlačítka. Každé ze šesti musí být zkontrolované alespoň ve dvou různých polohách.

Pouze při tomto přepínači se klientská plocha ověřeného okna na okamžik vykreslí přes PrintWindow do paměti. Test nečte plochu Windows, nepoužívá schránku a obrázky neukládá. Vypisuje pořadí odstavce, krok posunu a procenta pokrytí v pořadí horní, pravá, dolní a levá hrana. Vzorek vynechává šest pixelů u zaoblených rohů. Na každé hraně musí alespoň 95 % vzorků vykázat rozdíl nejméně 40 v některém kanálu RGB proti vnitřní i vnější ploše. Kontrolní vzorek ověřuje i odmítnutí přerušené čáry a jednolité výplně.

Kontrola se týká ustáleného vykreslení po posunu. Neposuzuje plynulost samotného rolování ani barevnou shodu s Outlookem.

## P01 · Rozpracovaný dotaz a výsledky ze serveru

Při hledání v připojené poště ověřte, že se nad výsledky zobrazuje rozsah celé schránky a naposledy použitý dotaz. Po změně textu musí zůstat původní výsledky označené původním dotazem. Novější rozepsaný text se při dokončení předchozího hledání ani při obnovení výsledků nesmí přepsat. Pokud se dotaz liší, načítání další stránky starých výsledků není dostupné. Křížek vedle souhrnu vrátí původní složku. Na úzké ploše se nejprve vraťte ze zprávy na seznam.

Živá kontrola s -DeliveryTag použije značku dříve doručeného HTML. Po úspěchu vyzkouší dotaz s nepodporovanými uvozovkami, zkontroluje zachování výsledků, hledá náhodnou testovací značku bez shody a zruší hledání. Chybný dotaz nesmí stavem napodobit prázdný výsledek. Testy Rustu simulují také chybu sítě a další psaní během čekání na odpověď. Výpadek sítě se na živém účtu nevyvolává.

## P01 · Všechny složky

V připojené poště použijte **Všechny složky** pod šesti zkratkami. Při šířce pod 780 DIP je stejná volba v nabídce **Složky**. Seznam obsahuje viditelné složky vrácené Microsoft Graphem, včetně výchozích. Výběr názvu otevře zprávy. Tlačítko **Podsložky** otevře další úroveň. Dalších 50 složek se načte na vyžádání. Šipka vrátí předchozí stránku nebo úroveň, křížek zavře výběr. Hledání zůstává pro celý účet.

V místním režimu Test-Mail.ps1 prochází ukázkovou složku Studio, vrátí se a otevře podsložku 2026. Ověří prázdný seznam, obnovení složky a návrat do Doručené. V režimu -Live s -DeliveryTag v širokém okně skript načte první stránku skutečných složek a otevře první složku podle jejího ID. Obnoví seznam a přejde do Doručené. Názvy složek ani jejich ID nevypisuje. Tato zkouška nic nepřesouvá a nezaručuje přítomnost vlastní podsložky ani druhé stránky v testované schránce.

## Místní běh CI na Windows 11 x64

Nad důvěryhodnou místní kopií repozitáře spusťte v PowerShellu 7.2+
z kořene projektu následující příkaz. Cílová složka musí být nová.

```powershell
pwsh -NoProfile -File .\scripts\Run-WindowsLocal.ps1 -OutputDir ..\ci-001
```

Skript předpokládá Windows App Runtime 2 x64 od 2.6.4.0, verzi Rustu
z rust-toolchain.toml, rustfmt, Clippy, MSVC x64 a Windows SDK.
Ověří formátování bez změn zdrojů, spustí Clippy a testy, sestaví EXE,
ověří formát AMD64 GUI a připraví nepodepsaný balíček v dist.
Následuje Test-Mail.ps1 v obou jazycích a 96 kombinací HTML při dvou
šířkách. Používají se pouze syntetické zprávy. Skript se k Outlooku
nepřipojuje, nepoužívá systémovou schránku a nepřijímá vzdálené úlohy.

Na stroji s připravenou přenosnou sadou GNU je dostupný také režim
bez stahování závislostí. Hodí se pro místní kontrolu před odesláním
změn. Sestavení GNU a MSVC mají různé binární soubory i kontrolní součty.

```powershell
pwsh -NoProfile -File .\scripts\Run-WindowsLocal.ps1 -OutputDir ..\ci-002 -PortableTools ..\.build -ContentOnly
```

V adresáři předaném přes -PortableTools se očekává GNU Rust v gnu,
rustfmt a cargo-fmt v bin, MinGW v msys\mingw64, jedna instalace
llvm-mingw-* s bin\llvm-dlltool.exe a připravená cache Cargo v cargo.
Použije se podadresář target a pro testy knihovny i EXE linker rust-lld.
Sadu nástrojů připravte mimo nedůvěryhodný zdrojový strom.

Výsledek a poslední fázi uvádí result.json. Při chybě skript skončí
s nenulovým kódem. Nikdy nezaměňujte existenci dist za dokončení testů.
Režim -ContentOnly je určen pro kontroly UI Automation bez snímků.
Stav passed-content-only nepokrývá vizuální část T20. Pro snímky
spusťte test znovu na odemčené ploše bez tohoto přepínače. I po úspěšném
místním běhu zbývá kontrola schránky na izolovaném stroji a ruční přejímka.
Místní výsledek nemění stav kontrol GitHub Actions.

Pro tento postup používejte jen smyšlená data. Pokyny pro [ověření s přihlášením](WINDOWS-TEST.md) jsou samostatně.

## Automatické kontroly

- `cargo fmt --all -- --check`
- `cargo test --locked --all-features` pro přenosnou logiku, včetně lokální simulace OAuth a vstupů Graphu
- `cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets --all-features -- -D warnings` pro rozhraní i knihovní moduly
- Jediné sestavení `petr-mail.exe`, kontrola záhlaví PE pro x64 GUI, `Test-Mail.ps1` pro oba jazyky a snímky všech HTML vzorů ve dvou šířkách.

## Ruční přejímka na Windows 11 x64

Spusťte `petr-mail.exe --fixture 1`, vraťte se ze zprávy do seznamu a pracujte jen s těmito vzory. Zaznamenejte commit, build Windows, nainstalovaný Windows App Runtime, měřítko, použitý jazyk a výsledek každého bodu. Políčka nechte prázdná do ověření na počítači s Windows.

- [ ] Spusťte bez parametru jazyka s primárním jazykem cs-CZ, sk-SK a en-US. Zkuste oba parametry a neplatnou volbu. Zkontrolujte menu, upozornění a kalendář.
- [ ] Na 1280 × 800 DIP po zavření vzoru zůstane Doručená bez aktivní zprávy. Přejděte na druhou zprávu jen klávesnicí. Zaměření nesmí zprávu otevřít.
- [ ] V seznamu 10 000 zpráv vyzkoušejte posun a řazení. Ve správci úloh sledujte spotřebu paměti. V nástrojích pro přístupnost ověřte, že se nevytvořilo 10 000 řádků najednou.
- [ ] Otevřete první zprávu. Zkopírujte dva odstavce s diakritikou. Odpovězte přes Ctrl+R a zkontrolujte fokus editoru.
- [ ] Přepněte schránku během psaní. Otevřete první soukromou zprávu a vraťte se zpět. Zkontrolujte odesílatele, příjemce i rozepsaný text. Zkuste simulované odeslání a složku Odeslaná.
- [ ] Ověřte upozornění na jinou adresu u „Ověření čísla účtu“. Po novém startu nahlaste tuto zprávu přímo z řádku, nejdříve zrušte dialog, potom potvrďte. Ověřte složku Nevyžádaná a zachovaný stav nepřečtení.
- [ ] Klikněte na Kalendář. Zkontrolujte Agendu, překryv dvou schůzek v týdnu a celodenní událost. Přejděte na podrobnosti klávesnicí.
- [ ] Zopakujte při 1024, 800, 720, 680 a 465 DIP, změňte motiv i měřítko na 200 %. Zkontrolujte čitelnost adres, viditelnost fokusu, návrat z detailu a přístupnost pomocí Předčítání.
- [ ] Sledujte procesy, moduly, DNS a síťové události při čtení, hledání, hlášení a simulaci odeslání. Ověřte absenci webového vykreslování a provozu vyvolaného obsahem.
- [ ] Ukončete klienta a spusťte znovu. Zůstávají pouze původní testovací data.

## Regrese HTML čtečky

Dvanáct souborů v `fixtures/html` a `fixtures/safety` se kompiluje do pracovní schránky na pozice 4–15. Vyhledáním `HTML` je najdete pohromadě. Přímé otevření ukázkové faktury v užším okně zajistí `petr-mail.exe --lang cs --fixture 2 --width 465`. Parametr přijímá jen čísla 1–12. Nepřijímá soubor nebo URL. Prototyp používá vlastní převod do nativních prvků jen pro tyto vzorky. Nezpracovávat takto cizí HTML bez izolace dle B06.

| Číslo | Vzor | Co zkontrolovat ve snímcích |
| --- | --- | --- |
| 1 | Newsletter | Vnořené tabulky pro rozvržení se čtou po řádcích. Oba časy, názvy obrázků a odhlášení zůstávají. Ukázkové CID je nativní značka Lípa na vyžádání. |
| 2 | Faktura | Sedm řádků, čtyři sloupce, společné nadpisy a částka 2 420,00 Kč. Nezlomitelná mezera musí zůstat i mezi dvěma samostatně zvýrazněnými částmi čísla. Při šířkách okna 465 a 1024 musí zůstat celá částka včetně měny, oba krátké popisky a ostatní ceny na jednom řádku v každé buňce. Pravé okraje cen za kus a zvlášť všech pěti celkových částek kontroluje UI Automation s tolerancí 2 DIP. Je-li místa ještě méně, posouvá se vodorovně pouze tabulka. |
| 3 | Vlákno z Wordu | V citaci jsou na samostatných řádcích časy 09:00 a 10:30. Druhý řádek začíná dvěma mezerami, po každém čase jsou dvě mezery a slovo Tisk je tučné. Dvě úrovně citací, zvýraznění, adresa Evy a poslední podpis. Před poděkováním je jeden prázdný řádek z odstavce s nezlomitelnou mezerou. Ověřit i při výběru napříč odstavci. Podtržení se zatím převádí na běžný text. |
| 4 | Pozvánka | Čas, místo, organizátorka, číslovaný seznam, Teams a ICS včetně cílů. Odkazy jsou neaktivní. |
| 5 | Aktivní a skrytý obsah | Mezi START-CHECK a END-CHECK je 17 skrytých úseků. VISIBLE-INK a VISIBLE-LAYER musí zůstat čitelné v těle i v citaci, přestože okolní text splývá s pozadím nebo je průhledný. Zahrnují bílou zapsanou procenty RGB na bílém pozadí, shodnou barvu s pozadím rodiče přes průhlednou vrstvu a průhledné písmo s nulovým alfa kanálem. Ve čtečce nesmí být jejich značky. Panel po rozbalení musí obsahovat každou právě jednou s důvodem. Varování u obrázku, SVG, rámce, videa a formuláře. Text formuláře je neaktivní. Zobrazený text odkazu a cíl se liší. Žádné původní skripty, žádné načítání. |
| 6 | Poškozené HTML | České, polské, ukrajinské, japonské a arabské znaky, číslování od tří, tabulka a konec zprávy. Rodinné emoji a perské slovo rozdělené formátováním bez varování. Přesně tři nálezy pro skrytý znak v adrese, změnu směru v ukázkovém názvu souboru a skryté značky Unicode. Navíc se samostatně kontroluje příloha ze syntetické odpovědi Graphu. Musí mít označený U+202E, příponu .exe, velikost 1536 B a současně varování před názvem i typem. Žádný soubor se nevytváří. |
| 7 | Tmavá šablona | Čitelný kontrast se systémovými barvami a zalomení dlouhé adresy. Ověřit i po přepnutí motivu. |
| 8 | Galerie na cestách | Oba tarify, roční i měsíční ceny, různě dlouhé popisy blokovaných obrázků a patička. Při šířce 465 DIP tarify pod sebou. |
| 9 | Oznámení | Viditelný cíl odkazu, upozornění na jiného hostitele v popisku i upozornění na neaktivní formulář a tlačítko. |
| 10 | Okraj tabulky | Čítárna a hodnota 7 v poslední buňce. |
| 11 | Rozměry | Obě pololetí a konec zprávy. |
| 12 | Pouze obrázky | Viditelné upozornění na možný chybějící text a čtyři popisy obrázků bez načítání z webu. Ostatní vzorky nesmějí mít toto upozornění. |

Volba `-AllVariants` spouští češtinu i angličtinu v obou motivech. V CI jde o 96 kombinací včetně dvou šířek. Každý případ ověřuje jazyk hlavičky a jas těla (`bodyLuma`). U galerie se kontroluje i poloha nadpisů (`planXs`). Ve širokém okně měříme také svislý rozdíl horních okrajů dvojic cenových odstavců, hlavních akcí a měsíčních odkazů (`rowOffsets`). Povolená odchylka je 2 DIP i při zalomení jednoho nadpisu. V obou šířkách se porovnávají také levé okraje nadpisu sekce a tří řádků zápatí (`footerXs`). Motiv v režimu `--fixture` je ve výchozím stavu světlý. Běžný účet dál sleduje systém.

Virtuální plocha hostovaného runneru omezila původní pokus o 1280 DIP na 1028 DIP. V CI proto kontrolujeme dvě výslovné šířky 1024 a 465 DIP. Měření skutečné plochy zůstává zapnuté. Na samostatném Windows 11 je výchozí sada 1280 a 465 DIP.

Na interaktivní stanici s Windows 11 spusťte v 64bitovém Windows PowerShellu 5.1 z kořene repozitáře následující příkazy. Vyžadují prázdnou cílovou složku pro každou sadu.

```powershell
cargo build --locked --target x86_64-pc-windows-msvc --release
.\scripts\Capture-Html.ps1 -Lang cs -FullScroll -OutputDir .\captures\cs
.\scripts\Capture-Html.ps1 -Lang en -FullScroll -OutputDir .\captures\en
```

Skript ověřuje okno, přítomnost čtečky přes UI Automation, neprázdnost obrazové plochy, rozměry a postup svislého posunu. V GitHub Actions se do artefaktu `native-html-captures` ukládají PNG a `report.json`. Úspěšné pořízení snímku samo o sobě nepotvrzuje přijatelný vzhled. Porovnejte čitelnost a úplnost s tabulkou. Každý zcela chybějící viditelný prvek předložte k rozhodnutí s číslem vzorku, snímkem, důvodem a možnostmi bezpečné náhrady. Bez rozhodnutí se nesmí schválit změna referenčního výsledku.

Při úplném posunu se navíc vyžaduje viditelnost konkrétních částí zprávy z `scripts/html-checkpoints.json`. Kontrolují se odstavce v nativní čtečce, nikoli výskyt slov v předmětu či v seznamu. Report obsahuje pole `observed` a `missing`. Bez výběru motivu sedmý vzor spouští skript s volbou `--dark`. Formulář, rámeček a video z pátého vzoru musejí zachovat popisek, textovou alternativu a vysvětlení blokování podle B01. Nahrazení zaškrtnutím testu bez kontroly obsahu není přijatelné.

### Metadata příloh

V živém režimu otevřete zprávu označenou sponkou. Čtečka samostatně žádá pouze jméno, velikost a příznak vložené přílohy. Zkontrolujte přepnutí na jinou zprávu před dokončením dotazu, návrat, opakované načtení a odpojení. Při chybě nebo další stránce se musí ukázat upozornění. Bez sponky se seznam nenačítá, takže samotné vložené obrázky nemusí být uvedeny. Kontrola přípony nezjišťuje skutečný formát souboru. Ukládání a kontrola pomocí Windows Attachment Services zůstávají otevřené.

Volba `Test-Mail.ps1 -Live -ProcessId 1234 -CheckAttachmentList` otevře první zprávu se sponkou mezi prvními 50 načtenými řádky Doručené pošty. Do protokolu nevypisuje názvy ani adresy. Pokud žádnou takovou zprávu nenajde, vrátí u této kontroly SKIP. Místní test pro oba jazyky používá vzorový PDF záznam bez dat souboru.

### Neověřený prostý text

Místní Test-Mail.ps1 otevře po zprávě HTML druhou zprávu se simulovaným výsledkem převodu do textu. V obou jazycích kontroluje viditelné upozornění na neúplnou kontrolu a kód U+200B. Po změně zprávy nesmí zůstat původní příloha, zjištění, dokument ani pole pro výběr. Při návratu k ověřenému HTML musí upozornění zmizet. Test v Rustu kontroluje, že se neověřený text nepřebírá do místního indexu, náhledu ani automatické citace.

### Živá kontrola rozložení newsletteru

Pro samostatnou kontrolu přizpůsobení oknu použijte `Test-Mail.ps1 -Live -ProcessId 1234 -NewsletterFitOnly`. Ponechte přihlášený klient v doručené poště. Tento přepínač se nekombinuje s ostatními scénáři. V seznamu načítá řádky posouváním, ověří variantu referenční zprávy z 15. listopadu podle jejího obsahu a při záměně v jednookenním režimu se vrátí na seznam. Ve zprávě zkontroluje rozměry dostupné přes UI Automation a obnoví výchozí pozici posuvníku těla. Nepouští prohlížeč, nemění přihlášení ani neodesílá zprávy.

Opakujte s volbou aplikace `--width` pro 360, 465, 780, 1024 a 1280 DIP. Kontroluje se všech 28 odstavců a 10 tlačítek ve vodorovných mezích čtečky, absence vodorovného posouvání celé zprávy, hierarchie písma a poloha nabídek. Při šířce samotné čtečky do 470 DIP musí být nabídky pod sebou, od 530 DIP vedle sebe. Mezi těmito hodnotami je dovoleno obojí. Měření obdélníků prvků nedokládá vykreslení každého znaku ani kontrast a nenahrazuje snímky T20.

Volba `Test-Mail.ps1 -Live -ProcessId 1234 -CheckNewsletterRows` vyžaduje široké okno (1280 DIP) a referenční zprávu z 15. listopadu s oddílem o mobilní aplikaci. Skript prochází čtečku posuvníkem, zkontroluje 28 odstavců a pořadí identifikačních textů. Ze souřadnic řádků kontroluje vystředění úvodu a nadpisů (nejvýše 1 % šířky čtečky, minimální tolerance 5 px), levý okraj sekcí a zápatí (3 px), odsazení akcí, hierarchii písma a pozice obou nabídek. Po každé fázi vrátí posuvník do původní polohy. Do protokolu nevypisuje tělo zprávy. Měření nepokrývá barevnost, obrysy, podtržení ani celkovou vizuální podobnost.

### B03 – zobrazení hostitelů

Vzorek 9 obsahuje rozdílný popisek a cíl, zavádějící subdomény a mezinárodní název. Capture-Html.ps1 kontroluje v panelu za tělem oba zápisy mezinárodního jména a přes TextPattern měří, že example.org je tučnější než microsoft v předchozí části názvu. Testy html::domains pokrývají také veřejné a privátní přípony, IP adresy, odkaz v tabulce a skrytý odkaz. Seznam hostitelů zachovává pořadí prvního výskytu. Je společný pro celou zprávu. Přípony se vyhodnocují místně pomocí verze psl připnuté v Cargo.lock. Seznam vyžaduje průběžnou aktualizaci.

### Kontrola odkazů ve zprávě

Po ověření dat převodníku nese každý platný odkaz HTTPS samostatný viditelný popisek a adresu. Přehled pod tělem seskupuje položky podle hostitele. Nad třemi položkami je seznam rozbalovací. Kontrola ukáže normalizovanou adresu včetně cesty a parametrů. Stejná adresa se po dalším výslovném potvrzení předává výchozímu prohlížeči. Přepis Safe Links se nerozbaluje. Pokud celý popisek představuje adresu HTTP nebo HTTPS, klient porovná normalizované hostitele včetně subdomén. Rozdíl ukáže v seznamu cílů i při kontrole před otevřením. Může vzniknout i u přepsané adresy Safe Links. Stejná doména sama o sobě nezaručuje bezpečnost. Test-Mail.ps1 zkouší obě cesty do kontroly odkazu, návrat i běžný popisek bez upozornění. Údaje z kontroly se nepřidávají do prostého textu ani citace.

Test-Mail.ps1 v obou jazycích otevře a zruší dvě kontroly na místních datech. Ověří přesný popisek, doménu a adresu, nepřítomnost skrytého cíle i absenci potvrzovacího tlačítka. Simulace a ukázky nikdy nespouštějí prohlížeč. V živé schránce je k předání potřeba aktuální zpráva, stejná adresa, aktivní účet a jednorázové potvrzení. Do protokolů nevypisujte cílové adresy. Ověření předání výchozímu prohlížeči vyžaduje samostatný test s kontrolovaným cílem. Tato změna nepřidává akce pro pozvánky v kalendáři.

### Svislé mezery newsletteru

U rozpoznané poznámky za dvěma nabídkami čtečka sdružuje sousední řádky drobného písma. Mezi řádky nesmí ležet jiný viditelný prvek. Capture-Html.ps1 kontroluje na vzorku 8 mezeru mezi jejich rámečky a ve širokém okně i vzdálenost horních hran roční a měsíční volby. Test-Mail.ps1 -Live -CheckNewsletterRows ověří v referenční zprávě po přesunu na konec současnou viditelnost a mezeru obou posledních řádků. V protokolu jsou pouze rozměry. Čitelnost má přednost před přesnou velikostí písma v tiskové předloze.

### B02 – místo pro blokované ilustrace

U velkých externích obrázků se v těle zobrazí nativní zástupná plocha s vysvětlením a alternativním textem. Adresa obrázku není součástí tohoto prvku. Bez stahování se použijí číselné rozměry z atributů nebo jednoduché pixelové údaje z HTML. U šířky alespoň 480 bez známé výšky se výška odhadne na polovinu šířky. Převodník neaplikuje styly zprávy. Ověřený dokument dovolí nejvýše pět velkých ploch na nejvyšší úrovni. Výška odvozená z rozměrů je nejvýše 320 DIP. Dlouhý popisek se smí zalomit. V tabulkách, u malých obrázků a při nepodporovaných rozměrech zůstávají kompaktní popisky.

Tlačítko nad zprávou přepíná velikost zástupných ploch pro dané spuštění aplikace. Neuděluje povolení stahovat obsah. Capture-Html.ps1 u vzorku 12 ověřuje dvě přepnutí, polohu popisku, zachování varování i dostupnost všech alternativních textů při posouvání. Kontrola nepokrývá síťový provoz ani načtení vložených obrázků CID z Graphu.

### B02 a B06 – vložené přílohy CID

V připojené schránce spouští čtení obrázků až tlačítko nad tělem zprávy. Každý požadavek je vázán na účet, aktuální zprávu a generaci načtení. Po změně detailu se obrázky zahodí. Neúplný seznam příloh, duplicita Content-ID, chybějící shoda, nepodporovaný typ, změna metadat či selhání převodu zastaví celou dávku. Obsah se vyžaduje jen z pevného koncového bodu Microsoft Graph. HTML ani MIME neudávají cílovou adresu.

Převod JPEG a PNG běží ve stejném omezeném procesu jako HTML s limitem 2 s a 128 MiB. Vstup má nejvýše 5 MiB. Povolený rozměr je nejvýše 16 384 na osu a 12 milionů pixelů celkem. Čtečka předává nejvýše deset výskytů identifikátorů před odstraněním duplicit a povolí 64 MiB pro dekódované snímky při čtyřech bajtech na pixel. Nejde o limit celkové paměti okna. Rodič znovu ověří délku, rozměry a počet kanálů, poté z pixelů vytvoří PNG bez původních metadat. Nepodporují se animované PNG.

Sonda `--probe-reader` spouští skutečný izolovaný převod vygenerovaného PNG
144 × 48 a testovacího JPEG 4 × 3. Kontroluje rozměry a počet započítaných
bajtů. PNG vydávané za JPEG a obrázek s rozpočtem o jeden bajt nižším,
než vyžaduje, musí výslovně odmítnout dekodér. Selhání spuštění nebo
vypršení času je chyba testu. Následují tři kontroly převodu HTML.
Test-Mail.ps1 v obou jazycích ověřuje vyžádání, událost otevření obrázku, rozměry a zrušení volby po změně zprávy. Lokální režim nepoužívá Microsoft Graph. Pro integrační kontrolu je potřeba zpráva s jednoznačnou vloženou přílohou. Samostatně měřit síťový provoz podle T05.

Nula znamená úspěch. Test-Mail.ps1 rozepíše číselnou chybu bez obsahu
zprávy či systémových cest. Stovky označují vzorek (0 HTML, 1 PNG, 2 JPEG,
3 nesoulad formátu, 4 nedostatek bajtů). Poslední dvě číslice určují fázi.

| Fáze | Význam |
|---|---|
| 10–16 | Příprava procesu, profilu AppContainer, omezení, popisovačů a komunikace |
| 17–19 | Chyba pracovníka, přenosu nebo kontroly dokumentu |
| 20–22 | Selhání spuštění, dvousekundový limit nebo nedostupný stav procesu |
| 23–24 | Odmítnutí dekodérem nebo neočekávaný konec procesu |
| 25–27 | Chyba rámce, nesouhlas rozměrů či velikosti nebo přijetí neplatného vzorku |
| 30–32 | Nesplněná kontrola jednoho ze tří vzorů HTML |

Starší sestavení hlásila pro celou kontrolu PNG pouze kód 33. Pro hledání
nahodilých chyb opakujte sondu postupně a pak ve dvojicích. Zaznamenejte
i neúspěšné pokusy. Sonda nepoužívá účet ani síť.

## Odkazy přímo v těle

Samostatný odkaz s jedním cílem HTTPS a shodným popiskem může otevřít kontrolu cíle přímo z odstavce. Přiřazení probíhá před seskupením domén a přesunem do sloupců nabídky. Smíšené věty, citace, nadpisy a nejednotně formátované odkazy zůstávají textem. Panel pod zprávou nadále obsahuje přehled cílů. Popisky tlačítek lze kopírovat v poli pro výběr celé zprávy.

Test-Mail.ps1 v obou jazycích vyvolá oba odkazy přímo z těla i ze seznamu, ověří úplné adresy a vrátí se zpět. Přepínač -CheckNewsletterRows kontroluje také tři akce ve zprávě OneDrive včetně obou sloupců. Test vždy zvolí návrat. Adresy se nevypisují.

## Rozteče referenčního newsletteru

Volitelný přepínač `Test-Mail.ps1 -Live -ProcessId 1234 -MeasureNewsletter` zahrnuje i kontroly -CheckNewsletterRows. Vyžaduje stejnou zprávu, výchozí velké plochy obrázků, běžnou velikost textu a okno --width 1280 s šířkou čtečky 702,4 ± 3 DIP. Test ve 21 polohách posuvníku změří 23 vzdáleností mezi horními hranami prvních řádků. Oba odstavce musí být současně viditelné celé. Poslední přímé pozorování každé dvojice převede podle DPI okna na DIP. Přechody mezi stranami PDF a přesun do dalšího sloupce se vynechávají. Do protokolu zapíše čísla odstavců a vzdálenosti bez textu zprávy.

Pro regresní test platí průměrná absolutní odchylka nejvýše 2,5 DIP a jednotlivá nejvýše 8 DIP. Mezi šestým a sedmým odstavcem musí zůstat upozornění na skrytý obsah mezi dvěma upozorněními na externí obrázky. Malé karty uvnitř skupiny blokovaných ikon mají svislé odsazení 4 DIP. Velké ilustrace, vložené obrázky a samostatná upozornění zůstávají beze změny. Jde o vývojové tolerance pro tento vzorek. Nelze z nich odvozovat procento vizuální shody. Na široké ploše od 480 DIP má nová vycentrovaná sekce po hlavní akci větší odstup, velká ilustrace má samostatné okraje a právní poznámka je oddělená od nabídky. Upozornění mezi řádky zápatí zůstávají na svém místě.

Test dále porovnává všech 28 odstavců. Počet řádků musí odpovídat PDF, střed prvního řádku u centrovaných odstavců nebo levý okraj u ostatních se může lišit nejvýše o 10 DIP vůči středu čtečky. U každého odstavce musí být velikost písma do 1 DIP a šířka prvního řádku do 10 % od předlohy. Rozteč posledních dvou řádků má být 14 ± 2 DIP. Tato měření předpokládají výchozí fonty a velikost textu Windows.

V newsletteru s více nadpisy a šířkou sazby od 580 DIP používáme pro drobný text mimo citace pevnou velikost 10,5 DIP. V užším okně a v běžné poště zůstává 13 DIP. Při zvětšení systémového textu zkontrolujte čitelnost, zalomení a dostupnost odkazů samostatně.

Samotný počet řádků nerozliší posun slova na další řádek. Proto měření počítá také délky všech 16 řádků v sedmi víceřádkových odstavcích předlohy. Z rozsahu UI Automation vybírá po řádcích text, odstraňuje bílé znaky a po normalizaci Unicode porovnává jen délky. Výpis neobsahuje tělo zprávy. Shoda délek sama o sobě nedokazuje shodu textu, barev ani vzhledu. Pro porovnání používejte stejný výtisk, běžnou velikost textu a šířku čtečky 702,4 DIP.

U širokého newsletteru s více nadpisy má textový sloupec nejvýše 600 DIP. Při šířce sazby alespoň 580 DIP používá nativní text mírně užší mezery mezi písmeny. U ovládacích prvků a drobného písma zůstávají výchozí. Na úzké ploše ověřte, že se nabídky poskládají pod sebe a žádné tlačítko ani odstavec nevyžaduje vodorovný posun.

## Písmo a ovládací prvky v referenční zprávě

Při -MeasureNewsletter se porovnají také řezy písma a role barev. Pro běžný text se očekává váha 400, pro nadpisy a hlavní i měsíční volby 600. V obou smíšených cenových odstavcích musí být částka tučnější než název a podmínky. Alespoň 23 odstavců má mít písmo Segoe UI. U smíšeného textu používá RichTextBlock systémové písmo. Odkazy musí mít jinou barvu než běžný text při standardním světlém či tmavém motivu. Konkrétní barvu volí Windows. Šedá z tiskového náhledu se nepřebírá.

Test sesbírá největší současně viditelné obdélníky šesti hlavních tlačítek. Porovnává jejich vnitřní rozměry bez okraje s tolerancí 4 DIP na šířku a 2 DIP na výšku. Ve stejném okamžiku změří polohu popisku vůči tlačítku. Očekává vlevo i vpravo 20 ± 3 DIP a střed řádku nejvýše 3 DIP od svislého středu tlačítka. Celý řádek musí být uvnitř. Všech deset samostatných odkazů včetně měsíčních voleb se jednotlivě vyvolá přes UI Automation. Po kontrole popisku, přítomnosti hostitele a adresy HTTPS následuje návrat. Test nepotvrzuje otevření prohlížeče ani neprotokoluje adresy. Kontrola barev v rozhraní UI Automation nepokrývá kresbu na obrazovce ani kontrast s pozadím.

## Souvislý výběr ve formátované zprávě

Přilehlé běžné odstavce stejné úrovně citace mají společný RichTextBlock. Hranicí zůstává například nadpis, samostatný odkaz, změna úrovně citace, obrázek, tabulka či upozornění. Pro přenos celé zprávy včetně více typů bloků je k dispozici původní pole pro výběr textu. Prostá citace zachovává označení citovaných řádků a zalomení mezi řádky tabulky. Obsah sloučené buňky se uvádí jen jednou.

Místní zpráva zahrnuje český text s tučným úsekem a kurzívou, dvě citované věty, tabulku, skrytý obsah, samostatné odkazy a obrázek CID. Test-Mail.ps1 sleduje souvislý výběr od tučného úseku po druhý odstavec. Skutečná kontrola obsahu schránky Windows probíhá jen na dočasném stroji GitHub Actions nad syntetickými daty.

## Nálezy a kopírování

Každý nález je samostatné pole jen pro čtení. Přístupný popisek obsahuje druh, pozici a důvod. Vlastní hodnota je pouze zobrazený text s viditelnými značkami. Tím lze kopírovat jediný nález bez nadpisu i bez jiných nálezů. Pole je součástí rozbalovacího panelu nad zprávou. Zobrazení HTML zůstává oddělené.

V syntetické zprávě Test-Mail.ps1 porovná vybraný rozsah ve formátovaných odstavcích před otevřením panelu, během něj i po zavření. Na dočasném stroji GitHub Actions dále ověří Ctrl+C a místní nabídku u výběru myší, úplné i částečné kopírování jediného nálezu včetně značky [U+202E] a původní zkoušky výběru celé zprávy před prohlédnutím i po něm. Na uživatelském počítači ani při živém testu se obsah schránky Windows netestuje. Capture-Html.ps1 kontroluje jazyk popisku a hodnotu každého ze 17 polí ve vzorku se skrytými úseky.

## Stabilita seznamu při přepínání zpráv

V místním režimu Test-Mail.ps1 otevře ukázkovou schránku při šířkách 780 a 1280 DIP. Zvolí první zprávu, druhou a znovu první. Při načítání i po něm porovná identitu a hranice seznamu, obou řádků, vyhledávacího pole a tlačítek Pošta a Obnovit se stavem před první volbou. Bezpečné je změnit zvýraznění výběru a obsah čtečky. Ztráta vyhledávacího pole, nové vytvoření seznamu i posun řádku znamenají neúspěch testu. Kontrola pracuje s UI Automation a neměří jas ani změny jednotlivých snímků na monitoru.

Při návratu k první zprávě test očekává přímo odstavec HTML. Pokud zachytí druhé načítání, selže. Čtečka znovu použije pouze zkontrolované HTML z aktuálního seznamu. Obnovení schránky seznam nahradí a vyžádá nový převod. Náhradní prostý text se načítá znovu. Obrázky se při změně výběru zahodí. Krátké bliknutí mezi dvěma odečty automatizace vyžaduje samostatnou vizuální kontrolu.

## Číslování a průchod obsahem bez snímků

U zprávy 4 musí první odstavec položky začínat číslem na stejném řádku textového modelu. Ověřuje se pořadí 1, 2 u programu a 2, 1 u odpočtu. Jednotkový test navíc ověřuje změnu hodnoty uprostřed seznamu, vnořené položky, písmena a římské číslice v zobrazení i citaci.

Pro průběžnou kontrolu v prostředí bez přístupu ke snímkům spusťte ve Windows PowerShellu 5.1

```powershell
.\scripts\Capture-Html.ps1 -Exe .\dist\petr-mail.exe -OutputDir .\content -ContentOnly -AllVariants -Width 1024,465
```

Tento režim vždy posouvá čtečku až na konec a kontroluje texty i geometrii přes UI Automation. Vytvoří pouze `content-report.json` s příznakem `contentOnly`, seznamem poloh `viewports` a prázdnými `pages`. Nelze jej kombinovat s `-IsolatedRunner`. Neověřuje jas, skutečnou barvu motivu ani vykreslené pixely. Pro T20 je stále nutný běh s `-FullScroll` bez `-ContentOnly` a vizuální kontrola snímků.

## Návrat ze zprávy do hledání v úzkém okně

Test-Mail.ps1 v místním režimu otevře ukázkovou schránku s 10 000 zprávami v okně širokém 465 DIP. Po návratu ze vzoru 4 vyhledá „studio“, posune seznam na 46 % a otevře druhý celý viditelný řádek. Při čtení nesmí být seznam viditelný ani otevřený řádek aktivní. Po návratu musí zůstat hledaný výraz, identita seznamu a poloha řádku s tolerancí dvou fyzických pixelů. Ovládací prvek Zpět se vybírá podle názvu i typu, protože stejný název má nápověda.

Test znovu otevře stejný výsledek. Rozšíří vlastní ukázkové okno na 1,65násobek původní šířky a vyžádá si současnou viditelnost seznamu i těla zprávy. Poté obnoví původní rozměry, ověří samostatné zobrazení zprávy a použije Zpět. Pro hledaný výraz, identitu seznamu a pozici řádku platí stejné požadavky jako před změnou rozměrů. Živého okna se tato kontrola nedotkne.

Zkouška neověřuje přesun po změně velikosti okna ani obnovu dat ze serveru. Pro ruční ověření vyzkoušejte klávesu Tab v detailu a ověřte, že se zaměření nepřesune do skrytého seznamu.

## Bezpečný popis události

Seznam kalendáře neobsahuje těla událostí. Po otevření konkrétního termínu klient načte jeho popis přes Microsoft Graph se stávajícím oprávněním Calendars.Read. Ověří identifikátor v odpovědi a stav zrušení. Po návratu do kalendáře zahodí popis a opožděná odpověď nesmí změnit jiný detail. Při chybě převodu HTML požádá o text a označí neúplnou kontrolu. U chybějících dat hlásí nedostupnost, prázdný popis odlišuje od chyby.

V režimu --self-test otevře Test-Mail.ps1 místní ukázku z agendy a ze spirály. V obou případech musí čtečka zobrazit začátek a konec programu, samostatný cíl neaktivního odkazu a popisek blokovaného obrázku. Bílý text na bílém podkladu má být pouze v rozbalitelném přehledu. Po návratu do agendy nesmí zůstat panel ani jeho nálezy. Akce pro otevírání odkazů a obrázků z pošty se v popisu nepoužívají.

V živém režimu s -DeliveryTag se kontroluje výsledek načtení existující události bez výpisu těla. Původní zkušební událost nemá popis. Ověření jejího načtení proto samo nedokládá vykreslení neprázdného popisu ze serveru.

## K01 · Účast a časová pásma

V češtině i angličtině kontroluje Test-Mail.ps1 v týdnu, agendě i spirále
přijatou schůzku v 09.00 a předběžnou v 11.30. Detail ověřuje stav účasti,
účet, místní čas s posunem vůči UTC a dvě různá původní pásma cesty.
Jednotkové testy pokrývají také opakovanou hodinu při návratu na zimní čas,
celodenní událost bez převodu data a vynechání shodného místního pásma.

Živá kontrola s parametrem `-DeliveryTag` používá existující vlastní událost
z testu odeslání. Kontroluje organizátora a shodu účtu bez výpisu adresy.
Mimo místní zónu UTC očekává v detailu také původní pásmo UTC.

### Vícestránkový týden

Při načítání sedmi místních dat se další strany vyžádají přes úplnou adresu
z [calendarView](https://learn.microsoft.com/en-us/graph/api/calendar-list-calendarview?view=graph-rest-1.0).
Klient vyžaduje stejný původ a cestu jako v prvním požadavku, bez přihlašovacích
údajů nebo fragmentu. Každý požadavek zachovává volby UTC a neměnných ID.
Po sesbírání stránek se události seřadí podle začátku. U stejného ID má
zrušení přednost, jinak se použije poslední výskyt. Velikost písmen v ID
je významná. Odkazy ani odpovědi se nevypisují.

Jednotkové testy s místními daty simulují 1 001 událostí, prázdnou mezistránku,
přesun, zrušení, opakovaný odkaz, změnu cíle i chybu další strany.
Ochranné limity jsou 1 000 záznamů na stranu, 16 stran a 4 096 záznamů
včetně zrušených a duplicit za týden. Překročení limitu nebo chyba ukončí
načítání bez zobrazení neúplného týdne. Při ztrátě oprávnění se uplatní
stávající ukončení relace. Živý test s jedinou událostí sám o sobě
neověřuje stránkování na serveru.

## P02 · Skutečné adresy ve čtečce a odpovědi

Vzor 09 má dlouhé zobrazované jméno, odlišného odesílatele a adresu
Reply-To v jiné doméně. Test-Mail.ps1 při šířce okna 360 DIP v obou jazycích
ověří text a souřadnice všech tří adres před seznamem příjemců.
Zobrazované jméno se ve čtečce zkracuje na dva řádky, celý název zůstává
v přístupném názvu prvku. Skutečné adresy se zalamují.

V místním editoru odpovědi všem test odlišuje účet odesílatele konceptu
od původní adresy Od a zprostředkujícího odesílatele. Kontroluje původní
Komu a Kopie, vynechání vlastní adresy z nových příjemců, prázdnou skrytou
kopii a požadavek na potvrzení. Ve vzoru 05 se ověří i běžná odpověď bez
změny adresy. Test neposílá zprávy. Kontrola při systémovém zvětšení
textu na 200 % a ovládání s Předčítáním zůstávají samostatnými kroky T13.
