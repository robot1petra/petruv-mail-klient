# Pošta a kalendář pro Windows 11 · Fluent

**DESIGN.md · revize 2 · 30. 12. 2026**  
**Cíl** Rust · Windows Reactor · WinUI 3 · Windows 11 x64 · čeština a angličtina podle J01  
**Vizuální předloha** `posta-winui-reactor.html` → první varianta **Fluent** (`data-variant="Fluent"`, `.mw.fluent`).

Tento soubor je zadání pro implementaci GUI v Codexu. Popisuje jednu výslednou aplikaci. Přepínač variant, ukázková data, simulaci výpadku a tlačítko pro návrat do stavu po spuštění ponech jen v testovacím prostředí. K sestavení aplikace není potřeba HTML předloha.

**Kde začít v Codexu** Pro první sestavení použij postup v § 11. Vzhled a rozměry jsou v § 2–4, interakce v § 5–8, vazby na WinUI a stav aplikace v § 9 a ovládání klávesnicí v § 10.

## 1. Co musí být zřejmé na první pohled

Uživatel vždy pozná, **ve které schránce pracuje**, **kterou zprávu otevřel** a **kam odejde odpověď**. V širokém okně zůstávají při čtení viditelné složky i okolní zprávy. Největší souvislou světlou nebo tmavou plochou je čtečka. Hlavní příkaz pozná podle výrazné výplně. Ostatní akce používají klidné pozadí a jasné popisky.

| Úloha | Nejkratší cesta | Podmínka převzetí |
| --- | --- | --- |
| Odpovědět | Otevřený detail → **Odpovědět** | Jedna akce otevře editor s fokusem v těle odpovědi. |
| Nahlásit spam | Štít v řádku → **Spam** → **Nahlásit** | Nejvýše tři volby včetně potvrzení. Zpráva se neotevře ani neoznačí jako přečtená. |
| Zjistit dnešní program | **Kalendář** | Jedna akce otevře sedmidenní Agendu od dneška ve stejném účtu. |
| Zkontrolovat identitu | Titulek okna, hlavička zprávy, pole **Od** | Účet je rozpoznatelný i v úzkém okně. Úplná skutečná adresa odesílatele je v detailu čitelná i při 200 %. |

### Závaznost a hranice

- Vycházej z `PRD-Posta-a-kalendar-M365.md` v0.2 a z technického návrhu `PRD-navrh-GUI-Windows.md`. Tento dokument určuje podobu první varianty a pro její implementaci volí Windows Reactor s WinUI 3. Při rozporu má přednost ochrana dat a produktové zadání.
- Rozměry, zkratky, české texty a volba konkrétních ovládacích prvků níže jsou výchozí rozhodnutí tohoto návrhu. Limity označené v PRD jako navržené přebírej z konfigurace nebo ze stavu služby. Nezakóduj je do šablon.
- Jediné hlavní okno, dva souběžně přihlášené typy účtů Microsoft, vždy jeden aktivní účet. Oddělená pošta a primární kalendář každého účtu. Vynech sjednocenou schránku, stálý panel dnešního programu, spodní čtečku, výběr více zpráv i další varianty vzhledu.
- Nativní prvky WinUI 3 pro všechny obrazovky. Žádné WebView, vykreslování e-mailu v prohlížeči, vzdálené fonty ani UI načítané ze zpráv. Přihlášení svěř systémovému zprostředkovateli nebo externímu prohlížeči. Aplikace nesbírá přihlašovací údaje.
- Cílem sestavení je `x86_64-pc-windows-msvc`. Uchovej přenositelnost jádra a zapiš cestu k případné podpoře ARM64 podle B08. Tato etapa nevyžaduje sestavení pro ARM64.

## 2. První snímek a anatomie okna

**Po přihlášení nebo studeném startu** otevři Poštu a Doručenou aktivního účtu. Načti seznam bez vybrané zprávy. Vpravo vycentruj malou ikonu otevřené obálky, text **Vyberte zprávu** a větu „Zde si ji můžete přečíst a odpovědět na ni.“ Příkazy zprávy v tomto stavu skryj. Fokus prvního řádku nesmí načíst tělo. V úzkém okně ukaž pouze seznam.

**Referenční snímek po ručním výběru** pořizuj při 1280 × 800 efektivních pixelech, měřítku textu 100 % a světlém motivu. Pracovní účet `alex@studio.example`, Doručená, skupina Dnes. Po ručním výběru prvního řádku je ve čtečce zpráva **Porada ve čtvrtek** od Jany Malé, `jana.mala@studio.example`, čas 10:42. Řádek je vybraný a zpráva je přečtená. Pod textem leží příloha **Program porady.pdf** (184 kB), pak dvojice tlačítek. Další zpráva je nepřečtená. V řádku je Mzdová účtárna, **Ověření čísla účtu**, 09:36 a náhled „Prosíme o kontrolu údajů ještě dnes.“ Po přepnutí zobrazení adres se na místě náhledu objeví `mzdy@externi.example`. Tyto hodnoty patří pouze do lokálních testovacích dat.

### Vrstvy hlavního okna shora dolů

| Oblast | Obsah zleva doprava | Výchozí velikost v DIP |
| --- | --- | --- |
| Titulkový pruh | Značka obálky, „Pošta a kalendář“, hledání, účet, systémové ovládání okna | Cílově 51 na výšku. Hledání 32, šířka nejvýše 365. Iniciály účtu 29. |
| Globální příkazy | Sbalit složky, **Pošta**, **Kalendář**, pružná mezera, **Nová zpráva**, Synchronizace, Zobrazení | Přibližně 44, okraje 12, mezery 8. Aktivní sekci podtrhni akcentem o tloušťce 3. |
| Oznámení účtu | Podle potřeby jeden pruh s nejdůležitějším stavem a dostupnou nápravou | Automatická výška, text se zalamuje. Skrytý pruh nezabírá místo. |
| Pracovní plocha | Navigace na pozadí okna, vedle ní společná plocha seznamu a detailu | Veškerá zbývající výška. Oddělený posun složek, seznamu a obsahu čtečky. |
| Stavový řádek | Stav spojení, čas poslední úspěšné aktualizace, počet nepřečtených v Doručené, vpravo Microsoft 365 nebo Outlook.com | Cílově 30. Při nedostatku místa nejdřív vypusť počet a název služby. |

