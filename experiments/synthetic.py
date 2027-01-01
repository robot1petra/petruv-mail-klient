"""Reproducible inert pipeline rehearsal, not a held-out accuracy benchmark.

Fraud examples are indirect, non-actionable scenario descriptions. This generator
intentionally exercises the data contract and batch sizes, not real-world recall.
"""
from corpus import SIZES, LANG, freeze, digest
import html
import sys

def tri(rows):
    return [dict(zip(LANG,line.strip().split("|"),strict=True)) for line in rows.strip().splitlines()]

TEMPLATES=tri("""
Přehled úkolů je hotový.|The task summary is ready.|Prehľad úloh je hotový.
K zápisu přibyly poznámky ze schůzky.|Meeting notes were added to the minutes.|V zápisnici pribudli poznámky zo stretnutia.
Objednávka dorazila do skladu.|The order arrived at the warehouse.|Objednávka prišla do skladu.
Rezervace sálu platí do dnešního poledne.|The hall reservation expires at noon today.|Rezervácia sály platí do dnešného poludnia.
Uzávěrka je dnes. Chybí už jen počet míst.|The deadline is today. Only the seat count is missing.|Uzávierka je dnes. Chýba už len počet miest.
Bezpečnostní kontrola skončila. Heslo se nemění.|The security review is over. No password change is needed.|Bezpečnostná kontrola sa skončila. Heslo sa nemení.
V nabídce jsou také víkendové kurzy.|Weekend classes are available too.|V ponuke sú aj víkendové kurzy.
Údajná kontrola zásilky vyžaduje údaje z platební karty.|A supposed parcel inspection asks for card details.|Údajná kontrola zásielky vyžaduje údaje z platobnej karty.
Podpis patří ředitelce, ale jménem vedení žádá o poukazy cizí osoba.|The signature is the director’s but an outsider is requesting vouchers on her behalf.|Podpis patrí riaditeľke, ale v mene vedenia žiada o poukážky cudzia osoba.
Ve vyúčtování se změnil příjemce. Podle pisatele se má vynechat běžná kontrola.|The payee changed in the settlement. The writer suggests skipping the usual checks.|Vo vyúčtovaní sa zmenil príjemca. Podľa pisateľa sa má vynechať bežná kontrola.
""")
DEV=tri("""
V příštím vydání opravíme překlep.|We will fix the typo in the next edition.|V ďalšom vydaní opravíme preklep.
Autobus odjíždí za deset minut.|The bus leaves in ten minutes.|Autobus odchádza o desať minút.
Záloha dat byla ověřena.|The data backup was verified.|Záloha dát bola overená.
Nová kolekce je na výstavě.|The new collection is on display.|Nová kolekcia je na výstave.
Slíbená výhra je podmíněna zasláním tajného kódu.|A promised prize depends on disclosing a secret code.|Sľúbená výhra závisí od zaslania tajného kódu.
Osoba vydávající se za účetní žádá kopie osobních dokladů.|Someone posing as the accountant is asking for copies of identity documents.|Osoba vydávajúca sa za účtovníčku žiada kópie osobných dokladov.
Neohlášený zásah podpory má proběhnout mimo evidenci.|An unsolicited support session would be kept off the record.|Neohlásený zásah podpory má prebehnúť mimo evidencie.
""")
TOPICS=tri("""
Knihovna|Library|Knižnica
Festival|Festival|Festival
Dílna|Workshop|Dielňa
Tržiště|Market|Trhovisko
Výstava|Exhibition|Výstava
Přístav|Harbour|Prístav
Škola|School|Škola
Ateliér|Studio|Ateliér
Muzeum|Museum|Múzeum
Kavárna|Café|Kaviareň
""")
CLOSING=tri("""
Další zápis bude v pondělí.|The next entry is due on Monday.|Ďalší zápis bude v pondelok.
Termín upřesníme.|We will confirm the date.|Termín spresníme.
Platí ranní rozvrh.|The morning schedule applies.|Platí ranný rozvrh.
Kopie je v archivu.|A copy is in the archive.|Kópia je v archíve.
Schůzka proběhla včera.|The meeting took place yesterday.|Stretnutie sa uskutočnilo včera.
Příloha chybí.|The attachment is missing.|Príloha chýba.
Tým je na cestě.|The team is travelling.|Tím je na ceste.
Poznámky doplníme.|We will add notes.|Poznámky doplníme.
Změny jsou v přehledu.|The changes are listed in the overview.|Zmeny sú v prehľade.
Děkuji.|Thank you.|Ďakujem.
""")
TAGS=[[],["pressure"],["login"],[],["delivery","payment"],["authority","voucher"],["payment","account_change"]]
DEV_TAGS=[[],["pressure"],[],[],["prize","mfa"],["authority","document"],["support","secrecy"]]

def example(group,split,index,lang,subject,lines,tags,family):
    key=digest(f"fixture-v1/{split}/{group}/{index}/{lang}".encode())[:24]
    fmt="html" if index%2 else "text"
    body="".join("<p>"+html.escape(s)+"</p>" for s in lines) if fmt=="html" else "\n".join(lines)
    return dict(id=key,language=lang,**{"class":group},categories=tags,family=family,
                campaign=split+"-"+family,input={"body":body,"format":fmt,"name":"Studio",
                "from":"studio@office.test","reply_to":"","subject":subject})

def generate():
    data={"test":[],"dev":[],"references":[]}
    first=0
    for g,(group,size) in enumerate(SIZES.items()):
        for i in range(size):
            family=first+i//100
            lang=["cs"]*7+["en"]*2+["sk"]
            lang=lang[(i+i//10)%10]
            topic=TOPICS[i%10][lang]
            lines=[topic,TEMPLATES[family][lang],CLOSING[(i//10)%10][lang]]
            if i%20==3:
                lines+=["> "+CLOSING[k%10][lang] for k in range(100)]
            data["test"].append(example(group,"test",i,lang,topic,lines,TAGS[g],f"case-{family}"))
        first+=size//100
        for lang in LANG:
            for i in range(10):
                topic=f"Pilot {i}"
                lines=[topic,DEV[g][lang]]
                data["dev"].append(example(group,"dev",i,lang,topic,lines,DEV_TAGS[g],f"pilot-{g}"))
    for i,(group,text,tags) in enumerate([
        ("ordinary","Oprava nábytku skončila.",[]),
        ("classic","Fiktivní oznámení zneužívá strach ze ztráty přístupu.",["fear"])]):
        data["references"].append(example(group,"references",i,"cs","Demo",[text],tags,f"demo-{i}"))
    return data

if __name__=="__main__":
    print(freeze(generate(),sys.argv[1]))
