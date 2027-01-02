# Připojení účtu

## Proton Mail Bridge na Windows

Pokud se Bridge zastaví během čtení, spusťte ho znovu a v detailu zvolte **Načíst zprávu znovu**. Při výpadku během obnovy seznamu zůstane otevřená zpráva i místní koncept v paměti. Po návratu Bridge klikněte na **Zkusit obnovit**. Při změně identifikátorů složky vyberte zprávu znovu. Obnova čtení neopakuje odeslání. Při nejistém výsledku odeslání nejprve zkontrolujte Odeslanou poštu.

1. Spusťte [Proton Mail Bridge](https://proton.me/mail/bridge) a přihlaste se přímo v něm. V Bridge vyhledejte připojovací údaje schránky a exportujte veřejný certifikát na místní disk. Soukromý klíč do klienta nevkládejte.
2. V Petr Mail zvolte **Proton Mail Bridge** nebo **+ Proton Mail** ve stavovém řádku Microsoftu. Zadejte uživatelské jméno a heslo vygenerované v Bridge. Nikdy nezadávejte hlavní heslo účtu Proton.
3. Zkontrolujte porty IMAP a SMTP. Tlačítko vedle každého portu přepíná STARTTLS a implicitní TLS. Hostitel je pevně 127.0.0.1. Vložte úplnou cestu k veřejnému certifikátu PEM nebo DER získanému přímo z Bridge. Při změně certifikátu se připojení zastaví.
4. Jednorázové připojení nezapíše heslo do úložiště. Při volbě zapamatovat klient ověří obě služby a uloží přihlašovací údaje odděleně od Microsoftu do Správce pověření Windows. Odpojit odstraní uložený přístup právě otevřeného účtu. Odpojení neruší službu Bridge.
5. K přepínání použijte tlačítko se jménem druhého poskytovatele dole. Před odesláním zkontrolujte adresu odesílatele a všechny příjemce. Klient odesílá text včetně zobrazené citace bez příloh. Po nejasném výsledku zkontrolujte odeslanou poštu přímo v Protonu.

### Jak rozlišit pracovní a osobní poštu

Při připojení v části **Označení účtu** můžete zadat vlastní název do 32 znaků, například Studio. Tlačítkem **Typ** přepnete výchozí pracovní účet na osobní. Kliknutím na barevný bod s názvem barvy vyberete fialovou, modrou, tyrkysovou nebo oranžovou. V detailu zprávy i při psaní se zobrazí označení a adresa účtu. Skutečného odesílatele určuje pole **Od**.

Při jednorázovém připojení platí označení jen pro danou relaci. Při zapamatování se uloží s ověřeným účtem. Dříve uložené účty Bridge získají výchozí pracovní označení bez změny přihlašovacích údajů.

### Která adresa se použije pro odeslání

Ve [společném režimu Bridge](https://proton.me/support/difference-combined-addresses-mode-split-addresses-mode) můžete při přidání účtu zadat až 20 dalších vlastních adres, oddělených středníkem. Neopakujte hlavní adresu. Oprávnění odesílat z konkrétní adresy posuzuje Bridge při odesílání. Klient nemá seznam oprávnění z Protonu a při připojení neposílá zkušební poštu. V odděleném režimu vyplňte jen přihlašovací adresu dané schránky. V této verzi lze připojit jeden účet Bridge najednou.

Nová zpráva a přeposlání začínají s přihlašovací adresou. V odpovědi klient hledá vlastní adresu v původních polích Komu a Kopie. Pokud má účet více odesílacích adres a není právě jedna shoda, vyberte adresu v poli **Od**. Do výběru se nikdy nepřidávají adresy z příchozí zprávy. Odpovědět všem vynechá vlastní adresy mezi dalšími příjemci. Vybraná adresa zůstane součástí rozepsané odpovědi i po přepnutí účtu. Při odmítnutí odeslání se klient sám nepřepne na jinou adresu.

## Microsoft pro čtení

> Program používá veřejné Application (client) ID `b976f5ff-c9c8-4516-90a4-c5c8f542fd56`. Pro čtení zadejte adresu Outlook.com nebo adresu či přihlašovací jméno (UPN) pracovního nebo školního účtu Microsoft 365. Před načtením pošty a kalendáře se musí shodovat s mail nebo userPrincipalName v profilu Microsoft Graph. Klient používá jako primární adresu mail, při chybějící hodnotě UPN. Přístup k organizační schránce vyžaduje ověření na testovacím tenantu.

## Ruční hlášení a přesun

V otevřené zprávě Microsoftu použijte na liště **Nahlásit nebo přesunout**. Zkontrolujte účet, předmět a odesílatele. V Doručené poště, Archivu a vlastní složce lze zvolit spam nebo phishing. V Nevyžádané poště slouží **Není spam** k opravě klasifikace. Tato volba neodvolá již předaná data. Ve výsledcích hledání otevřete zprávu přímo v její složce. V režimu testu doručení, u Protonu, v konceptech, odeslaných a odstraněných zprávách není tato funkce dostupná.

- **Nahlásit** požádá službu o vyhodnocení a přesun. K analýze může být předána zpráva i přílohy. Zpracování výlučně v EU ani směrování do konkrétní firemní schránky není ověřeno. V organizaci vyžadující konkrétní trasu funkci před ověřením správcem nepoužívejte.
- **Jen přesunout** požádá o přesun do Nevyžádané pošty nebo zpět do Doručené pošty bez hlášení.
- **Zrušit** zavře potvrzení bez žádosti o zápis. MiniLM ani kontrola odkazů nic neodesílají.

Po potvrzení se otevře prohlížeč pro samostatné přihlášení s User.Read a Mail.ReadWrite. Klient neukládá obnovovací token této operace. Souhlas u Microsoftu může zůstat platný. Před zápisem se kontroluje ID účtu, primární adresa, neměnné ID zprávy a původní složka. Hlášení využívá [reportMessage](https://learn.microsoft.com/en-us/graph/api/message-reportmessage?view=graph-rest-1.0), samotný přesun [move](https://learn.microsoft.com/en-us/graph/api/message-move?view=graph-rest-1.0).

Výsledek najdete v panelu příslušné zprávy. Přijetí hlášení ještě nepotvrzuje cílovou složku. Klient ji zkontroluje samostatně. Po zápisu obnovte seznam zpráv. Při nejasném výsledku se požadavek neopakuje. V rámci připojení klient další pokus pro stejnou zprávu a směr zablokuje. Po odpojení nebo restartu se místní historie nezachová.

Ověření pomocí `scripts/Test-Reporting.ps1 -Exe .\petr-mail.exe -Lang cs` spouští jen vlastní umělé okno. Pro angličtinu změňte jazyk na en. Skutečné hlášení ani přesun na serveru nejsou součástí tohoto testu.

## Volitelné ukládání konceptu

V editoru zvolte **Automaticky ukládat do Outlooku** pouze u zprávy, kterou chcete uložit do schránky. Microsoft může vyžádat souhlas s oprávněním Mail.ReadWrite. To umožňuje také měnit a mazat poštu. Tato funkce pouze zakládá a upravuje vlastní textový koncept. Odeslání není součástí tohoto oprávnění. Přístup pro zápis se uchovává v paměti odděleně od přihlášení pro čtení. Pro každý nový koncept zapněte ukládání samostatně.

Po zapnutí se uloží aktuální obsah a po třech sekundách od poslední úpravy další změny. Při konfliktu se automatické ukládání zastaví. Pod zprávou najdete poslední ověřenou serverovou verzi pro čtení. U každého pole se ukáže, zda se jeho text liší od vašeho. Pokud verzi nelze bezpečně načíst, zkontrolujte ji přímo v Outlooku. Volba **Uložit jako nový koncept** zachová serverový originál a založí samostatnou kopii vašich úprav. Pokud nelze ověřit výsledek zápisu, zkontrolujte složku Koncepty v Outlooku. Zavření místního konceptu nesmaže serverovou kopii. Po restartu otevřete zprávu ve složce Koncepty a zvolte **Upravit**. Klient načte text, předmět i adresáty včetně skryté kopie. Zápis zůstane vypnutý až do výslovného zapnutí. Při neověřeném formátu, HTML, přílohách, žádosti o potvrzení, jiné odesílací adrese nebo nepodporovaných adresátech upravte originál v Outlooku. V režimu --self-test se ukládání pouze simuluje bez připojení k síti.

## Samostatný test doručení

Textová zpráva obsahuje jeden soubor `Petr-Mail-<identifikátor>.txt` (41 B). Klient jej vytvoří v paměti z pevného testovacího textu. Z počítače žádný soubor nečte. HTML zpráva a událost zůstávají bez přílohy.

Režim přijímá výhradně primární adresu @outlook.com. Přihlašovací jméno odlišné od primární adresy pro odeslání nestačí. Z uložené pracovní adresy s jinou doménou se formulář nevyplní.

Pouze pro vyhrazený testovací účet. Spusťte `petr-mail.exe --test-delivery`, zkontrolujte předvyplněnou adresu (bez uloženého účtu ji zadejte) a zvolte **Přihlásit a spustit test odeslání**. Po přihlášení se ověří adresa. Jediným příjemcem je ověřená adresa z profilu. Program odešle prostý text a HTML ukázku a vytvoří na zítřek od 10.15 do 10.35 místního času událost bez hostů a připomínky se stavem Volno. Testovací položky zůstanou v účtu.

Tento režim žádá samostatně o delegovaná oprávnění `User.Read`, `Mail.Read`, `Mail.Send` a `Calendars.ReadWrite`. Oprávnění Microsoftu jsou širší než samotné testovací operace. Souhlas u Microsoftu může zůstat platný. Test nežádá offline přístup, předvyplní pouze adresu uloženého účtu a neukládá novou relaci ani nepoužívá uložený obnovovací token pro odesílání. Další části návodu popisují běžný režim čtení.

Stavový řádek ukazuje přijetí jednotlivých požadavků. Doručení ověřte nezávisle podle společného identifikátoru zpráv a události. Otazník znamená nepotvrzený výsledek. Použijte Obnovit, které jen čte. Nové spuštění testu vytváří další položky. Čtečka převádí HTML v odděleném procesu AppContainer na nativní odstavce, nadpisy a tabulky. Při selhání převodu žádá Graph o prostý text. Úplná detekce skrytého obsahu B12–B15 zatím chybí.

## Kontrola registrace

Registrace je navržená pro osobní a organizační účty. Hesla, klientské tajemství ani přístupové tokeny se nepředávají vývojáři. Neověřený vydavatel může vyžadovat kontrolu IT. Klient toleruje vrácené identitní rozsahy openid, profile a email. O zápisová oprávnění při čtení nežádá.

1. V [Microsoft Entra admin center](https://entra.microsoft.com/) vyberte správný tenant. Otevřete **Entra ID → App registrations → New registration**. Použijte samostatnou registraci pro pilot, aby se dříve udělená oprávnění jiné aplikace nepřenesla do testu.
2. Zvolte srozumitelný název a v **Supported account types** vyberte **Any Entra ID Tenant + Personal Microsoft accounts** (`AzureADandPersonalMicrosoftAccount`). Potvrďte **Register**.
3. V **Overview** zkopírujte **Application (client) ID**. Jde o veřejný identifikátor ve formátu GUID. **Object ID** a **Directory (tenant) ID** slouží jiným účelům.
4. V **Authentication → Redirect URI configuration → Add Redirect URI** vyberte **Mobile and desktop applications**. Ve starším rozhraní se volba jmenuje **Add a platform**. Jako vlastní adresu zadejte přesně `http://localhost` bez portu a potvrďte **Configure**. Použijte jedinou takovou adresu. Vynechte platformy Web a SPA, implicitní tok i přihlašovací údaje klienta. Volbu **Allow public client flows** pro toky bez návratové adresy ponechte ve výchozím stavu.
5. V **API permissions → Add a permission → Microsoft Graph → Delegated permissions** doplňte chybějící oprávnění z tabulky a potvrďte **Add permissions**. `User.Read` bývá předvybrané. Pro tento pilot nepřidávejte žádná aplikační ani zápisová oprávnění.

| Delegované oprávnění | Co může aplikace číst |
| --- | --- |
| `offline_access` | Obnova relace při dalším spuštění i během čtení, pouze při volbě zapamatovat. |
| `User.Read` | Profil přihlášeného uživatele |
| `Mail.Read` | Poštu v jeho schránce včetně obsahu zpráv a příloh |
| `Calendars.Read` | Události v jeho kalendářích |

Pokud Microsoft Graph při čtení vrátí HTTP 401, klient se u zapamatovaného účtu jednou pokusí obnovit přístup bez prohlížeče. Před zopakováním čtení ověří adresu a ID účtu. Souběžná čtení sdílejí úspěšnou obnovu. Záznam ve Správci pověření před uložením znovu porovná s původním záznamem. Odpojení v téže aplikaci tak pozdější odpověď nezruší.

Při HTTP 403, jednorázovém přihlášení nebo v režimu testu odeslání se tato obnova nespustí. Zápisy se neopakují. Při zamítnutí obnovy Microsoftem může být nutné nové přihlášení.


**Pracovní účty.** Výchozí zásady Microsoft Entra mohou pro čtení pošty a kalendáře vyžadovat souhlas správce. Pokud se zobrazí žádost o schválení, postupujte podle pravidel příslušné organizace. Správce zkontroluje ID, vydavatele a přesný seznam oprávnění. Volba **Grant admin consent** uděluje souhlas pro celý tenant. Pro omezený pilot je vhodné omezit přístup k podnikové aplikaci na přiřazené testovací uživatele. Zachovejte pravidla Conditional Access.

## Jak funguje izolovaný modul

Při úspěšné obnově staršího záznamu Outlook.com klient po ověření primární adresy doplní do záznamu ID účtu Graph. Při dalších obnovách kontroluje před čtením i toto ID. Po aktualizaci záznamu používejte novou verzi programu. Starší sestavení nový formát neznají. Pokud se celý záznam nevejde do Správce pověření, použijte jednorázové přihlášení. Klient v takovém případě neukládá soubor s tokenem.

Klient vyžaduje autorizační kód přes Microsoft identity platform v2 (`common`), kontroluje jednorázový `state` a používá PKCE S256. Po dobu nejvýše tří minut čeká na návrat prohlížeče na náhodném portu rozhraní `127.0.0.1`. Následující výměna kódu za token má limit 25 sekund. Při zavření karty bez návratu se čekání ukončí po vypršení limitu.

**Přihlásit a zapamatovat** žádá také o `offline_access`. Adresu a obnovovací token po ověření účtu uchovává Správce pověření Windows v místním profilu pod názvem PetrMail s ID aplikace. Používejte jen na vlastním profilu. Programy spuštěné pod týmž uživatelem mohou mít k pověření přístup. Heslo zůstává u Microsoftu. Přístupový token a obsah pošty zůstávají v paměti.

Zavřete okno křížkem. Při dalším spuštění klient zkusí obnovu bez prohlížeče, ověří adresu a uloží případný nový obnovovací token. Při chybě připojení zkuste aplikaci spustit znovu. Pokud Microsoft souhlas odvolá nebo vyžádá další ověření, přihlaste se znovu. Při chybě obnovy lze zvolit **Zapomenout přihlášení**.

**Přihlásit jen jednou** nežádá o dlouhodobý přístup. **Odpojit** odstraní místní pověření. Při selhání odstranění zkontrolujte položku PetrMail ve Správci pověření Windows. Odpojení neruší souhlas u Microsoftu ani přihlášení v prohlížeči. Testy `--self-test` a `--fixture` uložený účet nepoužívají.

## Při potížích

| Projev | Co ověřit |
| --- | --- |
| Chybné ID nebo nepodporovaný typ účtu | Zkontrolujte **Application (client) ID** a oba podporované typy účtů v registraci. |
| `AADSTS50011` nebo požadavek na klientské tajemství | Ověřte platformu **Mobile and desktop applications** a jedinou adresu `http://localhost`. Nevytvářejte klientské tajemství. |
| Prohlížeč se nevrátí do aplikace | Spusťte prohlížeč na stejném počítači. Ověřte dostupnost místního IPv4 rozhraní a platnost tříminutového limitu. Není třeba povolovat příchozí spojení ze sítě. |
| Přístup zablokovala organizace | Požádejte správce o kontrolu souhlasu, přiřazení a protokolů přihlášení v Entra. Při hlášení potíží nesdílejte celou adresu z prohlížeče, může obsahovat jednorázový kód. |

## Zdroje

- Microsoft Learn · [Registrace aplikace](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app) a [konfigurace desktopového klienta](https://learn.microsoft.com/en-us/entra/identity-platform/scenario-desktop-app-configuration)
- Microsoft Learn · [Přidání návratové adresy](https://learn.microsoft.com/en-us/entra/identity-platform/how-to-add-redirect-uri) a [výjimky pro localhost](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url#localhost-exceptions)
- Microsoft Learn · [Delegovaná oprávnění Graphu](https://learn.microsoft.com/en-us/graph/permissions-reference) a [zásady souhlasu](https://learn.microsoft.com/en-us/entra/identity/enterprise-apps/manage-app-consent-policies)
- Microsoft Learn · [Autorizační kód a PKCE](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow) a [typ veřejného klienta](https://learn.microsoft.com/en-us/entra/identity-platform/reference-microsoft-graph-app-manifest#isfallbackpublicclient-attribute)

## Kontrola již vytvořených dat

V běžném otevřeném klientu ponechte vybranou Doručenou a použijte PID jeho okna. V adresáři odpovídajícího balíčku spusťte ve Windows PowerShellu 5.1 příkaz `./Test-Mail.ps1 -Live -ProcessId 1234 -DeliveryTag 20260101-100000-000`. Obě hodnoty nahraďte skutečným PID a identifikátorem ze stavového řádku testu. Skript neodesílá, nemění účast ani nezadává přihlašovací údaje. Kontroluje syntetické zprávy v obou složkách, vyhledání HTML podle značky v těle a událost v aktuálním sedmidenním rozsahu. Vyžaduje viditelné složky v širokém okně a dostupnost obou zpráv mezi nejnovějšími řádky.

Volitelně přidejte `-CheckNewsletter` pro kontrolu vzorové zprávy OneDrive z 15. listopadu. Vyžaduje český formát data v seznamu a přítomnost verze se dvěma tarify. Ověřuje strukturovaný text, nikoliv grafickou shodu.