Výšky jsou cílové při běžném písmu. V kořenové mřížce použij řádky `Auto / Auto / Auto / * / Auto`. Výška titulku musí respektovat systémová tlačítka. Zachovej volnou plochu k tažení, dvojklik na titulek, systémové menu a přichycení okna. Ovládání minimalizace, maximalizace a zavření přenech Windows.

**Účet** ukazuje iniciály, typ „Pracovní“ nebo „Osobní“, úplnou adresu a šipku. Nabídka ukáže všechny účty s adresou a stavem, zaškrtne aktivní účet a zpřístupní přidání, nové ověření a odpojení. Před odpojením potvrď konkrétní účet a vysvětli odstranění jeho místní kopie.

**Zobrazení** obsahuje výlučný výběr Podle systému (výchozí), Světlý motiv, Tmavý motiv. V poště přidej přepínače Náhled textu v seznamu (zapnuto), Celá adresa v seznamu (vypnuto) a Iniciály odesílatelů (zapnuto). Adresa má na třetím řádku přednost před náhledem. Její vypnutí obnoví předchozí preferenci náhledu. Změny aplikuj bez ztráty výběru nebo rozepsaného textu.

## 3. Rozvržení při změně velikosti

Počítej v efektivních pixelech WinUI (DIP). `W` je skutečná šířka klientské plochy. Měřítko displeje znovu nenásob. Návrhové zlomy vycházejí z makety. Pokud se při větším textu prvky nevejdou, přejdi na užší režim dříve.

| Šířka W | Složky N | Rozložení |
| --- | ---: | --- |
| 886 a více | 182 | Plné názvy složek, seznam a čtečka. Ruční sbalení na 56. |
| 780–885 | 155 | Zúžená navigace s názvy. Ruční sbalení na 56. |
| 681–779 | 56 | Pruh ikon. Rozbalená navigace dočasně překryje obsah. |
| 466–680 | 0 | Hledání pod titulkem, složky v překryvné nabídce. Vždy jedna stránka seznamu, detailu nebo editoru. |
| 465 a méně | 0 | Zkrať název aplikace, skryj iniciály účtu, hledání ponech pod titulkem. Novou zprávu zastup ikonou, vedlejší volby přesuň do nabídky. Zachovej přímý přístup ke kalendáři, účtu a nové zprávě. |

Pro současný seznam a čtečku rezervuj 10 DIP na pravý okraj a obrys. `A = W − N − 10`. Šířka seznamu `L = clamp(round(0,37 × A), min, max)`, kde `clamp` omezí první argument na uvedený interval. Pro W ≥ 886 použij 253–385, jinak 230–310. Mezi seznamem a čtečkou je jediná dělicí čára. Šířka čtečky `R = A − L − 1`.

| W | N | L | R | Kontrola při výchozím textu |
| ---: | ---: | ---: | ---: | --- |
| 1280 | 182 | 385 | 702 | Plné rozložení se třemi sloupci. |
| 1024 | 182 | 308 | 523 | Iniciály i náhled zůstávají. |
| 800 | 155 | 235 | 399 | Iniciály v seznamu ustoupí textu. |
| 720 | 56 | 242 | 411 | Pouze ikony složek a jejich přístupné názvy. |
| 680 | 0 | — | — | Jeden pohled s okraji 6 na obou stranách. |

- V jednostránkovém režimu měř `L` nebo `R` podle skutečné šířky zobrazeného panelu. Při `L < 284` skryj iniciály řádků. Při `R < 390` přesuň odstranění do nabídky **Další akce**. Při `R < 311` tam přesuň také archivaci a vynech iniciály v hlavičce čtečky. **Odpovědět** zůstane dostupné jednou akcí.
- Ve zúženém titulku zachovej typ účtu a jednoznačné označení. Pokud se adresa nevejde, zobraz ji na samostatném řádku pod titulkem. Samotné iniciály dvou účtů stejné osoby nestačí.
- Při zúžení ponech vpředu editor, jinak otevřený detail, jinak seznam. **Zpět** obnoví dotaz, filtr, řazení, první viditelný klíč s posunem a fokus. Rozšíření obnoví vedlejší sloupce. Při návratu z editoru uplatni pravidla § 6.1. Změna velikosti nikdy neotevírá zprávu a neodesílá požadavek na změnu stavu přečtení.
- Při malé výšce posouvej obsah pod příkazovou lištou. Svislý posun musí zpřístupnit i poslední tlačítko při 200 %. Vodorovný posun vyhraď obsahu široké tabulky a časové osy týdne.

## 4. Vizuální pravidla Fluent

Vycházej z nativního vzhledu Windows 11. Použij systémové prostředky motivu a ovládací prvky WinUI s jejich stavy pro ukazatel, stisk, zákaz a fokus. Mica patří pouze na pozadí hlavního okna, pokud ji systém povolí. Při vypnuté průhlednosti použij neprůhlednou plochu. Seznam a čtečka tvoří jediný panel s jemným obrysem a společnými vnějšími rohy. Mezi zprávami nejsou mezery pro samostatné karty ani stíny.

### Barevné role

Hodnoty slouží jako reference při porovnání s maketou. V produkci má přednost motiv Windows, uživatelský akcent, čitelnost a kontrastní režim. Názvy v prvním sloupci jsou role aplikace.

| Role | Světlý | Tmavý | Použití |
| --- | --- | --- | --- |
| `window` | `#EFF3F9` | `#202327` | Okolí pracovní plochy a složky při nedostupné Mice |
| `surface` | `#FFFFFF` | `#282828` | Čtečka, editor a obsah dialogu |
| `subtle` | `#F8F9FB` | `#252527` | Seznam a druhotné plochy |
| `text` | `#1B1B1B` | `#F5F5F5` | Odesílatel, předmět a text |
| `muted` | `#595E66` | `#C6C7CB` | Časy, příjemci a popisky |
| `divider` | `#E3E5E9` | `#414143` | Jemné oddělení oblastí |
| `accent` | `#0067C0` | `#60CDFF` | Příklad systémového akcentu pro výběr, odkaz a hlavní akci |
| `warning` | `#FFF3E3` | `#392C22` | Referenční pozadí varování s ikonou a textem |

