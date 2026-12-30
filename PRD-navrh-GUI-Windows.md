# GUI pošty a kalendáře pro Windows 11

**Dodatek k PRD 0.3 · 30. 12. 2026 · Schválený směr**

Doporučuji nejdřív ověřit Microsoft WinUI 3 přes knihovnu `windows-reactor`. Cílem je vzhled i chování aplikací Windows 11 bez webového vykreslování. O volbě knihovny rozhodne až zkouška čtečky zpráv, seznamu pošty a kalendáře.

## Požadavky navazující na B08

### B09 · Nativní rozhraní Windows 11

Klient používá systémové ovládací prvky Windows tam, kde pokrývají potřebné chování. Sleduje světlý a tmavý režim, motivy s vysokým kontrastem a škálování každé obrazovky. Respektuje pořadí klávesového ovládání, viditelné zaměření prvku a čtení přes Windows UI Automation. Vlastní prvky, zejména týdenní časová osa, nabídnou stejnou dostupnost akcí jako seznam událostí.

Poštu, kalendář, editor, nastavení i náhledy klient vykresluje bez WebView, vestavěného prohlížeče a spouštění skriptů. Pro přihlášení podle U01 smí použít systémového zprostředkovatele nebo externí prohlížeč. Potvrzený odkaz podle B03 otevírá externí prohlížeč.

### B10 · Rozhraní mezi obsahem a aplikací

- Izolovaný převodník podle B06 předává jen omezený seznam povolených prvků podle B01. GUI znovu ověří typy, rozměry a limity. Obsah zprávy ani pozvánky se nesmí interpretovat jako HTML, XAML, RTF nebo šablona rozhraní.
- Odkaz smí vyvolat pouze akci, která zobrazí kontrolu cíle podle B03. Cizí URL se nesmí přímo přiřadit vlastnosti pro automatickou navigaci ani načítání obrázku. Stejné pravidlo platí pro kliknutí, Enter a aktivaci čtečkou obrazovky.
- Tabulky, citace i obrázky používají pevně definované rozvržení. Obrázek lze na vyžádání zobrazit z ověřených pixelových dat podle B02 a B06. Původní soubor se v procesu GUI znovu nedekóduje.
- Klient váže výběr, náhled a akce na účet a identitu položky. Po změně řazení nebo obnovení seznamu nesmí dojít k odpovědi na jinou zprávu ani k nahlášení sousední položky.

### B11 · Volba a výměna knihovny

Preferovanou variantou je **WinUI 3 přes Microsoft windows-reactor**. Typy knihovny zůstanou v modulu GUI. Pravidla pro práci se zprávami, účty, odkazy a událostmi i rozhraní převodníku musí zůstat použitelná při výměně GUI.

Před potvrzením volby ověřit T13 až T18 pouze na Windows 11 AMD64. Zaznamenat přesné verze závislostí, způsob distribuce a správu oprav Windows App Runtime. Pro budoucí ARM64 platí pouze dokumentační kontrola podle B08. Výběr knihovny není závazkem dodat port.

## Doplnění přejímacích testů

| Test | Podmínka úspěchu |
| --- | --- |
| T15 · Čtečka | Na zprávě s českým textem, citací, odkazem, tabulkou a vloženým obrázkem ověřit pořadí čtení, výběr i kopírování přes více odstavců. Před potvrzením odkazu nesmí žádná forma aktivace otevřít externí aplikaci. Zopakovat síťovou kontrolu T05 i při zobrazení obrázku. |
| T16 · Schránka | V testovacím seznamu s 10 000 zprávami přidat novou položku při posunu, vyhledávání a otevřeném detailu. Výběr zůstane u téže zprávy. Po jejím odstranění se příslušná akce zruší. Při přepnutí účtu se nezobrazí opožděná odpověď z původní schránky. |
| T17 · Přístupnost | Na klávesnici s Předčítáním Windows a poté s NVDA projít poštu, odpověď, hlášení a týdenní kalendář se dvěma překrývajícími se schůzkami. Při 100 %, 150 % a 200 % i ve vysokém kontrastu musí být zjistitelný účet, celé adresy, aktuální výběr, začátky a konce obou schůzek. |
| T18 · Distribuce | Na čistém spravovaném Windows 11 x64 nainstalovat podepsaný balíček a schválené závislosti. Ověřit spuštění, čtení offline, editor i kalendář. Trasováním ověřit, že klient pro tyto operace nevytvoří WebView ani neinicializuje webový renderer. Samostatně zkontrolovat seznam přibalených DLL. |

## Poznámky k rozhodnutí mimo závazné požadavky

- Knihovna `windows-reactor` 0.101.0 je ve fázi preview. Jde o výchozí bod pro posouzení možností, nikoli pevně zvolenou verzi. Vestavěný CalendarView slouží k výběru dat. Týdenní rozvrh i jeho čtení bude nutné navrhnout zvlášť.
- Začal bych se sdíleným Windows App Runtime spravovaným organizací. U samostatného balíčku pomocník `windows-reactor-setup` přidává také Microsoft.Web.WebView2.Core.dll. Přítomnost této knihovny sama nedokazuje spuštění prohlížeče. Případný zákaz balení i této DLL vyžaduje samostatné rozhodnutí.
- Pokud Reactor neprojde ověřením, první záloha je **Win32 přes windows-rs nebo WinSafe**. Pokud bude přijatelný vlastní vzhled podle Fluent Designu, má smysl ověřit **Slint**. Každá náhrada musí splnit stejné funkční a bezpečnostní testy. Změnu požadavku na systémové prvky je třeba výslovně zaznamenat.
- Čísla, scénáře a způsob ověření jsou návrhy. Stav implementace a ověření se sleduje samostatně.

## Zdroje

- Microsoft · [WinUI 3](https://learn.microsoft.com/en-us/windows/apps/winui/winui3/) a [přístupnost vlastních prvků](https://learn.microsoft.com/en-us/windows/apps/design/accessibility/custom-automation-peers)
- Rust for Windows · [Windows Reactor 0.101.0](https://docs.rs/windows-reactor/0.101.0/windows_reactor/), [obsah formátovaného textu](https://docs.rs/windows-reactor/0.101.0/windows_reactor/enum.RichTextInline.html) a [zdroje obrázků](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.ImageSource.html)
- Microsoft · [Chování odkazů](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/hyperlinks), [CalendarView](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/calendar-view) a [ItemsRepeater](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/items-repeater)
- Nasazení · [Windows App SDK](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/deploy-overview), [pomocník pro distribuci](https://docs.rs/windows-reactor-setup/latest/windows_reactor_setup/) a [architektury v jeho zdrojovém kódu](https://docs.rs/windows-reactor-setup/latest/src/windows_reactor_setup/lib.rs.html)
- Alternativy · [WinSafe](https://docs.rs/winsafe/latest/winsafe/gui/index.html), [Slint pro Windows](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/windows/general/) a [omezení StyledText](https://docs.slint.dev/latest/docs/slint/reference/elements/styledtext/)
