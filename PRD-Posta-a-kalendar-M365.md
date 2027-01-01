# Pošta a kalendář pro Microsoft 365

**Produktová specifikace (PRD) · pracovní verze 0.4 · 30. 12. 2026**

> **Cíl** · Číst a vyřídit poštu, bezpečně nahlásit podezřelou zprávu a domluvit schůzku v jednom jednoduchém klientu. Hlavní navigace má jen dvě záložky.

## Rozsah první verze

### Potvrzené zadání

| Oblast | Co musí první verze umět |
| --- | --- |
| Platforma | Desktopová aplikace v Rustu pouze pro Windows 11 na AMD64 (x64). Výběr technologií musí ponechat možnost budoucího rozšíření o Windows ARM64. |
| Rozhraní | Nativní WinUI 3 bez WebView. Výchozí knihovnou pro ověření je Windows Reactor. Platí [dodatek B09–B11 a T15–T18](https://github.com/robot1petra/petruv-mail-klient/blob/main/PRD-navrh-GUI-Windows.md) a [DESIGN.md](https://github.com/robot1petra/petruv-mail-klient/blob/main/DESIGN.md). |
| Jazyk | Čeština a angličtina podle J01. |
| Účty | Osobní Outlook.com, pracovní Microsoft 365 a Proton Mail přes místní Bridge mohou být přihlášené současně. Každý účet má oddělenou poštu. Kalendář poskytují jen účty Microsoft. |
| Pošta | Číst zprávy, psát a odpovídat, hlásit spam. Zachovat základní formátování a zobrazit vložené obrázky na požádání. Chránit uživatele před nebezpečným obsahem. |
| Skrytý obsah | Povinně odhalit skrytý text v HTML a podezřelé neviditelné znaky Unicode, umožnit jejich bezpečné zobrazení a chránit kopírování i citace (B12–B15). |
| Kalendář | Prohlížet program i jako spirálu vybraného dne. Vytvářet vlastní události, odpovídat na pozvánky, pořádat i opakované schůzky s účastníky a přidat odkaz Teams, pokud to kalendář umožňuje. |
| Bez internetu | Po restartu číst nedávnou poštu i kalendář ze šifrované místní kopie. |

### J01 · Výběr jazyka

Parametr `--lang cs` nebo `--lang en` má přednost před Windows. Stejnou hodnotu lze předat i zápisem `--lang=cs` nebo `--lang=en`. Bez parametru a při `--lang auto` klient při spuštění přečte první preferovaný jazyk uživatelského rozhraní Windows. Pro `cs` a jeho regionální varianty zvolí češtinu. Při jiném nebo nezjištěném jazyce použije angličtinu. Další jazyky v pořadí ani formát regionu výběr nemění. Volba platí pro celou aplikaci včetně chyb a popisů pro čtečky. Text zpráv a pozvánek zůstává původní.

### Jak poznáme, že je klient jednoduchý

Ze zobrazené zprávy se editor odpovědi otevře jednou akcí. Spam lze nahlásit ze seznamu nejvýše třemi volbami včetně potvrzení. Dnešní program je z pošty vzdálený jedno kliknutí. Účet je vždy viditelný a lze jej přepnout bez nového přihlášení, pokud relace platí. Všechny základní akce jsou dostupné klávesnicí a mají název pro čtečku obrazovky. Při zvětšení na 200 % zůstává čitelná celá adresa odesílatele.

### Návrh k rozhodnutí

Navrhuji psaní prostým textem a koncepty uložené na serveru. Pro offline čtení počítám s 30 dny pošty a kalendářem od 30 dní zpět do 90 dní dopředu. U pracovního účtu navrhuji po 72 hodinách bez ověření přístupu vyžádat připojení.

### Co počká

Další poskytovatelé a lokální Exchange, sdílené schránky, delegování, pravidla, správa kontaktů, doplňky, AI a odesílání ve frontě bez připojení. U nepodporované nebo chráněné zprávy klient vysvětlí omezení. Může nabídnout ruční přechod do oficiálního Outlooku na webu. Adresu pro přechod nikdy nepřebírá z těla zprávy.

Požadavky B12–B15 jsou závazné. Jejich splnění ověřují testy T21–T24. Čísla v hranatých závorkách odkazují na podklady na konci dokumentu.

## Od doručení po odeslání

### P01  ·  Najít a přečíst zprávu

Vlevo jsou složky, uprostřed zprávy seřazené od nejnovější, vpravo vybraná zpráva. V úzkém okně se detail otevře místo seznamu. Zpět vrátí původní pozici i hledání. Po spuštění se žádný e-mail sám neotevře.

- Doručená, Koncepty, Odeslaná, Archiv, Nevyžádaná, Odstraněná a existující vlastní složky. Načítat po 50 položkách. Řádek ukazuje jméno, předmět, čas, stav přečtení a přílohu.
- Hledat na serveru jen v aktuálním účtu podle odesílatele, předmětu nebo obsahu. Zobrazit rozsah a odlišit prázdný výsledek od chyby. Po dosažení limitu 1 000 výsledků vyzvat ke zpřesnění. [10]
- Při čtení online označit jako přečtené. Při žádosti o potvrzení přečtení odložit změnu na ruční volbu. Klient sám potvrzení neodesílá. Nabídnout změnu stavu přečtení, archivaci, přesun do složky a odstranění do koše. Trvalé mazání chybí záměrně.

### P02  ·  Napsat nebo odpovědět

Nová zpráva obsahuje účet odesílatele, pole Komu, předmět, prostý text a přílohy. Kopii a skrytou kopii lze rozbalit. Bez platného adresáta nelze odeslat. U odpovědi je účet pevně spojen s původní zprávou. Vždy ukázat adresu Od a případného dalšího odesílatele.

| Akce | Co uživatel uvidí před odesláním |
| --- | --- |
| Odpovědět | Adresy z Reply-To, jinak Od. Odlišnou adresu zvýraznit. Jinou doménu nebo více adres v Reply-To potvrdit před odesláním. [11] |
| Odpovědět všem | Zobrazit také původní Komu a Kopie. Odstranit vlastní známé adresy a duplicity. Nepřenášet původní skryté příjemce. |
| Přeposlat | Vytvořit novou zprávu s viditelnou textovou citací. Původní přílohy, včetně vložených obrázků, nepřidávat automaticky. [12] |

### P03  ·  Uložit a bezpečně odeslat

Po poslední změně začít do 5 s ukládat koncept do schránky. Rozlišit „Ukládám“, „Uloženo“ a „Neuloženo“. Z Konceptů lze pokračovat v psaní nebo koncept zahodit. Při konfliktu zachovat obě verze k porovnání.

Před odesláním porovnat skutečné adresáty, text a všechny přílohy s tím, co vidí uživatel. Platí i pro odpovědi a koncepty z jiných klientů. Odeslat jen viditelnou textovou citaci podle B15. Nepřenášet skryté HTML ani obrázky. Při rozdílu odeslání zastavit a ukázat rozdíl. [12]

Dvojklik smí vyvolat jediný požadavek. HTTP 202 znamená „Přijato k odeslání“. Po výpadku ověřit koncept a Odeslanou poštu podle stabilního ID. Pokud stav nelze zjistit, ukázat „Odeslání se nepodařilo ověřit“. Bez automatického opakování. [13]

**Oznámení** · Při běžící aplikaci lze zapnout upozornění „Nová zpráva“ bez jména, adresy a předmětu. Kliknutí otevře správnou schránku. Zprávu je potřeba vybrat ručně.

## Jak nahlásit podezřelou zprávu

Uživatel může zprávu nahlásit přímo ze seznamu, aniž by ji otevřel. Stejná nabídka je i v detailu. Každá akce se týká právě jedné zprávy v aktivní schránce.

### H01  ·  Nabídka Nahlásit

| Volba | Výsledek, který smí klient slíbit |
| --- | --- |
| Spam | Služba dostane hlášení nevyžádané pošty a žádost o přesun. |
| Phishing | Služba dostane hlášení pokusu o podvod a žádost o přesun. Klient sám zprávu trvale nesmaže. |
| Není spam | Ve složce Nevyžádaná pošta lze opravit klasifikaci a požádat o přesun. Dřívější předání dat tím nelze odvolat. |
| Jen přesunout | Přesun do Nevyžádané pošty bez volání pro hlášení. Z této složky se nabízí návrat do Doručené pošty. |

### H02  ·  Uživatel zná důsledek předem

> **Nahlásit phishing?** K analýze může být předána celá zpráva včetně příloh. Pro přesun bez hlášení zvolte „Jen přesunout“.

Dialog pro spam i phishing rozliší nahlášení, pouhý přesun a zrušení akce. Zrušení nevyvolá žádnou změnu. Klient nevytváří další přeposlanou kopii a automaticky neblokuje odesílatele.

### H03  ·  Co přesně znamená úspěch

Graph v1.0 nabízí pro oba typy účtů `reportMessage` s delegovaným `Mail.ReadWrite`. Odeslat `ReportAction` podle volby (`junk`, `phish`, `notJunk`) a `IsMessageMoveRequested=true`. Pro pouhý přesun použít `move`. [1, 2]

- **HTTP 200 při hlášení.** Zobrazit „Hlášení přijato“. Ověřit skutečnou složku ze stavu schránky. Nikdy neslibovat konkrétní přesun před ověřením.
- **Odmítnuto.** Zobrazit „Zprávu se nepodařilo nahlásit“ a nabídnout samostatný přesun. Při ztrátě spojení uvést „Výsledek hlášení neznámý“. Hlášení automaticky neopakovat.
- **Firemní nasazení.** Na testovací zprávě ověřit, zda hlášení doputuje do firemní schránky či Defenderu. Samotné potvrzení Graphu to nedokládá. Pokud organizace vyžaduje konkrétní trasu, povolit hlášení až po jejím ověření. [3]

**Soukromí** · Pokud organizace předá hlášení Microsoftu k analýze v režimu Defender submissions, Microsoft ho ukládá v USA a jeho pracovníci mohou číst obsah i přílohy. U konkrétního volání Graphu je třeba ověřit způsob zpracování. Do té doby neslibovat zpracování jen v EU nebo uvnitř organizace. [3]

## Kalendář a pozvánky

Z pošty se otevře sedmidenní Agenda od dneška. Týden ukáže časovou osu od pondělí do neděle. Spirála zobrazí vybraný den (K08). Ve všech pohledech fungují volby Dnes, Předchozí a Další.

### K01  ·  Události a časová pásma

Zobrazovat primární kalendář vybraného účtu. Z Graphu načíst výskyty v intervalu přes `calendarView`, včetně přesunutých výjimek. Zrušený výskyt se nesmí tvářit jako platná schůzka. Rozlišit předběžnou a přijatou účast i jinak než barvou. [14]

Celodenní události zobrazit podle kalendářního data. Ostatní převést do časového pásma zařízení. V detailu ukázat i původní pásmo, pokud je známé a liší se. Čas bez jednoznačného převodu při změně letního času vyžaduje opravu nebo výběr konkrétního posunu.

### K02  ·  Odpověď z pošty i kalendáře

| Situace | Chování klienta |
| --- | --- |
| Platná pozvánka | Ukázat organizátora s adresou, termín, místo, vlastní účet a akce Přijmout, Předběžně, Odmítnout. Uvést, že organizátor dostane odpověď. |
| Změna nebo zrušení | Před odpovědí ověřit aktuální událost. Při změně ukázat nový termín a vyžádat novou volbu. Po zrušení odpověď zakázat. |
| Opakování | U pozvánky na sérii zřetelně uvést „Celá série“. Pro jednotlivý výskyt povolit odpověď pouze s jednoznačným ID daného výskytu. |
| Samostatný soubor ICS | Nevytvářet událost, neodesílat odpověď, nespouštět připomínku ani externí aplikaci. Platí zásady pro přílohy. |

Z pošty nabídnout odpověď pouze přes vazbu pozvánky na událost téhož účtu. Po volbě uživatele jednou odeslat odpověď, obnovit obě zobrazení a nevytvářet druhou událost. Při chybě neukazovat potvrzenou účast. Předběžnou položku může vytvořit už služba. [15]

### K03  ·  Vlastní událost

V primárním kalendáři vytvořit, upravit nebo po potvrzení smazat událost bez účastníků. Může se opakovat podle K07. Povinný je název a platný termín s koncem po začátku. Volitelné jsou místo, text a celý den. Při opakování požadavku na vytvoření použít stejné `transactionId`. [16]

### K04  ·  Připomínky

U nové události nabídnout vypnuto, 5, 15, 30 nebo 60 minut před začátkem. Výchozí volba je 15 minut. U existujících položek respektovat nastavení serveru. Za běhu klienta zobrazit jednou systémové upozornění bez popisu, adres a odkazů. Při zrušení události nebo uzamčení účtu připomínku potlačit. [16]

Offline připomínku vypočítat z místní kopie a označit, že termín mohl být změněn. Kliknutí vede do detailu události. Samo nespouští prohlížeč ani hovor Teams.

## Organizování schůzek

> **Základní pravidlo** · Bez pozvaných osob uživatel ukládá vlastní událost. Po přidání prvního účastníka se hlavní tlačítko změní z „Uložit“ na „Odeslat pozvánku“. Psaní do formuláře samo nevyvolá rozeslání.

### K05  ·  Od návrhu k pozvánce

- **Nová schůzka.** Účet při založení určuje organizátora. Přepnutí schránky jej nezmění. Zadávají se název, začátek, konec, pásmo a adresy povinných či volitelných účastníků. Místo, odkaz HTTPS a poznámka jsou volitelné. Adresy lze vložit ručně bez čtení firemního adresáře.
- **Kontrola před odesláním.** Uvést účet organizátora, místní čas s pásmem a seznam úplných adres. Neplatná adresa odeslání blokuje, duplicitu odstranit. Upozornit na kolizi ve vlastním kalendáři. Volné časy ostatních ani rezervace místností nejsou v rozsahu. [25]
- **Odeslání.** Vytvořit jednu událost nebo sérii v primárním kalendáři. Pozvánky rozešle služba. Klient neposílá souběžně samostatný e-mail s ICS. Při výpadku ověřit výsledek, případné opakování používá původní identifikátor operace. [16]

### K06  ·  Správa odeslané pozvánky

| Akce | Povinné chování |
| --- | --- |
| Zkontrolovat účast | U každé adresy ukázat odpověď dostupnou na serveru. Chybějící odpověď neznamená odmítnutí. |
| Změnit schůzku | Před uložením ukázat rozdíl v termínu, místě a účastnících. Tlačítko „Odeslat změnu“ upraví stejnou událost. Při změně jen účastníků odeslat službě jen tento údaj. |
| Zrušit schůzku | Po potvrzení použít zrušení s volitelným vzkazem. Organizátor předem vidí, že účastníci dostanou oznámení. Pozvaný uživatel může pouze změnit svou účast. |

Při souběžné úpravě zastavit zápis a ukázat aktuální data. Při změně času zachovat případný existující odkaz na online schůzku. Pokud nelze zachovat původní informace o připojení, úpravu popisu zablokovat. [24]

### K07  ·  Teams a opakování

- **Teams.** Volbu „Přidat Teams“ povolit, jen pokud kalendář podporuje `teamsForBusiness`. Po vytvoření zkontrolovat `onlineMeeting.joinUrl`. Chybějící odkaz oznámit a znovu načíst stejnou událost. Nevytvářet druhou pozvánku. Bez podpory nabídnout vložení vlastního odkazu. Po aktivaci už nenabízet vypnutí Teams. [26]
- **Opakování.** Denně, týdně s volbou dnů, měsíčně podle data nebo ročně. Nastavit interval a konec datem, počtem nebo bez omezení. Ukázat až tři příští termíny v pásmu série. Při změně či rušení vyžádat volbu „Tento výskyt“ nebo „Celá série“. Změna celé série s výjimkami vyžaduje upozornění na dopad a možné další e-maily. [24, 27]

## Den ve spirále

### K08  ·  Volitelný pohled na vybraný den

V Agendě nebo Týdnu uživatel vybere datum a přepne na Spirálu. Hned vidí, kdy má další schůzku a kde zbývá čas mezi událostmi. Inspirací je Nautilus Omnibus Tomáše Baránka. [29]

> **Příklad** · Porada v 9.00 a hovor ve 21.00 začínají vlevo na různých závitech. Školení od 11.30 do 12.30 plynule přechází přes poledne. S telefonátem od 12.15 do 12.45 se překrývá 15 minut.

- **Navigace.** Při přepnutí zachovat účet a vybrané datum. Bez výběru použít dnešek. Předchozí a Další posunou spirálu o jeden místní den. Dnes vrátí aktuální datum. Po návratu do Agendy nebo Týdne zůstane vybraný den viditelný.

- **Čtení času.** Od půlnoci nahoře se spirála stáčí po směru hodinových ručiček dovnitř. Dva závity po 12 hodinách pokryjí celý den. Výseč sahá od začátku do konce události v místním čase. Mezery zůstávají volné. Jen dnes ukazuje červená ručička s popiskem „Nyní“ na správný závit. Minulé události ztlumit a zachovat čitelnost.

- **Výběr události.** Vedle spirály je časově seřazený seznam. Výběr v něm zvýrazní příslušnou výseč a naopak. Kliknutí na výseč nebo Enter na položce otevře stejný detail jako v Agendě. Při zvětšení na 200 % se seznam může přesunout pod spirálu. Každou událost lze otevřít klávesnicí a čtečka přečte název, čas a stav účasti.

- **Souběhy a hranice dne.** Překryvy rozdělit do souběžných pruhů. Celodenní položky uvést zvlášť nad spirálou. U události přes půlnoc zobrazit jen část ve vybraném dni a označit pokračování. Při změně času vyznačit vynechanou hodinu a opakovanou rozlišit podle posunu vůči UTC (K01).

- **Stejný kalendář.** Použít stejné výskyty jako v Agendě, i při čtení offline (S01–S03). Spirálu vykreslit nativně, bez přenosu dat do Nautilu. Přepnutí pohledu ani pohyb ručičky nesmí změnit termín či odeslat pozvánku. Úkoly se automaticky neplánují.

## Bezpečné čtení zpráv

> **Podmínka vydání** · Seznam, detail, odpověď, přeposlání ani připomínka nesmí vyvolat DNS, HTTP(S), SMB nebo jiný přístup k cíli z obsahu. Platí také pro kalendář, koncepty a synchronizaci na pozadí.

### B01  ·  Čtečka bez aktivního obsahu

Zprávy a popisy událostí zobrazit v nativních prvcích. Převodník v Rustu z HTML převezme jen text, odstavce, důraz, seznamy, citace, jednoduché tabulky, odkazy a zástupná místa obrázků. Při zobrazení nepoužívá prohlížeč, původní styly, skripty, formuláře, SVG ani vzdálené fonty. Hlavičku s adresami, tlačítka a varování vždy kreslí samotná aplikace mimo zprávu. [4, 5]

U formulářů, videí a vložených rámců musí zůstat čitelný text a popisky. Na místě původního prvku klient zobrazí neaktivní náhradu s vysvětlením, proč nelze prvek použít. Pole, tlačítka, přehrávače ani cizí stránky se nezaktivují. Úplné vynechání viditelného prvku vyžaduje předchozí konzultaci s vlastníkem produktu. Drobné rozdíly v sazbě jsou přijatelné při zachování čitelnosti a významu.

Při chybě převodu použít uložený text nebo požádat Graph o prostý text. Pokud není dostupný, zobrazit hlavičku a důvod. Online ponechat možnost archivace a hlášení. U obrázkové zprávy oznámit, že text může chybět. Nenabízet vypnutí ochran.

### B02  ·  Obrázky pouze na vyžádání

| Situace | Výsledek |
| --- | --- |
| Vložený obrázek | Akce „Zobrazit vložené obrázky“ platí jen do zavření detailu. Povolit jen jednoznačnou vazbu `cid:` na obrázek s odpovídajícím Content-ID v téže zprávě a účtu. Obsah vyžádat pouze z Graphu. [12] |
| Obrázek z webu | Zobrazit popisek „Externí obrázek zablokován“. Nestahovat vzdálené obrázky ani sledovací pixely. Nepoužívat ani data vložená přímo do URL. |
| Chybějící či vadný | Nevydávat za ověřený obsah. Zobrazit vysvětlení, zachovat čitelný text. Bez připojení ukázat jen zástupné místo. |

### B03  ·  Kam vede odkaz

- U odkazu i akce „Připojit se“ ukázat skutečný název hostitele mimo obsah, zvýraznit registrovatelnou doménu a u mezinárodní domény ukázat i ASCII tvar. Uživatel může zkontrolovat úplnou adresu. [6]
- Po potvrzení předat pouze platnou adresu HTTPS výchozímu prohlížeči. Adresy s přihlašovacími údaji, lokální cesty, UNC a jiná schémata ponechat neaktivní. Nic neověřovat předem přes síť. Zachovat přepis Safe Links. Ochranu při kliknutí přes rozhraní specifické pro Outlook nelze předpokládat. [7]

**Příklad** · Text odkazu zní „Přihlásit do Microsoft 365“. Skutečný název hostitele je `login.microsoft.com.example.org`. V potvrzení aplikace zdůrazní **example.org**.

**Podvržené jméno** · Zobrazované jméno odesílatele ani text zprávy nesmí skrýt adresu Od. Řídicí znaky pro změnu směru písma v adrese nebo názvu přílohy zviditelnit. Shodné jméno samo o sobě nezakládá důvěryhodnost.

## Přílohy a ochrana aplikace

### B04  ·  Uložit přijatý soubor

Klient zobrazí název, skutečnou koncovku a velikost. Běžnou přílohu automaticky nestáhne, nezobrazí její náhled, nespustí ji a nerozbalí archiv do složky uživatele. Jedinou výjimkou pro náhled je výslovně vyžádaný vložený obrázek podle B02.

| Kontrola | Podmínka zpřístupnění |
| --- | --- |
| Typ a velikost | V první verzi povolit PDF, TXT, JPEG, PNG, DOCX, XLSX a PPTX do 25 MiB. Rozpor přípony a zjištěného formátu, neznámý typ či překročení limitu zablokovat s důvodem. |
| Název a cíl | „Uložit jako“ použije jen bezpečný název bez cesty a řídicích znaků. Nedovolit skrytou druhou koncovku, zápis mimo zvolenou složku ani tichý přepis. |
| Ochrana Windows | Před zpřístupněním použít Windows Attachment Services. Při chybě nebo zamítnutí soubor nevydat, dočasná data odstranit. Zachovat informaci o původu, pokud ji systém poskytne. [8] |

Po uložení nabídnout zobrazení složky. Dokument se sám neotevře. Úspěšná kontrola nezaručuje bezpečnost obsahu. Po otevření mimo klienta přebírá zpracování jiná aplikace.

### B05  ·  Přiložit vlastní soubor

Uživatel vybírá místní soubory. Předem vidí jméno, velikost a volbu odebrání. Navržený limit je 10 MiB za zprávu před kódováním. U větších podporovaných příloh použít nahrávací relaci Graphu. Respektovat přísnější limit schránky. Nedokončené nahrávání blokuje odeslání. [22]

### B06  ·  Izolace a odolnost

- Jádro a převodníky používají `forbid(unsafe_code)`. Případné nezbytné vazby na systémové funkce oddělit a revidovat. Kontrolovat také nepřímé závislosti a nativní knihovny. [9]
- Rizikový obsah zpracovat v omezeném procesu bez sítě, tokenů, poštovní databáze a přístupu k souborům uživatele. Výstup tvoří povolené prvky nebo ověřená obrazová data. [9]
- Pro převod HTML nebo jednoho obrázku navrhuji 5 MiB vstupu, 128 MiB paměti a 2 s. Jen JPEG nebo PNG do 12 megapixelů, nejvýš 10 obrázků a 64 MiB dekódovaných dat na zprávu. Při překročení zastavit převod a ponechat klienta funkčního. Pro kontrolu typu ukládané přílohy platí samostatný limit B04.

### B07  ·  Vydání a diagnostika

Vydávat podepsaný instalační balíček pouze pro Windows 11 x64. Přiložit seznam závislostí s pevnými verzemi. Prověřit známé chyby před vydáním. Umožnit nasazení přes Intune bez vlastního automatického aktualizátoru. Do logů neukládat zprávy, adresy, tokeny, URL ani názvy souborů. Žádné automatické předávání obsahu třetím stranám.

### B08  ·  Volba nástrojů a přenositelnost

Jediným cílem pro sestavení, testy a distribuci je AMD64. Doporučený cíl Rustu je `x86_64-pc-windows-msvc`. Při výběru překladače, knihoven pro uživatelské rozhraní a nativních závislostí ověřit v dokumentaci možnost podpory Windows ARM64 nebo popsat konkrétní náhradu bez přepisu jádra. Pro ARM64 se nyní nic neimplementuje, nesestavuje ani netestuje. [28]

## Skrytý text a bezpečné citace

> **Povinné pro první verzi** · Uživatel se dozví, co bylo skryto a proč. Při kopírování do jiné aplikace, například do AI asistenta, smí odejít jen text, který mohl zkontrolovat.

Kontrola běží místně, bez AI a bez síťových požadavků vyvolaných obsahem. Platí pro oba účty, včetně citovaných vláken a textů pozvánek. Upozorňuje na způsoby skrytí textu. Z nálezu nelze určit úmysl autora ani vyloučit jiné pokusy o podvržení instrukcí (prompt injection). [30, 31]

### B12  ·  Detekce skrytého HTML obsahu

Převodník podle B06 vyhodnotí dostupné HTML před odstraněním stylů. Zohlední atributy, vložené styly, jednoduchá pravidla pro prvek, třídu a ID i vliv nadřazených prvků. Styly nepřenese do rozhraní. Pro každý skrytý úsek uchová jeho místo, čitelný text a důvody odděleně od běžného obsahu.

- Rozpoznat alespoň atribut `hidden`, `display:none`, `visibility:hidden`, nulovou neprůhlednost, písmo do 1 px včetně, shodnou barvu písma a pozadí, úplné oříznutí a text odsunutý mimo viditelnou plochu. Bílá na bílé musí být zjistitelná i v tmavém režimu.
- Při neúplném vstupu, nevyhodnotitelném stylu ovlivňujícím viditelnost nebo překročení limitu ukázat „Kontrola skrytého obsahu není úplná“. To platí i při převodu HTML do prostého textu před kontrolou. Neověřený úsek automaticky necitovat. Původní zprávu neměnit.

### B13  ·  Detekce neviditelných znaků Unicode

V HTML po dekódování entit i v prostém textu kontrolovat znaky nulové šířky, řídicí znaky směru písma a skryté značky Unicode (Tags). Kontrola zahrne i předmět, zobrazené adresy, odkazy a názvy příloh. U podezřelých sekvencí označit místo a uvést kód znaku, například `U+202E`. [31, 32]

Rozlišit běžné použití ve spojených emoji a v přirozeném písmu. Zachovat jejich význam a čitelnost. Samotná arabština, hebrejština ani platná sekvence emoji nesmí vyvolat varování. V bezpečnostně významných údajích zůstává v platnosti B03.

### B14  ·  Zobrazit skrytý obsah

Nad zprávou v části ovládané klientem uvést počet nálezů a akci „Zobrazit skrytý obsah“ / „Show hidden content“. Běžný skrytý náhled newsletteru označit informačně. U maskovaného textu nebo změny směru v adrese zobrazit výrazné varování s důvodem. Barva sama nestačí.

Po aktivaci otevřít oddělený panel s místem, důvodem a textem každého nálezu. Použít běžnou velikost, kontrastní barvy a viditelné značky řídicích znaků. Odkazy a další obsah zůstanou neaktivní. Panel je dostupný klávesnicí i čtečkou obrazovky. Při změně zprávy nebo účtu jej vyprázdnit.

### B15  ·  Bezpečné kopírování a citování

Ctrl+C, místní nabídka a výběr všeho v těle zprávy předají do schránky Windows jen viditelný prostý text. Stejná pravidla platí pro citaci v odpovědi, odpovědi všem a přeposlání. Vyloučit skryté úseky, původní HTML a neviditelné cíle odkazů. Podezřelé řídicí znaky nahradit viditelnými značkami. Zabránit slepení částí do jiné adresy nebo částky.

Otevření panelu nemění výběr v těle ani citaci. Z panelu lze výslovně kopírovat jen zobrazený prostý text se značkami. Před odesláním znovu ověřit i citaci vloženou serverem podle P03. Skrytý obsah nesmí proniknout do náhledů, vyhledávacího indexu ani logů. Pro offline detail uložit jen oddělený šifrovaný text nálezů a jejich popis podle S01 a U04.

## Čtení bez připojení

> **Po restartu bez sítě** · Uživatel otevře aplikaci ve svém profilu Windows, vybere schránku a přečte si synchronizovanou zprávu nebo program. Vidí čas poslední úspěšné aktualizace a rozsah uložených dat.

### S01  ·  Obsah šifrované kopie

| Oblast | Navržený výchozí rozsah pro každý účet |
| --- | --- |
| Pošta | Posledních 30 dní v Doručené a Odeslané poště. Ukládat hlavičky, bezpečně převedený obsah včetně odkazů a názvy příloh. Nálezy uložit odděleně podle B15. Bez binárních příloh, obrázků a původního HTML. |
| Kalendář | Od 30 dní zpět do 90 dní dopředu včetně dneška. Termín, pásmo, místo, organizátor, účastníci, stav, text a odkaz pro připojení. |
| Hranice | Nejvýše 1 GiB na účet. Přednost má kalendář a nejnovější zprávy. Při dosažení limitu odstranit nejstarší položky kopie a ukázat skutečný rozsah. Na serveru se nic nesmaže. |

### S02  ·  Synchronizace

Po přihlášení nejdřív načíst první stránku aktivní složky a dnešní program, pokud je kalendář povolený. Potom plnit kopii od nejnovějších položek. Ukázat postup a odlišit nedokončenou synchronizaci od prázdné schránky.

Za běhu obnovovat sledované složky obou účtů a viditelnou složku každých 60 s, kalendáře každých 5 minut. Při vstupu do složky, po probuzení nebo návratu sítě vyžádat změny hned. Nabídnout ruční obnovení. Změny sledovat po složkách a časových oknech, načíst všechny stránky, promítnout přesuny a smazání. Při neplatném stavu obnovit dotčený rozsah. [21]

Denně posunout okno, doplnit nové období a vyřadit stará data. Pro nové kalendářové rozmezí obnovit sledování změn. Filtrovaná delta pošty má strop 5 000 zpráv. Při dosažení limitu doplnit stav stránkovaným čtením složky. Při mezeře nehlásit úplnou kopii. [21]

### S03  ·  Výpadky a oprávnění

- Offline režim je jen pro čtení a hledání v místní kopii. Nespouští změny schránky ani frontu pro pozdější odeslání. Při ztrátě spojení zachovat otevřený editor, viditelně označit neuložené změny a zabránit jejich tichému zahození při zavření.
- Při HTTP 429 respektovat `Retry-After`, jinak prodlužovat interval opakování čtení. Nedostupnost sítě odlišit od zamítnutí přístupu. Po známém zamítnutí přístupu k účtu uzamknout jeho kopii do nového ověření. [20, 21]
- Při výpadku nelze zjistit vzdálené odvolání práv. Navržený limit pro pracovní účet je 72 hodin od posledního úspěšného online ověření přístupu ke schránce. Restart lhůtu neobnoví. Správce může lhůtu zkrátit nebo kopii vypnout. Osobní účet tuto lhůtu nemá.

## Účty, oprávnění a místní data

### U01  ·  Přihlášení k Microsoftu bez hesla v aplikaci

Klient používá přímo Microsoft Graph v1.0 a přihlášení Microsoftu. Podporuje osobní účet s funkční schránkou Outlook.com a pracovní či školní účet s Exchange Online ve veřejném cloudu. Aplikace nepoužívá vlastní server pro poštu ani vložené klientské tajemství. [17]

Po prvním testu čtení ověřit systémové přihlášení přes Web Account Manager (WAM) z Rustu. Pro podporované přihlášení v systémovém prohlížeči použít OAuth 2.0 s autorizačním kódem, PKCE S256 a OpenID Connect. Nikdy nezachytávat heslo. Zákaz přístupu neobcházet jiným postupem. [18]

### U02  ·  Jen oprávnění přihlášeného uživatele

> **První test pouze pro čtení** · Pro [samostatnou registraci pilotu](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/SIGNIN.md) stačí delegovaná oprávnění `User.Read`, `Mail.Read` a `Calendars.Read`. Pilot používá systémový prohlížeč, PKCE a relaci v paměti. Tabulka níže platí pro plnou verzi. [18, 19]

| Delegované oprávnění Graph | Důvod a okamžik žádosti |
| --- | --- |
| User.Read | Při přidání účtu ověřit identitu a načíst vlastní profil. |
| Mail.ReadWrite | Při připojení schránky. Umožňuje číst a měnit poštu včetně mazání, spravovat koncepty a hlásit spam. |
| Mail.Send | Odeslání nové zprávy i odpovědi. Vyžádat před prvním odesláním. |
| Calendars.ReadWrite | Při prvním použití kalendáře nebo odpovědi na pozvánku. I odpověď účastníka vyžaduje zápis. |

Při přihlášení v prohlížeči požadovat `openid` a pro obnovu relace `offline_access`. Nevyžadovat aplikační oprávnění ani přístup ke kontaktům, OneDrivu či adresáři organizace. Odmítnutí volitelného oprávnění nebo jedné akce ponechá čtení pošty dostupné. [19]

### U03  ·  Spravované prostředí

Rozlišit „Je potřeba schválení IT“, „Zařízení nesplňuje požadavky“, „Přihlaste se znovu“ a „Schránka není dostupná“. Pokud důvod nelze určit, zobrazit neutrální chybu s ID požadavku. Při výzvě Entra k novému ověření či zákazu přístupu k účtu zastavit jeho požadavky a skrýt obsah, včetně otevřených pohledů. Uzamčení trvá i po restartu bez sítě až do obnovení přístupu. [20]

### Proton Mail přes Bridge

Poskytovatele vybírá uživatel i při vlastní doméně. IMAP a SMTP se připojují pouze k 127.0.0.1 přes STARTTLS nebo implicitní TLS. Před odesláním hesla vygenerovaného v Bridge musí klient ověřit certifikát a jeho shodu s důvěryhodným exportem. Hlavní heslo Protonu klient nikdy nevyžaduje. Jen při výslovné volbě zapamatovat ukládá heslo Bridge pro konkrétní účet do Správce pověření Windows. Vyžadují se U04 a T01 i mezi poskytovateli. Rozsah a přejímací kritéria popisuje [#97](https://github.com/robot1petra/petruv-mail-klient/issues/97).

### U04  ·  Oddělení účtů a klíčů

Vázat relaci, paměť, data i rozpracované akce na identitu účtu a organizace. Samotná adresa účtu nestačí. Přepnutí nesmí změnit odesílatele konceptu. Každá místní kopie má vlastní šifrovací klíč chráněný pro konkrétního uživatele Windows (DPAPI). Šifrovat i indexy, pomocné soubory a záznamy synchronizace. Tokeny patří do systémového úložiště, odděleně od pošty. [23]

Odpojení odstraní klíč, místní data a tokeny pod kontrolou klienta. Na serveru, v účtech Windows ani ve výslovně uložených přílohách nic nemění. Ochrana místní kopie nepokrývá napadení odemčeného profilu Windows.

## Přejímací testy první verze

Každý scénář je podmínkou vydání. Funkce účtů se zkoušejí na Outlook.com i Exchange Online, včetně souběžného přihlášení. Firemní zásady patří do vyhrazeného testovacího tenantu. Níže jsou očekávané výsledky. Stav provedení se eviduje zvlášť.

| Test | Scénář a měřitelný výsledek |
| --- | --- |
| T01 · Účty | Otevřít pracovní odpověď, přepnout na osobní účet a vrátit se. Odesílatel ani adresáti se nezmění. V osobním hledání se neobjeví jediný pracovní výsledek. |
| T02 · Přístup | Ověřit přihlášení s MFA a passkey, schválení IT i podmíněný přístup. Vyhovující zařízení projde, zamítnuté neuvidí data. Zneplatnění relace uzamkne dotčený účet po zjištění zákazu. |
| T03 · Odpověď | Od a Reply-To mají různé domény. Bez potvrzení nelze odeslat. Po dvojkliku a simulovaném výpadku po přijetí žádosti vznikne nejvýše jedna odeslaná zpráva. |
| T04 · Hlášení | Ověřit spam, phishing a opravu klasifikace. Každá akce pošle správný typ jednou. Pouhý přesun nehlásí. Při chybě se nezobrazí úspěch. Ověřit skutečnou složku a firemní směrování. |
| T05 · Obsah | Měřit provoz při synchronizaci, čtení, odpovědi a zobrazení pozvánky. Žádná spojení ani DNS dotazy na cíle z obsahu, ani po vyžádání vloženého obrázku. Při volbě odkazu zkontrolovat doménu z příkladu B03. |
| T06 · Přílohy | Vadný obrázek, překročení limitu a zamítnutí Windows nevedou ke spuštění ani zpřístupnění souboru. Jinou zprávu lze hned otevřít. Přeposlání nepřibalí skrytý obrázek. |
| T07 · Pozvánky | Vyzkoušet všechny tři odpovědi. Každá změní správnou událost bez duplikátu. Samostatný ICS ani text napodobující tlačítko nevyvolá kalendářovou akci. |
| T08 · Schůzky | Pozvat dvě osoby, ověřit účast, změnit čas a schůzku zrušit. Každá změna odpovídá témuž setkání. Ověřit funkční odkaz Teams v týdenní sérii, nepodporovaný kalendář i chybějící odkaz. |
| T09 · Série | Týdenní schůzka v 9.00 zůstane v 9.00 v pásmu série po změně letního času. Posun a zrušení jednotlivého výskytu neovlivní sousední termíny. Celodenní událost nezmění datum. |
| T10 · Offline | Po dokončené synchronizaci odpojit síť a restartovat Windows. V obou účtech ověřit čtení zprávy a kalendáře. V místních souborech, indexech a logu nesmí být testovací text v otevřené podobě. |
| T11 · Úplnost | Ověřit více než 5 000 malých zpráv a posun okna o den. Nesmí chybět zpráva či výskyt v deklarovaném rozsahu. Při zaplnění úložiště ukázat skutečný rozsah. |
| T12 · Obnova | Bez sítě ověřit konec lhůty pracovního účtu i po restartu. Po připojení promítnout vzdálené smazání i změnu času. Odpojit jeden účet a ověřit odstranění jeho klíče i dat bez dopadu na druhý. |
| T13 · Ovládání | Projít odpověď, hlášení a pozvánku pouze klávesnicí se čtečkou obrazovky. Při 200% zvětšení musí zůstat dosažitelné všechny akce a čitelné skutečné adresy. |
| T14 · Platforma | Ověřit instalaci a běh na Windows 11 x64. U zásadních nástrojů a nativních knihoven zkontrolovat záznam o přenositelnosti podle B08. Ověření probíhá bez sestavení pro ARM64. |

**Použitelnost** · Alespoň čtyři z pěti nových uživatelů bez nápovědy odpovědí ze správné schránky, nahlásí spam a naplánují týdenní schůzku do pěti minut celkem. Jakékoli odeslání z chybného účtu blokuje vydání.

## Přejímací testy rozhraní a bezpečnosti

### Rozhraní, jazyk a HTML

| Test | Scénář a měřitelný výsledek |
| --- | --- |
| T15 · Čtečka | Na zprávě s českým textem, citací, odkazem, tabulkou a vloženým obrázkem ověřit pořadí čtení, výběr i kopírování přes více odstavců. Před potvrzením odkazu nesmí žádná forma aktivace otevřít externí aplikaci. Zopakovat síťovou kontrolu T05 i při zobrazení obrázku. |
| T16 · Schránka | V testovacím seznamu s 10 000 zprávami přidat novou položku při posunu, vyhledávání a otevřeném detailu. Výběr zůstane u téže zprávy. Po jejím odstranění se příslušná akce zruší. Při přepnutí účtu se nezobrazí opožděná odpověď z původní schránky. |
| T17 · Přístupnost | Na klávesnici s Předčítáním Windows a poté s NVDA projít poštu, odpověď, hlášení a týdenní kalendář se dvěma překrývajícími se schůzkami. Při 100 %, 150 % a 200 % i ve vysokém kontrastu musí být zjistitelný účet, celé adresy, aktuální výběr, začátky a konce obou schůzek. |
| T18 · Distribuce | Na čistém spravovaném Windows 11 x64 nainstalovat podepsaný balíček a schválené závislosti. Ověřit spuštění, čtení offline, editor i kalendář. Trasováním ověřit, že klient pro tyto operace nevytvoří WebView ani neinicializuje webový renderer. Samostatně zkontrolovat seznam přibalených DLL. |
| T19 · Jazyky | Ověřit české Windows, anglické Windows s českým regionem, slovenštinu s češtinou jako druhým jazykem a oba směry přepnutí parametrem. Po ukončení se ruční volba neukládá. Neplatný parametr nesmí spustit připojení. |
| T20 · HTML ve čtečce | Pro každou změnu převodníku nebo čtečky projít [sadu vzorů](https://github.com/robot1petra/petruv-mail-klient/blob/main/docs/TESTING.md). Uchovat snímky nativního zobrazení včetně spodních částí a stav obsahových kontrol. Výpadek prvku nesmí být schválen pouhým přepsáním očekávaného snímku. |

### Kontrola skrytého obsahu

> **Podmínka vydání** · T21–T24 patří do sady T20. Použít syntetická data. Ověřit české i anglické rozhraní, světlý a tmavý motiv, široké a úzké okno. Snímky doplnit kontrolou skutečného obsahu schránky Windows a výsledné zprávy.

| Test | Scénář a měřitelný výsledek |
| --- | --- |
| T21 · HTML | Mezi dva běžné odstavce vložit jedinečný testovací text postupně každou technikou z B12. Zkusit i bílý text o velikosti 1 px na bílém pozadí rodiče a skrytí třídou. Oba odstavce zůstanou viditelné, panel obsahuje celý testovací text s důvodem. Při nedostupném HTML po předchozím převodu do textu se ukáže omezení kontroly. |
| T22 · Unicode | Vložit U+200B doprostřed adresy, U+202E do názvu přílohy a skrytou sekvenci Tags do těla. Ověřit přesné místo a kódy v HTML s číselnými entitami i v prostém textu. Kontrolní vzorek s českou diakritikou, arabštinou, perským spojováním a rodinným emoji zůstane čitelný bez poplachu. |
| T23 · Odhalení | Klávesnicí otevřít detail dvou skrytých úseků, přečíst oba pomocí Předčítání a zavřít panel. Ověřit správný počet, důvody, neaktivní odkaz, nulový provoz k cílům z obsahu a stejný výsledek offline. Po přepnutí účtu nesmí zůstat žádný dřívější nález. Běžný skrytý náhled newsletteru má informační označení. |
| T24 · Přenos | Před odhalením i po něm zkopírovat vše i výběr přes skrytý úsek klávesnicí a nabídkou. Ověřit prostý text bez HTML, testovacího textu a skrytých řídicích znaků. Totéž ověřit u všech tří citací z B15 v konceptu a v datech pro odeslání. Vrátí-li server skrytý úsek do konceptu, klient odeslání zastaví. |

### Denní kalendář

| Test | Scénář a měřitelný výsledek |
| --- | --- |
| T25 · Spirála | V příkladu K08 otevřít klávesnicí poradu v 9.00 a hovor ve 21.00. Ověřit 15 minut překryvu, stejný program offline a návrat do Týdne bez změny data, účtu či termínů. Ručička se ukáže jen dnes. |

## Zdroje a podklady

Dokumentace ověřena 30. 12. 2026. Odkazy vedou na Microsoft Learn, pokud není uveden jiný vydavatel. U produktových voleb, jako je délka místního uložení, nejde o limity Microsoftu.

### Hlášení a bezpečné zobrazení

- [1] **Hlášení zpráv** · [reportMessage](https://learn.microsoft.com/en-us/graph/api/message-reportmessage?view=graph-rest-1.0)
- [2] **Přesuny** · [move](https://learn.microsoft.com/en-us/graph/api/message-move?view=graph-rest-1.0) · [Systémové složky](https://learn.microsoft.com/en-us/graph/api/resources/mailfolder?view=graph-rest-1.0)
- [3] **Defender** · [Firemní směrování](https://learn.microsoft.com/en-us/defender-office-365/submissions-user-reported-messages-custom-mailbox) · [Analýza hlášení](https://learn.microsoft.com/en-us/defender-office-365/submissions-report-messages-files-to-microsoft)
- [4] **Formát obsahu** · [Načtení zprávy](https://learn.microsoft.com/en-us/graph/api/message-get?view=graph-rest-1.0) · [Načtení události](https://learn.microsoft.com/en-us/graph/api/event-get?view=graph-rest-1.0)
- [5] **OWASP** · [Oddělení textu a aktivního obsahu](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html)
- [6] **Chromium** · [Zobrazení domény a URL](https://chromium.googlesource.com/chromium/src/+/main/docs/security/url_display_guidelines/url_display_guidelines.md)
- [7] **Ochrana odkazů** · [Microsoft Defender Safe Links](https://learn.microsoft.com/en-us/defender-office-365/safe-links-about)
- [8] **Ochrana souborů** · [Windows Attachment Services](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-iattachmentexecute-save)
- [9] **Izolace** · [Bezpečnost Rustu](https://doc.rust-lang.org/stable/reference/behavior-considered-undefined.html) · [unsafe_code](https://doc.rust-lang.org/stable/rustc/lints/listing/allowed-by-default.html#unsafe-code) · [AppContainer](https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation)

### Pošta a kalendář

- [10] **Hledání** · [Parametr $search nad zprávami](https://learn.microsoft.com/en-us/graph/search-query-parameter)
- [11] **Adresáti** · [Odpovědět](https://learn.microsoft.com/en-us/graph/api/message-createreply?view=graph-rest-1.0) · [Odpovědět všem](https://learn.microsoft.com/en-us/graph/api/message-createreplyall?view=graph-rest-1.0)
- [12] **Vložený obsah** · [Zpráva](https://learn.microsoft.com/en-us/graph/api/resources/message?view=graph-rest-1.0) · [Vlastnosti přílohy](https://learn.microsoft.com/en-us/graph/api/resources/fileattachment?view=graph-rest-1.0) · [Stažení dat](https://learn.microsoft.com/en-us/graph/api/attachment-get?view=graph-rest-1.0)
- [13] **Odeslání** · [Koncept](https://learn.microsoft.com/en-us/graph/api/user-post-messages?view=graph-rest-1.0) · [Odeslání](https://learn.microsoft.com/en-us/graph/api/message-send?view=graph-rest-1.0) · [Stav 202](https://learn.microsoft.com/en-us/graph/api/user-sendmail?view=graph-rest-1.0) · [Stabilní ID](https://learn.microsoft.com/en-us/graph/outlook-immutable-id)
- [14] **Zobrazení** · [Kalendář v časovém rozmezí](https://learn.microsoft.com/en-us/graph/api/calendar-list-calendarview?view=graph-rest-1.0)
- [15] **Pozvánky** · [Vazba na událost](https://learn.microsoft.com/en-us/graph/api/resources/eventmessage?view=graph-rest-1.0) · [Přijetí](https://learn.microsoft.com/en-us/graph/api/event-accept?view=graph-rest-1.0) · [Předběžně](https://learn.microsoft.com/en-us/graph/api/event-tentativelyaccept?view=graph-rest-1.0) · [Odmítnutí](https://learn.microsoft.com/en-us/graph/api/event-decline?view=graph-rest-1.0)
- [16] **Události** · [Vytvoření](https://learn.microsoft.com/en-us/graph/api/calendar-post-events?view=graph-rest-1.0) · [Vlastnosti události](https://learn.microsoft.com/en-us/graph/api/resources/event?view=graph-rest-1.0) · [Stavy účasti](https://learn.microsoft.com/en-us/graph/api/resources/responsestatus?view=graph-rest-1.0)

### Účty, oprávnění a data

- [17] **Typy účtů** · [Microsoft identity platform](https://learn.microsoft.com/en-us/entra/identity-platform/v2-supported-account-types) · [Uživatelé Graphu](https://learn.microsoft.com/en-us/graph/users-you-can-reach)
- [18] **Přihlášení** · [Windows a WAM](https://learn.microsoft.com/en-us/windows/apps/develop/security/) · [OAuth a PKCE](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow)
- [19] **Oprávnění** · [Microsoft Graph](https://learn.microsoft.com/en-us/graph/permissions-reference) · [Vlastní profil](https://learn.microsoft.com/en-us/graph/api/user-get?view=graph-rest-1.0) · [OpenID Connect](https://learn.microsoft.com/en-us/entra/identity-platform/scopes-oidc)
- [20] **Firemní přístup** · [Souhlas s aplikací](https://learn.microsoft.com/en-us/entra/identity/enterprise-apps/manage-app-consent-policies) · [Výzva k ověření](https://learn.microsoft.com/en-us/entra/identity-platform/claims-challenge)
- [21] **Synchronizace** · [Pošta](https://learn.microsoft.com/en-us/graph/delta-query-messages) · [Kalendář](https://learn.microsoft.com/en-us/graph/delta-query-events) · [Limity požadavků](https://learn.microsoft.com/en-us/graph/throttling)
- [22] **Nahrávání** · [Malé přílohy](https://learn.microsoft.com/en-us/graph/api/message-post-attachments?view=graph-rest-1.0) · [Nahrávací relace](https://learn.microsoft.com/en-us/graph/api/attachment-createuploadsession?view=graph-rest-1.0)
- [23] **Místní klíče** · [Windows Data Protection API](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)

### Organizování schůzek

- [24] **Organizátor** · [Aktualizace](https://learn.microsoft.com/en-us/graph/api/event-update?view=graph-rest-1.0) · [Zrušení schůzky](https://learn.microsoft.com/en-us/graph/api/event-cancel?view=graph-rest-1.0)
- [25] **Volné časy** · [Dostupnost funkce getSchedule](https://learn.microsoft.com/en-us/graph/api/calendar-getschedule?view=graph-rest-1.0)
- [26] **Teams** · [Vytvoření online schůzky](https://learn.microsoft.com/en-us/graph/outlook-calendar-online-meetings) · [Možnosti kalendáře](https://learn.microsoft.com/en-us/graph/api/resources/calendar?view=graph-rest-1.0)
- [27] **Opakování** · [Vzory sérií](https://learn.microsoft.com/en-us/graph/outlook-schedule-recurring-events) · [Platnost série](https://learn.microsoft.com/en-us/graph/api/resources/recurrencerange?view=graph-rest-1.0) · [Výskyty](https://learn.microsoft.com/en-us/graph/api/event-list-instances?view=graph-rest-1.0)

### Platforma a inspirace

- [28] **Windows x64** · [Rust a cíle MSVC](https://doc.rust-lang.org/rustc/platform-support/windows-msvc.html) · [Microsoft a označení x64](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/x64-architecture)
- [29] **Spirála dne** · [Nautilus Omnibus](https://nautilus-omnibus.web.app/) · [Tomáš Baránek o principu spirály](https://www.lifehacky.cz/jak-jsem-naucil-lepe-planovat-aneb-kdyz-vam-hlava-nebere-seznamy/)

### Skrytý obsah

- [30] **Microsoft Defender** · [Skryté instrukce v elektronické poště](https://learn.microsoft.com/en-us/defender-office-365/step-by-step-guides/prompt-injection-protection-defender-for-office-365)
- [31] **OWASP** · [Ochrana před prompt injection a neviditelnými znaky](https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html)
- [32] **Unicode** · [Směr písma](https://www.unicode.org/reports/tr9/) · [Znaky nulové šířky a emoji](https://unicode.org/reports/tr14/)