Při výběru řádku použij slabé tónování plochy akcentem (v předloze přibližně 9 %) a proužek 3 DIP. Najetí pouze jemně zvýrazní pozadí. Viditelný systémový rámeček klávesnicového fokusu musí zůstat odlišitelný od obou stavů. V kontrastním režimu přepni na systémové barvy textu, pozadí a výběru. Význam zachovej také tvarem, názvem nebo ikonou.

### Typografie a rytmus

- Systémové písmo Segoe UI Variable, záloha Segoe UI. Metadata a popisky skupin 12, ovládání a běžný text 14, nadpis složky 18 Semibold, předmět zprávy 21 Semibold. Tělo zprávy má při velikosti 14 cílovou výšku řádku 22 a mezi odstavci asi 11 DIP.
- Základní mezery 4, 8, 12, 16 a 24 DIP. Zaoblení běžných tlačítek 4, společného panelu 8. Obrys a dělicí čára 1. Skupiny odděluj volným místem.
- Ikony z nativních zdrojů Fluent, zpravidla 16 DIP, důležité ikony 20. Běžná plocha zásahu alespoň 32 × 32, při cíleném dotykovém ovládání 44 × 44. Ikonové tlačítko má lokalizovaný přístupný název a nápovědu. Písmena v kolečku jsou lokálně vytvořené iniciály. Nestahuj profilové fotografie.
- V editoru přebírá hlavní akcent **Odeslat**, v potvrzení rozhodující akce dialogu. Na jedné liště je nanejvýš jedno tlačítko s plnou akcentní výplní. Nebezpečné akce vyžadují slovní popis důsledku.

## 5. Pošta

### 5.1 Složky, hledání a seznam

1. V sekci **Složky** zobraz v tomto pořadí Doručená, Koncepty, Odeslaná, Archiv, Nevyžádaná, Odstraněná. Pod tenkou linku dej **Moje složky** s existujícími složkami účtu. Každý řádek má ikonu, jméno a podle dostupnosti počet nepřečtených. U Konceptů ukaž počet konceptů. Výška alespoň 36. Vybraná složka má světlou výplň, proužek, výraznější jméno a akcentní ikonu. Vespod je **Synchronizovat** se stejnou akcí jako v globální liště.
2. **Hledat v účtu** prohledává odesílatele, předmět a obsah ve všech dostupných složkách aktivního účtu. Zobraz rozsah, dotaz a křížek pro návrat do původní složky. Online po dosažení 1 000 výsledků vyžádej přesnější dotaz. Offline uveď rozsah místní kopie. Odliš „Žádné výsledky“ od „Hledání se nezdařilo“ s akcí **Zkusit znovu**.
3. Záhlaví seznamu má minimálně 50 DIP, vlevo název složky nebo „Výsledky hledání“, vpravo přepínač **Jen nepřečtené** a řazení. Aktivní filtr musí být vidět a jít vypnout jednou akcí. Výchozí řazení je od nejnovějších, skupiny **Dnes**, **Včera**, dále místní datum. Při shodném čase používej stabilní druhý klíč.
4. Načítej po 50 zprávách a další stránku vyžádej při přiblížení ke konci, jednou pro daný pokračovací token. Při chybě další stránky ponech řádky a pod nimi **Načíst další**. Prototypové stránkování po několika položkách do klienta nepřenášej. Příchod nové zprávy při čtení zachová první viditelný klíč i jeho posun. Na začátku seznamu může přibýt rovnou.
5. Řádek má vlevo místo pro bod nepřečtení, iniciály 32 DIP a textový sloupec. Nahoře jméno a čas zarovnaný vpravo, dále předmět s případnou sponkou nebo ikonou pozvánky, dole jeden řádek náhledu. Použij přibližně 9 DIP svisle a 13 DIP zleva. V Odeslané a v Konceptech uváděj „Komu · příjemce“. Otevření konceptu vede do editoru. Čas a štít mají vlastní místo. Zkrať dlouhý náhled výpustkou. Při volbě celé adresy zalamuj adresu a dovol vyšší řádek.
6. Nepřečtené odliš bodem, vyšší váhou písma a přístupným stavem. Výběr označuje otevřenou zprávu. Hlavní plocha řádku **Otevřít** a trvale viditelný štít **Nahlásit** jsou dvě sourozenecké akce. Štít nepropustí aktivaci do řádku. Uživatel jej musí najít i bez najetí myší.

### 5.2 Čtečka

**Pevná lišta** má společnou základní linii se záhlavím seznamu a minimální výšku 50 DIP. Vlevo **Odpovědět** s akcentní šipkou, oddělovač, Archivovat, Odstranit, Nahlásit, Další akce. Vpravo **Zavřít zprávu**, v jednostránkovém režimu **Zpět na seznam** vlevo. Do nabídky dalších akcí patří Odpovědět všem, Přeposlat, Přesunout do, Označit jako přečtené nebo nepřečtené a příkazy přesunuté kvůli šířce. Odstranění přesouvá do koše. Trvalé smazání nenabízej.

**Posuvný obsah** začíná přibližně 21 DIP pod lištou. Boční odsazení je 5 % šířky detailu, nejméně 14 a nejvýše 26 DIP. Bloky odděl 16 DIP v následujícím pořadí.

1. Celý předmět s možností zalomení, při absenci „(bez předmětu)“.
2. Iniciály 40, jméno, datum a čas. Na vlastním řádku úplná adresa **Od** se zvýrazněnou doménou, případný další skutečný odesílatel, **Komu**, rozbalitelná **Kopie**. Adresu lze vybrat a kopírovat. Zviditelni řídicí znaky měnící směr zápisu. U dlouhé adresy přesuň čas pod jméno.
3. U ověřeného příznaku externího odesílatele zobraz samostatný varovný pruh „Odesílatel je mimo organizaci. Zkontrolujte doménu externi.example.“ Doménu dosaď ze skutečné adresy. Při neznámém původu neoznačuj zprávu jako důvěryhodnou.
4. U platné pozvánky následuje blok události podle § 7. Poté přichází bezpečně převedené tělo, přílohy a na konci obrysová tlačítka **Odpovědět** a **Přeposlat**. Spodní tlačítka používají shodné příkazy jako horní lišta.

