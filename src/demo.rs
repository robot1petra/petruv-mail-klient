//! Offline fixtures for the demo build. Message IDs deliberately collide across accounts.

use crate::model::{Event, Message, Snapshot};
use chrono::{Datelike, Days, Local, NaiveDate, TimeZone, Weekday};

const WORK: &str = "work";
const PERSONAL: &str = "personal";
const COUNT: usize = 10_000;

struct Letter {
    name: &'static str,
    address: &'static str,
    subject: &'static str,
    opening: &'static str,
    rest: &'static str,
}

static MEETING: Letter = Letter {
    name: "Jana Malá",
    address: "jana.mala@studio.example",
    subject: "Porada ve čtvrtek",
    opening: "Ve čtvrtek se sejdeme ve 14 hodin v zasedací místnosti Lípa.",
    rest: "Projdeme si návrhy pro jarní výstavu a domluvíme poslední úpravy. Můžeš prosím přinést oba vzorky papíru? Ráda bych je porovnala na denním světle.\n\nV příloze posílám program. Na poradu máme třicet minut.\n\nDíky a uvidíme se ve čtvrtek\nJana\n\nPříloha · Program porady.pdf (184 kB)",
};
static PAYROLL: Letter = Letter {
    name: "Mzdová účtárna",
    address: "mzdy@externi.example",
    subject: "Ověření čísla účtu",
    opening: "Prosíme o kontrolu údajů ještě dnes.",
    rest: "V této ukázkové zprávě se adresa pro odpověď liší od adresy odesílatele.\n\nPři kontrole porovnejte obě domény. Žádné skutečné údaje neposílejte.",
};
static GUEST: Letter = Letter {
    name: "Tomáš Kučera",
    address: "tomas@host.example",
    subject: "Fotografie z vernisáže",
    opening: "Posílám výběr fotografií z vernisáže.",
    rest: "V této ukázce má host stejné jméno jako kolega z ateliéru.",
};
static STUDIO: [Letter; 5] = [
    Letter {
        name: "Tomáš Kučera",
        address: "tomas.kucera@studio.example",
        subject: "Fotografie z vernisáže",
        opening: "Vybral jsem dvanáct snímků do katalogu.",
        rest: "U dvou portrétů ještě čekám na souhlas. Ostatní už můžeš zařadit do sazby.\n\nTomáš",
    },
    Letter {
        name: "Eliška Veselá",
        address: "eliska@tisk.example",
        subject: "Nátisk katalogu",
        opening: "První nátisky jsou připravené k vyzvednutí.",
        rest: "Najdeš je u nás na recepci v přízemí. Přidala jsem i vzorník papírů pro obálku.\n\nEliška",
    },
    Letter {
        name: "Pavel Sedlák",
        address: "pavel.sedlak@studio.example",
        subject: "Návrh plakátu",
        opening: "Posunul jsem název výstavy o řádek výš.",
        rest: "Teď se pod něj vejdou i otevírací hodiny galerie. Prosím o poslední kontrolu.\n\nPavel",
    },
    Letter {
        name: "Galerie Klenba",
        address: "produkce@klenba.example",
        subject: "Příprava sálu",
        opening: "Stojany budou v zadní části sálu.",
        rest: "Klíče od skladu si prosím vyzvedněte na vrátnici. Po instalaci je vraťte službě.\n\nProdukce galerie",
    },
    Letter {
        name: "Klára Jílková",
        address: "klara@studio.example",
        subject: "Přehled zakázek",
        opening: "Všechny letošní zakázky už mají přidělená čísla.",
        rest: "Až budeš objednávat tisk, nezapomeň číslo zakázky uvést do poznámky.\n\nDěkuji\nKlára",
    },
];
static HOME: [Letter; 3] = [
    Letter {
        name: "Eva Nová",
        address: "eva@rodina.example",
        subject: "Nedělní výlet",
        opening: "Co kdybychom v neděli vyrazili k rybníkům?",
        rest: "Sejdeme se v deset u nádraží. Vezmu termosku s čajem a něco na zub.\n\nEva",
    },
    Letter {
        name: "Městská knihovna",
        address: "rezervace@knihovna.example",
        subject: "Kniha je připravená",
        opening: "Objednaná kniha čeká v oddělení pro děti.",
        rest: "Rezervaci podržíme do konce týdne. K vyzvednutí stačí čtenářský průkaz.\n\nMěstská knihovna",
    },
    Letter {
        name: "Martin Bílý",
        address: "martin@kolo.example",
        subject: "Kolo po servisu",
        opening: "Vyměnil jsem řetěz a seřídil zadní brzdu.",
        rest: "Kolo si můžeš vyzvednout odpoledne v dílně.\n\nMartin",
    },
];

fn letter(account: &str, number: usize) -> Option<&'static Letter> {
    match (account, number) {
        (WORK, 1) => Some(&MEETING),
        (WORK, 2) => Some(&PAYROLL),
        (WORK, 3) => Some(&GUEST),
        (WORK, 4..=COUNT) => Some(&STUDIO[(number - 3) % STUDIO.len()]),
        (PERSONAL, 1..=3) => HOME.get(number - 1),
        _ => None,
    }
}

pub fn body(account_id: &str, message_id: &str) -> String {
    let Some(letter) = message_id.parse().ok().and_then(|n| letter(account_id, n)) else {
        return String::new();
    };
    format!("{}\n\n{}", letter.opening, letter.rest)
}