Zprávu označ online jako přečtenou po výslovném otevření a zobrazení obsahu. U žádosti o potvrzení přečtení ponech ruční změnu stavu a žádné potvrzení automaticky neodesílej. Pokud aktivní filtr skryje právě přečtený řádek, ponech jeho detail a po návratu obnov fokus na nejbližší existující řádek. Po přesunu, odstranění nebo vzdáleném zániku položky vyprázdni čtečku. Sousední zprávu automaticky neotvírej.

### 5.3 Obsah, odkazy a soubory · B01–B06

| Vstup | Chování GUI |
| --- | --- |
| Text, důraz, seznamy a citace | Přijmi pouze ověřený model bloků z izolovaného převodníku. Skládej nativní odstavce s výběrem a kopírováním. Citace má odsazení a svislou linku. Cizí styly, HTML, XAML a RTF se nepředávají prvkům UI. |
| Tabulka | Malá nativní mřížka se záhlavími. V úzkém okně připusť posun uvnitř tabulky, případně převeď buňky na čitelné dvojice záhlaví a hodnoty. Při kopírování zachovej pořadí řádků. |
| Nepodporovaný obsah | Zkus uložený text nebo prostý text z Graphu. Bez textu zachovej hlavičku, důvod, archivaci a hlášení podle dostupnosti. U zprávy tvořené obrázky vysvětli, že text může chybět. |
| Vzdálený obrázek | Ponech „Externí obrázek zablokován“. Žádné automatické externí načtení, DNS, HTTP, SMB, náhled URL, SVG ani datové URL. Platí také pro náhled řádku, koncept, citaci, kalendář a upozornění. |
| Vložený obrázek | **Zobrazit vložené obrázky** zpřístupní jen jednoznačná `cid:` téže zprávy a účtu z Graphu. Až po izolovaném ověření JPEG nebo PNG a limitů B06 přijmi ověřené pixely. Po zavření detailu souhlas zaniká. Offline ponech zástupné místo. |
| Odkaz a připojení ke schůzce | Před otevřením mimo tělo zobraz úplný cíl, hostitele, zvýrazněnou registrovatelnou doménu a u mezinárodního jména také ASCII podobu. Pro `login.microsoft.com.example.org` zvýrazni **example.org**. Po potvrzení otevři jen platné HTTPS bez přihlašovacích údajů ve výchozím prohlížeči. Zachovej Safe Links. Ostatní schémata, místní cesty a UNC jsou neaktivní. |
| Běžná příloha | Zobraz bezpečný název, skutečnou koncovku, velikost a **Uložit jako**. Žádné automatické stažení, spuštění nebo náhled. Povol PDF, TXT, JPEG, PNG, DOCX, XLSX a PPTX do 25 MiB podle B04. Rozpor typu, nebezpečný název a zamítnutí či chybu Windows Attachment Services oznam s důvodem. Soubor v takovém případě nezpřístupni. Po úspěchu nabídni **Zobrazit ve složce**. |

Veškeré adresy, skutečné akční prvky, varování a potvrzení kreslí aplikace mimo obsah. Imitace tlačítka v textu zprávy je pouze text. Žádná uživatelská volba nevypne ochranu pro budoucí zprávy.

## 6. Psaní a hlášení

### 6.1 Editor na místě čtečky · P02–P03

**Nová zpráva** nahradí obsah detailu editorem a nastaví fokus na **Komu**. Odpověď nastaví fokus na začátek těla nad viditelnou citaci. Přeposlání začíná prázdným polem Komu. Zachovej kontext seznamu a předchozí detail pro návrat.

Shora zobraz název akce a **Zavřít a uložit koncept**, pevnou adresu **Od**, **Komu**, rozbalovací **Kopie a skrytá kopie**, **Předmět**, víceřádkové pole **Zpráva**, přiložené soubory a jejich stav. Dole umísti **Odeslat**, Přiložit soubor, Uložit koncept, Zahodit koncept a text o uložení. Popisky zůstanou viditelné i po vyplnění. Zprávu edituj jako prostý text. Při vložení zachovej text bez formátování.

| Volba | Pravidlo |
| --- | --- |
| Odpovědět | Použij Reply-To, jinak Od. Vedle odlišné odpovědní adresy ukaž původní adresu. Jiná doména nebo více adres v Reply-To vyžadují výslovné potvrzení před odesláním. Při změně adres kontrolu zopakuj. |
| Odpovědět všem | Zahrň i původní Komu a Kopie. Odeber vlastní známé adresy a duplicity. Původní skryté adresáty nikdy nepřenášej. |
| Přeposlat | Vlož jen viditelnou textovou citaci. Upozorni, že přílohy a vložené obrázky musí uživatel přidat sám. |
| Přiložit soubor | Zobraz název, velikost, průběh a **Odebrat**. Navržený limit před kódováním je 10 MiB za zprávu nebo nižší limit schránky. Nedokončený přenos blokuje odeslání. |

- Ukládání konceptu do schránky zahaj nejpozději 5 sekund po poslední změně. Rozliš **Neuloženo**, **Ukládám**, **Uloženo**. Potvrzení starší revize nesmí vydávat novější text za uložený. Při konfliktu zachovej obě verze k porovnání.
- Při zavírání neuloženého editoru nabídni **Uložit koncept**, **Zahodit** a **Pokračovat v psaní**. Při nedostupném ukládání vysvětli důvod. Výchozí volba zachová práci. Stejná ochrana platí pro novou zprávu přes otevřený editor, přechod na jiný řádek a zavření okna.
- Odeslání vyžaduje platné adresáty, hotové přílohy a platné oprávnění. Před prvním odesláním vyžádej `Mail.Send`. Porovnej skutečné adresáty včetně skryté kopie, text, citace a přílohy s viditelným stavem editoru. Při rozdílu zastav akci, ukaž rozdíly a umožni návrat k úpravě. To platí i pro koncept z jiného klienta.
- Při potvrzení zafixuj revizi a zablokuj opakované odeslání myší i klávesnicí. Po HTTP 202 zobraz **Přijato k odeslání**. Při výpadku ověř Koncepty a Odeslanou podle stabilního ID. Nejasný výsledek má text **Odeslání se nepodařilo ověřit** a akci **Ověřit stav**. Automaticky neopakuj odeslání.

### 6.2 Štít v seznamu a detailu · H01–H03

Ve způsobilém řádku otevři nabídku **Spam**, **Phishing**, **Jen přesunout**. V Nevyžádané nabídni **Není spam** a **Přesunout do Doručené**. V Odeslané hlášení deaktivuj. V Konceptech je na tomto místě **Zahodit koncept** s potvrzením. Řádek i detail volají stejný příkaz s explicitní identitou zprávy.

> **Nahlásit phishing?**
>
> K analýze může být předána celá zpráva včetně příloh. Pro přesun bez hlášení zvolte „Jen přesunout“.

Pod nadpisem zobraz aktivní účet, úplnou adresu odesílatele a předmět. U spamu změň nadpis na **Nahlásit spam?**. Použij jeden nativní dialog s tlačítky **Nahlásit**, **Jen přesunout**, **Zrušit**. Výchozí je **Zrušit**. Escape a zavření bez potvrzení nic nemění. Oprava klasifikace neodvolává dřívější předání dat.

- Při hlášení odešli přes jádro jednu zvolenou akci s žádostí o přesun. **Jen přesunout** vyvolá pouze přesun. Nevytvářej přeposlanou kopii, automatické blokování ani trvalé smazání.
- Po úspěchu ukaž **Hlášení přijato**. Skutečnou cílovou složku zobraz až po ověření. Při odmítnutí ukaž **Zprávu se nepodařilo nahlásit** s oddělenou možností přesunu. Při výpadku ukaž **Výsledek hlášení neznámý** bez automatického opakování. Pokud organizace vyžaduje ověřenou cestu hlášení, respektuj její dostupnost ze služby.
- Pokud cíl zmizí, změní se jeho způsobilost nebo účet ztratí přístup, dialog zneplatni. Příchod nového řádku nad cílem sám o sobě cíl nezmění.

## 7. Kalendář ve stejném okně · K01–K07

Ponech titulek, aktivní účet, přepínač **Pošta / Kalendář**, synchronizaci, Zobrazení a stavový řádek. Skryj hledání pošty a navigaci složek. Kalendář zabere celou pracovní plochu. V jeho záhlaví jsou **Dnes**, Předchozí, Další, rozsah dat, **Agenda / Týden** a hlavní akce **Nová událost**. Po návratu do pošty obnov její stav včetně rozpracovaného editoru.

| Pohled | Rozvržení a chování |
| --- | --- |
| Agenda | Sedm dní od dneška při vstupu z Pošty. Skupiny podle místního data, vlevo čas od–do nebo „Celý den“, uprostřed název a místo, vpravo slovní stav účasti. Dny bez událostí označ „Bez událostí“. Předchozí a Další posunou interval o sedm dní. |
| Týden | Pondělí až neděle, pevné popisky dní, samostatný pás celodenních událostí, časová osa přepočtená do pásma zařízení. Překryvy umísti vedle sebe. Při nedostatku šířky posouvej dny vodorovně, zachovej dostupnou Agendu. Každý výskyt je samostatně dosažitelný klávesnicí. |
| Detail | Ve volném prostoru vpravo, v úzkém okně přes celou pracovní plochu se Zpět. Ukaž vlastní účet, organizátora s adresou, termín, pásmo, místo, účast a bezpečně zobrazený popis. Přesunuté výjimky použij podle skutečného termínu. Zrušení označ textem a zakaž odpověď. |
| Pozvánka | Stejný blok v poště a v kalendáři pro ověřenou událost téhož účtu. **Přijmout**, **Předběžně**, **Odmítnout** a věta „Odpověď obdrží organizátor.“ Před odesláním ověř platnost a rozsah. Změněný termín vyžaduje novou volbu. Obnov obě zobrazení bez vytvoření kopie. Samostatný ICS nemá kalendářové akce. |

### Formulář události

- Ukaž organizátora, název, začátek, konec, pásmo, Celý den, místo, poznámku, připomínku, opakování a pole pro povinné a nepovinné účastníky. Událost lze založit i bez účastníků. Vyžaduj název a konec po začátku. Celodenní událost zachovává kalendářní datum. Nejednoznačný místní čas vyžaduje výběr posunu, neexistující čas opravu. V detailu ukaž i odlišné původní pásmo.
- Připomínka má volby Vypnuto, 5, 15, 30 nebo 60 minut. Výchozí hodnota nové události je 15 minut. U existující převezmi stav služby.
- Po přidání prvního účastníka změň **Uložit** na **Odeslat pozvánku**. Zkontroluj úplné adresy, odstraň duplicity, upozorni na kolizi ve vlastním kalendáři a před odesláním ukaž účet, čas s pásmem a seznam příjemců. Psaní do formuláře nic nerozesílá. Odeslání vytváří jednu událost, bez dalšího e-mailu s ICS. Případná obnova používá původní identifikátor operace.
- Nabídni opakování denně, týdně s dny, měsíčně podle data nebo ročně, interval a konec datem, počtem nebo bez omezení. Ukaž až tři příští termíny v pásmu série. Při změně, odpovědi a rušení jasně rozliš **Tento výskyt** a **Celá série**. Pro výskyt vyžaduj jeho ID. Varuj při zásahu do výjimek série.
- **Přidat Teams** povol podle podpory `teamsForBusiness`. Po aktivaci zachovej odkaz. Chybějící odkaz řeš obnovou stejné události. Bez podpory nabídni vložení vlastního HTTPS odkazu. **Připojit se** používá stejné potvrzení cíle jako odkazy ve zprávách.
- Organizátor vidí skutečné odpovědi účastníků, rozdíly před **Odeslat změnu** a potvrzení před **Zrušit schůzku** s volitelným vzkazem. U souběžné úpravy zastav zápis a ukaž aktuální verzi. Vlastní událost bez účastníků lze po potvrzení smazat. Pozvaný uživatel mění jen svou účast.

## 8. Účty, dostupnost a chyby · U01–U04, S01–S03

Stav vyhodnocuj pro každý účet zvlášť. Zákaz přístupu má přednost před jakýmkoli dříve otevřeným obsahem. Zachovej práci s druhým účtem. Hlášení účtu patří pod globální lištu, chyby formuláře k příslušnému poli, chyba jedné přílohy k danému souboru.