fn inbox(account: &str, count: usize, today: NaiveDate) -> Vec<Message> {
    (1..=count)
        .filter_map(|n| {
            let letter = letter(account, n)?;
            let time = match n {
                1 => "10:42".to_owned(),
                2 => "09:36".to_owned(),
                3 => "08:15".to_owned(),
                _ => {
                    let day = today - Days::new(1 + ((n - 4) / 12) as u64);
                    day.format(if day.year() == today.year() {
                        "%d.%m."
                    } else {
                        "%d.%m.%y"
                    })
                    .to_string()
                }
            };
            let payroll = account == WORK && n == 2;
            Some(Message {
                id: n.to_string(),
                name: letter.name.into(),
                from: letter.address.into(),
                sender: String::new(),
                reply_to: if payroll {
                    vec!["kontrola@jina-domena.example".into()]
                } else {
                    vec![]
                },
                to_recipients: vec![],
                cc_recipients: if account == WORK && n == 1 {
                    vec!["produkce@studio.example".into()]
                } else {
                    vec![]
                },
                subject: if n > 7 {
                    format!("{} · {n}", letter.subject)
                } else {
                    letter.subject.into()
                },
                time,
                preview: letter.opening.into(),
                unread: n == 2 || n.is_multiple_of(7),
                read_receipt_requested: Some(payroll),
                attachment: account == WORK && n == 1,
            })
        })
        .collect()
}

fn events(account: &str, today: NaiveDate) -> Vec<Event> {
    let weekday = |target: Weekday| {
        u64::from((target.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7)
    };
    // Minutes are local wall-clock values. 1440 means midnight on the next date.
    let schedule = if account == WORK {
        vec![
            (
                0,
                9 * 60,
                10 * 60,
                "Plán výroby",
                "Ateliér",
                "pavel.sedlak@studio.example",
            ),
            (
                0,
                9 * 60 + 30,
                10 * 60 + 30,
                "Kontrola nátisků",
                "Tiskárna",
                "eliska@tisk.example",
            ),
            (1, 0, 1440, "Uzávěrka katalogu", "Studio", MEETING.address),
            (
                weekday(Weekday::Thu),
                14 * 60,
                14 * 60 + 30,
                MEETING.subject,
                "Lípa",
                MEETING.address,
            ),
        ]
    } else {
        vec![
            (
                0,
                17 * 60,
                17 * 60 + 30,
                "Vyzvednout knihu",
                "Knihovna",
                "alex@domov.example",
            ),
            (
                weekday(Weekday::Sun),
                10 * 60,
                15 * 60,
                HOME[0].subject,
                "Nádraží",
                HOME[0].address,
            ),
        ]
    };
    let mut list: Vec<_> = schedule
        .into_iter()
        .enumerate()
        .filter_map(|(index, (offset, start, end, subject, place, organizer))| {
            let at = |minutes: u32| {
                let day = today + Days::new(offset + u64::from(minutes / 1440));
                let local = day.and_hms_opt((minutes / 60) % 24, minutes % 60, 0)?;
                Local.from_local_datetime(&local).earliest()
            };
            Some(Event {
                id: format!("event-{index}"),
                subject: subject.into(),
                start: at(start)?,
                end: at(end)?,
                all_day: start == 0 && end == 1440,
                location: place.into(),
                organizer: organizer.into(),
                attendance: crate::model::Attendance::Unknown,
                original_start_zone: None,
                original_end_zone: None,
            })
        })
        .collect();
    list.sort_by_key(|event| event.start);
    list
}

pub fn accounts() -> Vec<Snapshot> {
    let today = Local::now().date_naive();
    [
        (WORK, "alex@studio.example", COUNT),
        (PERSONAL, "alex@domov.example", HOME.len()),
    ]
    .into_iter()
    .map(|(id, address, count)| Snapshot {
        id: id.into(),
        address: address.into(),
        reply_aliases: Vec::new(),
        messages: inbox(id, count, today),
        events: events(id, today),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_accounts_share_local_ids_but_never_message_text() {
        let accounts = accounts();
        let [work, home] = accounts.as_slice() else {
            panic!("expected two accounts")
        };
        assert_eq!((work.messages.len(), home.messages.len()), (10_000, 3));
        for (a, b) in work.messages.iter().zip(&home.messages) {
            assert_eq!(a.id, b.id);
            assert_ne!(body(&work.id, &a.id), body(&home.id, &b.id));
        }
        assert!(body(&home.id, "10000").is_empty());
        assert!(body("missing", "1").is_empty());
        assert!(body(&work.id, "1").contains("Program porady.pdf (184 kB)"));
        assert!(!work.messages[0].unread && work.messages[0].attachment);
        assert!(work.messages[1].unread);
        assert_eq!(work.messages[1].from, "mzdy@externi.example");
    }

    #[test]
    fn work_calendar_exercises_overlap_and_midnight() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let entries = events(WORK, day);
        assert!(entries[0].start < entries[1].start && entries[1].start < entries[0].end);
        let all_day = entries.iter().find(|e| e.all_day).unwrap();
        assert_eq!(all_day.start.date_naive(), day + Days::new(1));
        assert_eq!(all_day.end.date_naive(), day + Days::new(2));
    }
}