| Stav | Co uživatel uvidí | Dostupná akce |
| --- | --- | --- |
| Bez účtu | „Připojte účet Microsoft“ a vysvětlení pro Outlook.com a Microsoft 365 | **Přidat účet** přes systémové přihlášení |
| První načítání | „Načítám poštu…“ a průběh. Chybějící data nepovažuj za prázdnou schránku. | Přepnout účet. Jakmile dorazí první stránka, zpřístupnit seznam. |
| Ověřená prázdná složka | „V této složce nejsou zprávy.“ Při filtru „Žádné nepřečtené zprávy.“ | Vypnout filtr nebo zvolit jinou složku |
| Synchronizace | „Synchronizuji…“, po úspěchu například „Synchronizováno v 10:45“. U nedokončené kopie ukaž mezery a skutečný rozsah. | **Připojení a synchronizace** otevře podrobnosti a ruční obnovu. |
| Offline | „Offline · pouze čtení“, čas poslední aktualizace a místní rozsah pro poštu i kalendář | Číst a hledat v šifrované kopii i po restartu. Zakaž zápisy, hlášení, stahování a odesílání. Otevřený editor zachovej jako **Neuloženo**. Žádná fronta k pozdějšímu odeslání. |
| Omezení služby | „Další pokus v …“ nebo „Obnovení je dočasně pozastaveno.“ | Respektuj `Retry-After` i při ruční obnově. Zobraz dostupná data s časem poslední úspěšné změny. |
| Chybí volitelné oprávnění | Vysvětlení u konkrétní akce. `Calendars.ReadWrite` vyžádej při prvním použití kalendáře nebo odpovědi na pozvánku. | Udělit oprávnění nebo pokračovat ve čtení pošty |
| Zamítnutí či zámek účtu | Skryj obsah včetně výsledků, editoru, náhledů, dialogů a oznámení. Rozliš „Je potřeba schválení IT“, „Zařízení nesplňuje požadavky“, „Přihlaste se znovu“ a „Schránka není dostupná“. | Vhodná náprava nebo přepnutí účtu. Zámek přežije restart bez sítě. U neznámé chyby ukaž neutrální text a ID požadavku. |

Navržené výchozí rozsahy kopie jsou posledních 30 dní Doručené a Odeslané, kalendář od 30 dní zpět do 90 dní dopředu a nejvýše 1 GiB na účet. Ukazuj skutečný rozsah potvrzený jádrem. Pracovní účet se podle navržené politiky po 72 hodinách bez úspěšného ověření uzamkne. Respektuj i kratší lhůtu nebo vypnutou kopii. Osobní účet tuto lhůtu nemá.

**Systémová oznámení** při běžící aplikaci mají neutrální text bez jmen, adres, předmětů a odkazů. Volitelné oznámení „Nová zpráva“ otevře příslušnou schránku bez otevření zprávy. Připomínka otevře detail události bez spuštění hovoru. Offline označ možnou změnu termínu. Pro zrušenou událost či uzamčený účet připomínku potlač.

## 9. Implementační mapa pro Codex

### 9.1 Hranice mezi Rustem a WinUI

Mapování vychází z veřejné dokumentace `windows-reactor 0.101.0`. Jde o předběžnou verzi rozhraní. Číslo označuje podklad návrhu. Pokud projekt už existuje, zkontroluj `Cargo.toml`, `Cargo.lock`, verzi Windows App SDK a Windows App Runtime. Pro první sestavení vyber vzájemně ověřené pevné verze a zaznamenej je. Následující tabulka uvádí typy a metody, nikoli hotový kompilovatelný kód.

| Část aplikace | Veřejné rozhraní Reactoru | Co zajistí aplikace |
| --- | --- | --- |
| Hlavní okno | `Grid`, `ViewContext.on_window_size`, `on_color_scheme`, `WindowVisuals.backdrop` | Změnu režimu odvoď z rozměrů okna. Použij `SystemBackdrop::Mica` s neprůhlednou zálohou. |
| Titulek | `TitleBar.content`, `right_header`, `AutoSuggestBox.on_text_changed` | Hledání uprostřed, účet vpravo. Reaguj na změnu dotazu s krátkou prodlevou, Enter může hledat ihned. Nepředpokládej existenci `on_query_submitted`. |
| Pošta a Kalendář | `SelectorBar.keyed_items`, `on_selected_text_changed` | Přelož obě hodnoty do interního výčtu sekcí. Uchovej stav každé sekce. |
| Složky | `NavigationView.keyed_menu_items`, `on_selected_tag_changed`, `pane_display_mode`, `is_pane_open` | Značka položky nese identitu složky. Ponech jen jeden přepínač navigace. Při omezení šablony použij vlastní sloupec nativních prvků v `Grid`. |
| Seznam | Výškově omezený `ScrollViewer` → `ItemsRepeater.virtual_source` → `VirtualSource::new(key_revision, len, key, view)` | Sestav jen viditelné řádky s rezervou. Zvlášť řeš výběr, pohyb šipkami, fokus, oznámení pro čtečku a viditelnost aktivního řádku. |
| Příkazy a zprávy aplikace | `CommandBar.primary_commands`, `secondary_commands`, `InfoBar` | Při zúžení přesuň stejné příkazy do nabídky. Jednotně vyhodnoť dostupnost pro ikonu, nabídku i zkratku. |
| Čtení | `RichTextBlock.paragraphs`, `is_text_selection_enabled(true)`, `RichTextInline` | Textové úseky a zalomení seskup do souvislého textu. Tabulky a vyžádané obrázky skládej zvlášť. Pro odkazy použij např. `HyperlinkButton.on_click` bez přímého `navigate_uri`. |
| Editor | `TextBox.accepts_return(true)`, `text_wrapping`, `on_text_changed` | Udržuj kurzor, výběr textu, historii úprav a rozepsaný vstup při změně jiných částí okna. |
| Potvrzení | `ContentDialog.default_button(ContentDialogButton::Close)`, `on_closed` | Výsledek vyhodnoť jednou. U hlášení je Primary hlášení, Secondary přesun a None zrušení. Po zavření obnov fokus na platný cíl. |
| Klávesnice | `Button.key_accelerators`, `Border.on_preview_key_down`, `ElementRef.request_focus_result` | Zpracuj jen dostupné příkazy. Žádost o fokus vyhodnoť po vytvoření prvku a ošetři případ, kdy už cíl zmizel. |
| Týden | Nativní mřížka, posuvná oblast, samostatné prvky pro výskyty | Rozložení překryvů, časové výpočty a přístupné názvy jsou součástí aplikace. |

Ověř především výběr textu přes více bloků, klávesnicový přístup k virtualizovaným řádkům a přepočet týdne. Pokud propojení bloků ruší souvislý výběr, poskytni navíc **Kopírovat text zprávy** a čitelný textový pohled se souvislým výběrem přes více odstavců. Případnou chybějící vazbu WinUI uzavři do malého, samostatně testovaného adaptéru v UI vrstvě. Nepřenášej typy Reactoru do jádra.

### 9.2 Stav a identita

Následující jména jsou doporučená pojmenování aplikace. Přizpůsob je existující struktuře repozitáře.

| Rozsah | Stav |
| --- | --- |
| `AppState` | Aktivní identita účtu, otevřená sekce, preference zobrazení, režim šířky a případný dialog |
| `AccountState` | Identita organizace a účtu, stav přístupu, oprávnění, přesný rozsah kopie, poslední aktualizace, oddělené stavy Pošty a Kalendáře |
| `MailState` | Složka, dotaz, filtr, řazení, stránkování, revize výsledků, kotva posunu, klíč fokusu, klíč otevřené zprávy a editor |
| `DraftState` | Vlastník, ID konceptu a původní zprávy, revize textu, adresáti, přílohy, stav uložení a stav odeslání |
| `CalendarState` | Agenda nebo Týden, začátek intervalu, pásmo, vybraný výskyt, formulář, rozsah série a probíhající akce |

1. Události UI předávej typovanými zprávami. Pohled pouze zobrazuje stav. Síť, převod obsahu, kryptografii, ukládání a plánování synchronizace prováděj mimo vykreslování a mimo vlákno UI. Změny stavu vracej do UI jako výsledky operací.
2. Klíčem zprávy je dvojice identita účtu a stabilní ID zprávy. Pro kalendář přidej příslušné ID výskytu. Pozice v seznamu, e-mailová adresa a zobrazený text nejsou identitou. Při změně pořadí nebo sady klíčů zvyš `key_revision`. Hlavičky skupin klíčuj odděleně.
3. Pro asynchronní čtení předej účet, rozsah, generaci požadavku a případný klíč objektu. Výsledek zobraz jen při shodě s aktuálním kontextem. Staré hledání nesmí přepsat nové. Totéž platí pro náhled po přepnutí účtu a starší uložení konceptu.
4. Při vyvolání akce zachyť její cíl. Při potvrzení znovu ověř účet, přístup, existenci objektu a relevantní revizi. Probíhající zápis dokonči jen pro jeho původní kontext. Při přepnutí účtu zruš nepotvrzené dialogy, ukliď citlivý vizuální obsah a obnov stav cílového účtu. Návrat obnoví původního odesílatele a adresáty konceptu.
5. Neukládej obsah zpráv, adresy, názvy příloh, URL ani tokeny do diagnostiky, identifikátorů automatizace, souboru uživatelských preferencí či nešifrovaného stavu okna. Protokoluj technický druh chyby a bezpečné ID požadavku.

**Příklad při souběhu událostí.** Uživatel klikne na štít u zprávy B v pracovním účtu. Synchronizace mezitím vloží před zprávu B novou položku A. Po potvrzení smí příkaz stále mířit pouze na B. Pokud se B mezitím odstranila, zobraz „Zpráva už není dostupná“ a nic neodesílej. Stejné ID v osobním účtu je jiný objekt.

## 10. Klávesnice a přístupnost

Tabulátor vede v pořadí hledání, účet, přepínač sekcí a globální akce, složky, nástroje seznamu, aktivní řádek a jeho štít, příkazy detailu, obsah. Vynechej skryté prvky. Z celého seznamu zahrň do pořadí Tab pouze aktuální řádek a jeho dostupnou vedlejší akci. Uživatel nesmí projít tisíce řádků, aby dosáhl čtečky. Po zavření nabídky nebo dialogu vrať fokus na původní prvek, případně na nejbližší existující řádek.

| Klávesa | Výsledek |
| --- | --- |
| Tab / Shift+Tab | Pohyb mezi oblastmi a akcemi v obou směrech. V dialogu udrž fokus uvnitř do zavření. |
| ↑ / ↓ v seznamu | Přesuň fokus a přisuň řádek do výřezu. Neměň otevřenou zprávu ani stav přečtení. |
| Enter / mezerník na řádku | Aktivuj právě zaměřenou akci, tedy otevření nebo štít. |
| Ctrl+F v poště | Zaměř hledání. V úzkém okně nejprve zpřístupni vyhledávací pole. |
| Ctrl+N | Nová zpráva v poště nebo nová událost v kalendáři, s ochranou rozpracované práce. |
| Ctrl+R v detailu zprávy | Odpovědět ze stejného účtu. |
| Delete v seznamu či detailu | Odstranit jednoznačně určenou zprávu do koše, pouze pokud je akce dostupná. V textovém vstupu zachovej editaci. |
| Escape | Nejprve zrušit dialog nebo nabídku, jinak ukončit hledání v zaměřeném poli, případně zavřít detail. V editoru vyvolej ochranu neuložené práce. |

Na úrovni okna zpracuj jen skutečně obsloužené zkratky. Pro Ctrl+F lze použít `Border.on_preview_key_down` s `VirtualKey::F` a `InputModifiers::CONTROL`. Neměň chování běžných editačních zkratek ani rozpracovaného vstupu IME. Při aktivním dialogu blokuj příkazy podkladového okna.

**UI Automation** musí sdělit roli, jméno, vybraný či zakázaný stav a výsledek akce. Například „Nepřečtená, Mzdová účtárna, Ověření čísla účtu, 9:36“ a samostatně „Nahlásit zprávu od Mzdové účtárny“. V týdnu čti název, den, začátek, konec i účast. Asynchronní chyby a dokončení oznam bez krádeže fokusu. Ikony, barva a nápověda při najetí nesmějí být jediným zdrojem významu.

## 11. Postup implementace a převzetí

### Pořadí práce

1. **Nativní ověřovací prototyp.** Na Windows 11 x64 sestav prázdné okno a ověř titulek, motiv, seznam s 10 000 položkami, výběr více odstavců, fokus dialogu a dvě překrývající se události. Zjištěné mezery v API zdokumentuj před napojením služeb.
2. **První průchozí scénář s lokálními daty.** Implementuj § 2–5, změnu šířky, odpověď, potvrzení hlášení a přepnutí do Agendy. Porovnej snímky startu a ručního výběru s § 2. Druhý testovací účet musí mít jinou sadu zpráv, včetně jedné se shodným lokálním ID.
3. **Zbylé stavy.** Přidej editor, přílohy, schůzky, týden, konflikty, offline režim a zamčení účtu. Každý stav musí být vyvolatelný z testovacího zdroje bez živé schránky. Testovací přepínače ponech mimo distribuovanou aplikaci.
4. **Integrace a převzetí.** Připoj skutečné služby přes rozhraní jádra. Přejímku proveď na Outlook.com i pracovním účtu v testovacím prostředí. Protokoluj sestavení, Windows, verze závislostí, pokrytí testů a známá omezení.

### Kontrolní seznam pro GUI

Jde o očekávané výsledky budoucích testů. Zaškrtnout až s důkazem z běžící aplikace. Tento seznam doplňuje scénáře PRD T01–T14 a technického návrhu T15–T18.

- [ ] **Vzhled.** Při šířkách 1280, 1024, 800, 720, 680 a 465 DIP ověř rozložení z § 3. Zkontroluj také obě strany zlomů 885/886, 779/780 a 680/681. Opakuj ve světlém, tmavém a kontrastním motivu. Okno přesuň mezi displeji s rozdílným měřítkem.
- [ ] **Navigace.** Po startu je výběr prázdný. Otevři zprávu z filtrovaných výsledků, zuž okno, použij Zpět a rozšiř okno. Dotaz, filtr, řazení, pozice a fokus zůstaly zachované. Bez vyžádání se neotevřela další zpráva.
- [ ] **Účty a editor.** Rozepsanou pracovní odpověď přepni na osobní účet a zpět. Žádný únik obsahu ani změna adresátů. Vyzkoušej odlišnou doménu Reply-To, konflikt, výpadek při ukládání a dvojklik na Odeslat. Nejvýše jeden požadavek na odeslání.
- [ ] **Hlášení.** Ze seznamu stačí tři volby. Zrušení, pouhý přesun, úspěch a neznámý výsledek mají odlišné účinky. Po vzdáleném odstranění cíle před potvrzením se neodešle žádná akce na jinou zprávu.
- [ ] **Obsah · T15.** Vyber a zkopíruj více českých odstavců včetně diakritiky. Ověř citaci, tabulku, odkaz a vložený obrázek. Sleduj síť i DNS. Bez potvrzení odkazu nesmí vzniknout provoz na cíle z obsahu, ani po vyžádání obrázku přes Graph.
- [ ] **Virtualizace · T16.** Při 10 000 zprávách ověř omezený počet vytvořených řádků. Vlož zprávu před zaměřený řádek při posunu, hledání a otevřeném dialogu. Zpožděný výsledek po přepnutí účtu nebo dotazu nesmí přepsat současný stav.
- [ ] **Kalendář.** Otevři Agendu jednou akcí. Ověř platnou i zrušenou pozvánku, změnu výskytu, přechod letního času, celodenní událost a chybějící odkaz Teams. Žádné duplicitní setkání.
- [ ] **Offline a zámek.** Po restartu bez sítě ověř rozsah obou kopií, čtení, hledání a zákaz zápisů. Při zneplatnění účtu zmizí i otevřené dialogy, oznámení a náhledy. Druhý účet zůstane funkční.
- [ ] **Přístupnost · T13/T17.** Pouze klávesnicí s Předčítáním Windows a NVDA projdi odpověď, hlášení, pozvánku a obě překrývající se schůzky. Při 100, 150 a 200 % zkontroluj celé adresy, časy, výběr, viditelný fokus a dosažitelnost všech akcí.
- [ ] **Distribuce · T14/T18.** Ověř podepsaný balíček pro x64, použitou verzi Windows App Runtime, seznam nativních knihoven a plán aktualizací. Za běhu kontroluj, že žádná obrazovka klienta neaktivuje webový renderer. Samotná přítomnost souboru knihovny o aktivaci nerozhoduje.
- [ ] **Použitelnost.** Nejméně čtyři z pěti nových uživatelů do pěti minut bez nápovědy odpovědí ze správné schránky, nahlásí spam a naplánují týdenní schůzku. Odeslání z nesprávného účtu blokuje vydání.

## 12. Podklady a technické zdroje

### Projektové podklady

- `PRD-Posta-a-kalendar-M365.md` · v0.2, 30. 12. 2026 · P01–P03, H01–H03, K01–K07, B01–B08, S01–S03, U01–U04 a T01–T14.
- `PRD-navrh-GUI-Windows.md` · technický návrh nativního GUI, oddělení jádra a testy T15–T18.
- `posta-winui-reactor.html` · výhradně první varianta Fluent. Testovací snímek s otevřenou zprávou je stav po uživatelské akci.

### Dokumentace pro implementaci

- [Windows Reactor 0.101.0 · přehled a stav API](https://docs.rs/windows-reactor/0.101.0/windows_reactor/) · [ViewContext](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.ViewContext.html) · [TitleBar](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.TitleBar.html) · [AutoSuggestBox](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.AutoSuggestBox.html)
- [SelectorBar](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.SelectorBar.html) · [NavigationView](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.NavigationView.html) · [CommandBar](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.CommandBar.html)
- [ItemsRepeater](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.ItemsRepeater.html) · [VirtualSource](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.VirtualSource.html) · [Microsoft Learn · chování a virtualizace ItemsRepeater](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/items-repeater)
- [RichTextBlock](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.RichTextBlock.html) · [RichTextInline](https://docs.rs/windows-reactor/0.101.0/windows_reactor/enum.RichTextInline.html) · [HyperlinkButton](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.HyperlinkButton.html) · [TextBox](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.TextBox.html)
- [ContentDialog](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.ContentDialog.html) · [ElementRef](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.ElementRef.html) · [Border](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.Border.html#method.on_preview_key_down) · [VirtualKey](https://docs.rs/windows-reactor/0.101.0/windows_reactor/struct.VirtualKey.html)
- Microsoft Learn · [titulkový pruh](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/title-bar) · [SelectorBar](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/selector-bar) · [typografie Windows](https://learn.microsoft.com/en-us/windows/apps/design/style/typography) · [klávesnicové ovládání](https://learn.microsoft.com/en-us/windows/apps/develop/input/keyboard-interactions)
