//! Seven local dates anchored to the agenda start or to Monday.

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Period {
    pub first: chrono::NaiveDate,
    pub selected: chrono::NaiveDate,
    pub week: bool,
}
#[cfg(any(windows, test))]
impl Period {
    pub fn new(selected: chrono::NaiveDate, week: bool) -> Self {
        use chrono::Datelike;
        let first = if week {
            selected - chrono::Days::new(selected.weekday().num_days_from_monday().into())
        } else {
            selected
        };
        Self {
            first,
            selected,
            week,
        }
    }
    pub fn shift(self, direction: i8) -> Self {
        let delta = chrono::Duration::days(7 * i64::from(direction));
        Self {
            first: self.first + delta,
            selected: self.selected + delta,
            ..self
        }
    }
    pub fn select(self, selected: chrono::NaiveDate) -> Self {
        if (0..7).contains(&(selected - self.first).num_days()) {
            Self { selected, ..self }
        } else {
            Self::new(selected, self.week)
        }
    }
}
#[test]
fn week_covers_monday_to_sunday_while_agenda_starts_on_selection() {
    use chrono::{Days, NaiveDate};
    let monday = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    for offset in 0..7 {
        let date = monday + Days::new(offset);
        let agenda = Period::new(date, false);
        let week = Period::new(date, true);
        assert_eq!(agenda.first, date);
        assert_eq!(week.first, monday);
        assert_eq!(
            week.shift(1).first,
            NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()
        );
        assert_eq!(week.shift(-1).shift(1), week);
        assert_eq!(agenda.shift(1).shift(-1), agenda);
        assert_eq!(week.select(monday).first, monday);
        assert_eq!(
            week.select(monday - Days::new(1)).first,
            week.shift(-1).first
        );
        assert_eq!(
            week.select(monday + Days::new(7)).first,
            week.shift(1).first
        );
    }
}

#[cfg(any(windows, test))]
pub(crate) mod layout {
    use chrono::{DateTime, NaiveDate, NaiveTime, Offset, TimeZone, Timelike};
    use std::ops::Range;

    /// Two clockwise revolutions on a continuous, inward Archimedean spiral.
    pub(crate) fn point(minute: f64, side: f64, offset: f64) -> (f64, f64) {
        let t = minute / 720.;
        let angle = std::f64::consts::TAU * t;
        let r = side * (0.429 - 0.155 * t) + offset;
        (side / 2. + r * angle.sin(), side / 2. - r * angle.cos())
    }
    #[test]
    fn spiral_crosses_noon_and_separates_matching_hours() {
        let morning = point(540., 400., 0.);
        let night = point(1260., 400., 0.);
        assert!(morning.0 < night.0 && night.0 < 200. && (night.1 - 200.).abs() < 0.01);
        assert!(point(719., 400., 0.).0 < 200. && point(721., 400., 0.).0 > 200.);
        let periods = [540..570, 690..750, 735..765, 1260..1290];
        let l = lanes(&periods);
        assert_eq!(l[1].count, 2);
        assert_ne!(l[1].index, l[2].index);
        assert_eq!(periods[1].end - periods[2].start, 15);
    }
    pub(crate) const DAY: usize = 24 * 60;

    // Keep the 24 clock labels fixed. Two dial ticks per minute let both
    // occurrences of a repeated hour fit in that hour, in chronological order.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct ClockChange {
        pub from: usize,
        pub until: usize,
        pub before: chrono::FixedOffset,
        pub after: chrono::FixedOffset,
    }

    impl ClockChange {
        pub fn skipped(self) -> bool {
            self.after.local_minus_utc() > self.before.local_minus_utc()
        }

        // Probe unambiguous UTC instants, including zones east and west of UTC.
        // Modern device zones have at most one transition in this three-day span.
        pub fn find(
            day: NaiveDate,
            offset: impl Fn(chrono::NaiveDateTime) -> chrono::FixedOffset,
        ) -> Option<Self> {
            let midnight = day.and_time(NaiveTime::MIN);
            let instant = |m| midnight + chrono::Duration::minutes(m);
            let (mut lo, mut hi) = (-1440, 2880);
            let before = offset(instant(lo));
            let after = offset(instant(hi));
            if before == after {
                return None;
            }
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if offset(instant(mid)) == before {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let local = |o: chrono::FixedOffset| {
                (hi + i64::from(o.local_minus_utc()) / 60).clamp(0, DAY as i64) as usize
            };
            let (a, b) = (local(before), local(after));
            (a != b).then_some(Self {
                from: a.min(b),
                until: a.max(b),
                before,
                after,
            })
        }
    }

    pub(crate) fn dial_tick<T: TimeZone>(
        change: Option<ClockChange>,
        t: &DateTime<T>,
        round_up: bool,
    ) -> usize {
        let seconds = t.num_seconds_from_midnight();
        let minute = (seconds / 60) as usize
            + usize::from(round_up && (!seconds.is_multiple_of(60) || t.nanosecond() != 0));
        if let Some(c) = change
            && !c.skipped()
            && (c.from..c.until).contains(&((seconds / 60) as usize))
        {
            let second = t.offset().fix() == c.after;
            return c.from + minute + if second { c.until - c.from } else { 0 };
        }
        minute * 2
    }

    pub(crate) fn dial_span<T: TimeZone>(
        day: NaiveDate,
        change: Option<ClockChange>,
        start: &DateTime<T>,
        end: &DateTime<T>,
    ) -> Option<Range<usize>> {
        let ordinary = on_day(day, start, end)?;
        if change.is_none() {
            return Some(ordinary.start * 2..ordinary.end * 2);
        }
        let from = if start.date_naive() < day {
            0
        } else {
            dial_tick(change, start, false)
        };
        let until = if end.date_naive() > day {
            DAY * 2
        } else {
            dial_tick(change, end, true)
        };
        Some(from..until.max(from + 1).min(DAY * 2))
    }

    pub(crate) fn visible_arcs(
        span: Range<usize>,
        change: Option<ClockChange>,
    ) -> impl Iterator<Item = Range<usize>> {
        let gap = change
            .filter(|c| c.skipped())
            .map_or(DAY * 2..DAY * 2, |c| c.from * 2..c.until * 2);
        [
            span.start..span.end.min(gap.start),
            span.start.max(gap.end)..span.end,
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
    }

    #[test]
    fn spring_transition_leaves_a_gap_and_no_phantom_arc() {
        let parse = |s| DateTime::parse_from_rfc3339(s).unwrap();
        let start = parse("2026-03-29T01:45:00+01:00");
        let end = parse("2026-03-29T03:15:00+02:00");
        let day = start.date_naive();
        let boundary = parse("2026-03-29T01:00:00Z").naive_utc();
        let zone = |utc| {
            if utc < boundary {
                *start.offset()
            } else {
                *end.offset()
            }
        };
        let change = ClockChange::find(day, zone);
        assert!(ClockChange::find(day.pred_opt().unwrap(), zone).is_none());
        assert!(ClockChange::find(day.succ_opt().unwrap(), zone).is_none());
        let parts = |end| {
            visible_arcs(dial_span(day, change, &start, &end).unwrap(), change).collect::<Vec<_>>()
        };
        assert_eq!(parts(end), [210..240, 360..390]);
        assert_eq!(parts(parse("2026-03-29T03:00:00+02:00")), vec![210..240; 1]);
    }

    #[test]
    fn autumn_transition_orders_two_occurrences_and_preserves_real_overlap() {
        let parse = |s| DateTime::parse_from_rfc3339(s).unwrap();
        let start = parse("2026-10-25T02:55:00+02:00");
        let end = parse("2026-10-25T02:05:00+01:00");
        let day = start.date_naive();
        let boundary = parse("2026-10-25T01:00:00Z").naive_utc();
        let change = ClockChange::find(day, |utc| {
            if utc < boundary {
                *start.offset()
            } else {
                *end.offset()
            }
        });
        assert_eq!(dial_span(day, change, &start, &end), Some(295..305));
        let first = parse("2026-10-25T02:05:00+02:00");
        let last = parse("2026-10-25T02:55:00+01:00");
        assert_eq!(dial_tick(change, &first, false), 245);
        assert_eq!(dial_tick(change, &end, false), 305);
        let periods = [
            dial_span(day, change, &first, &start).unwrap(),
            dial_span(day, change, &end, &last).unwrap(),
        ];
        assert!(lanes(&periods).iter().all(|l| l.count == 1));
        assert_eq!(lanes(&[245..300, 295..305])[0].count, 2);
    }

    // Graph's end is exclusive. Clip at calendar dates, never at start + 24 hours.
    pub(crate) fn on_day<T: TimeZone>(
        day: NaiveDate,
        start: &DateTime<T>,
        end: &DateTime<T>,
    ) -> Option<Range<usize>> {
        if end < start || start.date_naive() > day || end.date_naive() < day {
            return None;
        }
        let from = if start.date_naive() < day {
            0
        } else {
            start.num_seconds_from_midnight() as usize / 60
        };
        let mut to = if end.date_naive() > day {
            DAY
        } else {
            let seconds = end.num_seconds_from_midnight() + u32::from(end.nanosecond() != 0);
            (seconds.div_ceil(60) as usize).min(DAY)
        };
        if to == 0 && start.date_naive() < day {
            return None;
        }
        // A clock change can put the local end before the local start. In that case
        // use elapsed time for geometry only. The detail shows both UTC offsets.
        if to <= from {
            let elapsed = (end.timestamp() - start.timestamp()).max(1) as usize;
            to = (from + elapsed.div_ceil(60)).min(DAY);
        }
        Some(from..to)
    }

    // Use the true local endpoints, not the rounded minimum hit area on the dial.
    // A midnight end belongs only to the day that just finished.
    pub(crate) fn day_label<T: TimeZone>(
        day: NaiveDate,
        start: &DateTime<T>,
        end: &DateTime<T>,
        all_day: Option<&str>,
    ) -> String {
        let earlier = start.date_naive() < day;
        let later = end.date_naive() > day;
        let continues =
            later && (day.succ_opt() != Some(end.date_naive()) || end.time() != NaiveTime::MIN);
        let left = if earlier { "← " } else { "" };
        let right = if continues { " →" } else { "" };
        if let Some(label) = all_day {
            return format!("{left}{label}{right}");
        }
        let offset_change = start.offset().fix() != end.offset().fix();
        let clock = |t: &DateTime<T>| {
            let mut label = format!("{:02}:{:02}", t.hour(), t.minute());
            if offset_change
                || matches!(
                    t.timezone().from_local_datetime(&t.naive_local()),
                    chrono::LocalResult::Ambiguous(..)
                )
            {
                label.push_str(&format!(" UTC{}", t.offset().fix()));
            }
            label
        };
        let from = if earlier {
            "00:00".into()
        } else {
            clock(start)
        };
        let until = if later { "24:00".into() } else { clock(end) };
        format!("{left}{from}–{until}{right}")
    }

    #[derive(Debug, PartialEq)]
    pub(crate) struct Lane {
        pub index: usize,
        pub count: usize,
    }

    /// Input is in start order. Reuse a lane as soon as the previous event ends.
    /// Each connected group gets its own width, including transitive overlaps.
    pub(crate) fn lanes(periods: &[Range<usize>]) -> Vec<Lane> {
        let mut result: Vec<Lane> = Vec::with_capacity(periods.len());
        let mut ends = Vec::new();
        let mut group = 0;
        let mut latest = 0;
        for period in periods {
            if period.start >= latest {
                for lane in &mut result[group..] {
                    lane.count = ends.len();
                }
                ends.clear();
                group = result.len();
            }
            let index = ends
                .iter()
                .position(|&end| end <= period.start)
                .unwrap_or(ends.len());
            if index == ends.len() {
                ends.push(period.end);
            } else {
                ends[index] = period.end;
            }
            latest = latest.max(period.end);
            result.push(Lane { index, count: 1 });
        }
        for lane in &mut result[group..] {
            lane.count = ends.len();
        }
        result
    }

    // One shared time ruler. Expand very short slots across all seven columns,
    // instead of letting a minimum-height button cover the next meeting.
    pub(crate) fn ruler(periods: &[Range<usize>]) -> Vec<f64> {
        let mut starts = vec![None::<usize>; DAY + 1];
        for span in periods {
            let entry = &mut starts[span.end];
            *entry = Some(entry.unwrap_or_default().max(span.start));
        }
        let mut y = vec![0.0_f64; DAY + 1];
        for minute in 1..=DAY {
            y[minute] = y[minute - 1] + 0.9;
            if let Some(start) = starts[minute] {
                // Room for time, attendance and subject even in a short slot.
                y[minute] = y[minute].max(y[start] + 66.0);
            }
        }
        y
    }
}

#[cfg(any(test, windows))]
fn original_zones(
    event: &crate::model::Event,
    lang: crate::language::Language,
    local: &str,
) -> Option<String> {
    if event.all_day {
        return None;
    }
    let start = event.original_start_zone.as_deref();
    let end = event.original_end_zone.as_deref();
    let different = |name: &str| !name.eq_ignore_ascii_case(local);
    if !start.is_some_and(different) && !end.is_some_and(different) {
        return None;
    }
    let zone = |name: &str| {
        if name == "tzone://Microsoft/Custom" {
            lang.pick("vlastní pásmo", "custom time zone").to_owned()
        } else {
            name.to_owned()
        }
    };
    match (start, end) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => Some(format!(
            "{} · {}",
            lang.pick("Původní pásmo", "Original time zone"),
            zone(a)
        )),
        _ => {
            let mut labels = Vec::new();
            if let Some(a) = start {
                labels.push(format!(
                    "{} · {}",
                    lang.pick("Původní pásmo začátku", "Original start zone"),
                    zone(a)
                ));
            }
            if let Some(b) = end {
                labels.push(format!(
                    "{} · {}",
                    lang.pick("Původní pásmo konce", "Original end zone"),
                    zone(b)
                ));
            }
            Some(labels.join("\n"))
        }
    }
}

#[cfg(windows)]
pub(crate) use ui::{detail, view};

#[cfg(windows)]
mod ui {
    use super::layout::{day_label, lanes, on_day, ruler};
    use crate::{language::Language, model::Event};
    use chrono::{Datelike, Days, Local, NaiveDate};
    use std::ops::Range;
    use windows_reactor::*;

    struct Item<'a> {
        event: &'a Event,
        period: Range<usize>,
    }

    struct Day<'a> {
        date: NaiveDate,
        heading: String,
        items: Vec<Item<'a>>,
    }

    fn date_name(day: NaiveDate, lang: Language) -> String {
        let names = [
            lang.pick("Po", "Mon"),
            lang.pick("Út", "Tue"),
            lang.pick("St", "Wed"),
            lang.pick("Čt", "Thu"),
            lang.pick("Pá", "Fri"),
            lang.pick("So", "Sat"),
            lang.pick("Ne", "Sun"),
        ];
        let name = names[day.weekday().num_days_from_monday() as usize];
        format!("{name} {}", day.format(lang.pick("%-d. %-m.", "%b %-d")))
    }

    type SelectEvent<'a> = &'a dyn Fn(Option<String>) -> Callback<()>;

    type ChooseDay<'a> = &'a dyn Fn(NaiveDate) -> Callback<()>;
    pub(crate) fn view(
        events: &[Event],
        lang: Language,
        period: super::Period,
        width: f32,
        select: SelectEvent<'_>,
        choose: ChooseDay<'_>,
    ) -> View {
        let first = period.first;
        let days: Vec<_> = (0..7)
            .map(|offset| {
                let date = first + Days::new(offset);
                let mut items: Vec<_> = events
                    .iter()
                    .filter_map(|event| {
                        let period = on_day(date, &event.start, &event.end)?;
                        Some(Item { event, period })
                    })
                    .collect();
                items.sort_by_key(|item| {
                    (
                        !item.event.all_day,
                        item.period.start,
                        item.event.start,
                        &item.event.id,
                    )
                });
                let heading = date_name(date, lang);
                Day {
                    date,
                    heading,
                    items,
                }
            })
            .collect();

        if period.week {
            timeline(&days, lang, width, select, choose)
        } else {
            agenda(&days, lang, width, select, choose)
        }
    }

    fn day_button(day: &Day<'_>, lang: Language, choose: ChooseDay<'_>) -> Button {
        let today = day.date == Local::now().date_naive();
        Button::new()
            .style(ButtonStyle::Subtle)
            .padding(0.)
            .automation_name(format!(
                "{} · {} · {}",
                day.date.format("%Y-%m-%d"),
                if today {
                    format!("{} · {}", lang.pick("Dnes", "Today"), day.heading)
                } else {
                    day.heading.clone()
                },
                lang.pick("Spirála", "Spiral")
            ))
            .content(heading(day, today, lang))
            .on_click(choose(day.date))
    }
    fn heading(day: &Day<'_>, today: bool, lang: Language) -> TextBlock {
        let label = if today {
            format!("{} · {}", lang.pick("Dnes", "Today"), day.heading)
        } else {
            day.heading.clone()
        };
        TextBlock::new()
            .text(label)
            .automation_heading_level(AutomationHeadingLevel::Level2)
            .font_weight(FontWeight::SEMI_BOLD)
            .foreground(if today {
                ThemeBrush::AccentText
            } else {
                ThemeBrush::PrimaryText
            })
            .text_wrapping(TextWrapping::Wrap)
            .padding(Thickness::xy(8.0, 7.0))
    }

    fn title(event: &Event, lang: Language) -> &str {
        if event.subject.trim().is_empty() {
            lang.pick("(bez názvu)", "(untitled)")
        } else {
            &event.subject
        }
    }

    fn time_label(day: NaiveDate, event: &Event, lang: Language) -> String {
        day_label(
            day,
            &event.start,
            &event.end,
            event.all_day.then(|| lang.pick("Celý den", "All day")),
        )
    }

    fn description(event: &Event, lang: Language) -> String {
        let date_fmt = lang.pick("%-d. %-m. %Y", "%b %-d, %Y");
        let period = if event.all_day {
            let first = event.start.date_naive();
            let last = event.end.date_naive().pred_opt().unwrap_or(first);
            let mut dates = first.format(date_fmt).to_string();
            if last > first {
                dates.push_str(&format!(" – {}", last.format(date_fmt)));
            }
            format!("{dates} · {}", lang.pick("Celý den", "All day"))
        } else {
            let fmt = format!("{date_fmt} %H:%M UTC%:z");
            format!("{} – {}", event.start.format(&fmt), event.end.format(&fmt))
        };
        let mut lines = vec![period];
        for (label, value) in [
            (lang.pick("Místo", "Location"), &event.location),
            (lang.pick("Organizátor", "Organizer"), &event.organizer),
        ] {
            if !value.trim().is_empty() {
                lines.push(format!("{label} · {value}"));
            }
        }
        // Everything from the event is inert text, including Teams URLs and locations.
        lines.join("\n")
    }

    fn event_name(event: &Event, lang: Language, slot: &str) -> String {
        let context = if event.start.date_naive() != event.end.date_naive()
            && (!event.all_day || slot.contains(['←', '→']))
        {
            format!("{slot} · ")
        } else {
            String::new()
        };
        format!(
            "{context}{}, {}",
            summary_title(event, lang),
            description(event, lang)
        )
    }

    fn summary_title(event: &Event, lang: Language) -> String {
        let subject = title(event, lang);
        match event.attendance.label(lang) {
            Some(status) => format!("{status} · {subject}"),
            None => subject.to_owned(),
        }
    }

    fn local_zone() -> String {
        use windows_sys::Win32::System::Time::{
            DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation, TIME_ZONE_ID_INVALID,
        };
        let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: the OS writes to one valid structure for the duration of this call.
        if unsafe { GetDynamicTimeZoneInformation(&mut info) } == TIME_ZONE_ID_INVALID {
            return String::new();
        }
        let key = info
            .TimeZoneKeyName
            .split(|c| *c == 0)
            .next()
            .unwrap_or_default();
        String::from_utf16_lossy(key)
    }

    pub fn detail(
        event: &Event,
        lang: Language,
        account: &str,
        back: Callback<()>,
        notes: View,
    ) -> View {
        let text = description(event, lang);
        let name = title(event, lang);
        let mut metadata: Vec<View> = Vec::new();
        if let Some(status) = event.attendance.label(lang) {
            metadata.push(
                TextBlock::new()
                    .automation_id("EventAttendance")
                    .text(status)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .text_wrapping(TextWrapping::Wrap)
                    .into(),
            );
        }
        metadata.push(
            TextBlock::new()
                .automation_id("EventAccount")
                .text(format!(
                    "{} · {account}",
                    lang.pick("Můj účet", "My account")
                ))
                .text_wrapping(TextWrapping::Wrap)
                .is_text_selection_enabled(true)
                .into(),
        );
        if let Some(zone) = super::original_zones(event, lang, &local_zone()) {
            metadata.push(
                TextBlock::new()
                    .automation_id("EventOriginalZone")
                    .text(zone)
                    .text_wrapping(TextWrapping::Wrap)
                    .is_text_selection_enabled(true)
                    .into(),
            );
        }
        let body = StackPanel::new().margin(16.).spacing(10.).children((
            Button::new()
                .content(lang.pick("Zpět do kalendáře", "Back to calendar"))
                .automation_id("PilotEventBack")
                .on_click(back),
            TextBlock::new()
                .text(name)
                .font_weight(FontWeight::SEMI_BOLD)
                .text_wrapping(TextWrapping::Wrap)
                .is_text_selection_enabled(true),
            StackPanel::new().spacing(4.).children(metadata),
            TextBlock::new()
                .automation_id("EventPeriod")
                .text(&text)
                .text_wrapping(TextWrapping::Wrap)
                .is_text_selection_enabled(true),
            notes,
        ));
        ScrollViewer::new().content(body).into()
    }

    fn agenda(
        days: &[Day<'_>],
        lang: Language,
        width: f32,
        select: SelectEvent<'_>,
        choose: ChooseDay<'_>,
    ) -> View {
        let mut blocks = Vec::new();
        for (index, day) in days.iter().enumerate() {
            blocks.push(keyed(
                day.date.to_string(),
                day_button(day, lang, choose).automation_id(format!("PilotAgendaDay{index}")),
            ));
            if day.items.is_empty() {
                blocks.push(keyed(
                    format!("empty-{}", day.date),
                    TextBlock::new()
                        .text(lang.pick("Bez událostí", "No events"))
                        .padding(Thickness::new(12.0, 2.0, 8.0, 10.0)),
                ));
            }
            for item in &day.items {
                let event = item.event;
                let slot = time_label(day.date, event, lang);
                let name = event_name(event, lang, &slot);
                let time = TextBlock::new()
                    .text(&slot)
                    .text_wrapping(TextWrapping::Wrap)
                    .foreground(ThemeBrush::AccentText)
                    .font_weight(FontWeight::SEMI_BOLD);
                let mut summary: Vec<View> = vec![
                    TextBlock::new()
                        .text(summary_title(event, lang))
                        .text_wrapping(TextWrapping::Wrap)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .into(),
                ];
                if !event.location.trim().is_empty() {
                    summary.push(
                        TextBlock::new()
                            .text(&event.location)
                            .text_wrapping(TextWrapping::Wrap)
                            .into(),
                    );
                }
                let summary = StackPanel::new().spacing(2.0).children(summary);
                let content: View = if width < 540.0 || slot.contains("UTC") {
                    StackPanel::new()
                        .spacing(4.0)
                        .children((time, summary))
                        .into()
                } else {
                    Grid::new()
                        .columns([GridLength::Auto.min(112.0), GridLength::STAR])
                        .column_spacing(16.0)
                        .children((time, summary.grid_column(1)))
                        .into()
                };
                let button = Button::new()
                    .automation_name(name)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .padding(Thickness::xy(12.0, 9.0))
                    .content(content)
                    .automation_id("PilotEvent")
                    .on_click(select(Some(item.event.id.clone())));
                blocks.push(keyed(format!("{}-{}", day.date, event.id), button));
            }
        }
        ScrollViewer::new()
            .automation_id("AgendaDates")
            .content(
                StackPanel::new()
                    .margin(Thickness::xy(16.0, 8.0))
                    .spacing(4.0)
                    .keyed_children(blocks),
            )
            .into()
    }

    fn timeline(
        days: &[Day<'_>],
        lang: Language,
        width: f32,
        select: SelectEvent<'_>,
        choose: ChooseDay<'_>,
    ) -> View {
        let times: Vec<_> = days
            .iter()
            .flat_map(|day| &day.items)
            .filter(|item| !item.event.all_day)
            .map(|item| item.period.clone())
            .collect();
        let y = ruler(&times);
        // Keep ordinary working hours visible, extend them to include every fetched event.
        let start = times.iter().map(|t| t.start / 60).min().unwrap_or(8).min(8);
        let end = times
            .iter()
            .map(|t| t.end.div_ceil(60))
            .max()
            .unwrap_or(18)
            .max(18);
        let top = |minute| y[minute] - y[start * 60];
        let height = top(end * 60);
        let mut columns = vec![GridLength::Pixel(72.0)];
        let mut headers: Vec<View> = Vec::new();
        let mut cells: Vec<View> = Vec::new();
        let mut axis: Vec<View> = Vec::new();
        for hour in start..end {
            axis.push(
                TextBlock::new()
                    .text(format!("{hour:02}:00"))
                    .font_size(12.0)
                    .margin(Thickness::new(8.0, top(hour * 60), 0.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Top)
                    .into(),
            );
        }
        cells.push(Grid::new().grid_row(1).children(axis).into());
        if days.iter().any(|d| d.items.iter().any(|i| i.event.all_day)) {
            cells.push(
                TextBlock::new()
                    .text(lang.pick("Celý den", "All day"))
                    .text_wrapping(TextWrapping::Wrap)
                    .padding(6.0)
                    .into(),
            );
        }
        for (index, day) in days.iter().enumerate() {
            let column = index as i32 + 1;
            let (all_day, timed) = day
                .items
                .split_at(day.items.partition_point(|i| i.event.all_day));
            let periods: Vec<_> = timed.iter().map(|item| item.period.clone()).collect();
            let positions = lanes(&periods);
            let max_count = positions.iter().map(|p| p.count).max().unwrap_or(1);
            let day_width = ((f64::from(width) - 96.0) / 7.0)
                .floor()
                .max(112.0)
                .max(92.0 * max_count as f64);
            columns.push(GridLength::Pixel(day_width));
            headers.push(
                day_button(day, lang, choose)
                    .automation_id(format!("PilotWeekDay{index}"))
                    .grid_column(column)
                    .into(),
            );
            if !all_day.is_empty() {
                let buttons = all_day.iter().map(|item| {
                    let slot = time_label(day.date, item.event, lang);
                    let name = event_name(item.event, lang, &slot);
                    keyed(
                        item.event.id.as_str(),
                        Button::new()
                            .automation_name(name)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .content(
                                TextBlock::new()
                                    .text(format!("{slot} · {}", summary_title(item.event, lang)))
                                    .text_wrapping(TextWrapping::Wrap),
                            )
                            .automation_id("PilotEvent")
                            .on_click(select(Some(item.event.id.clone()))),
                    )
                });
                cells.push(
                    StackPanel::new()
                        .grid_column(column)
                        .margin(2.0)
                        .spacing(2.0)
                        .keyed_children(buttons)
                        .into(),
                );
            }
            let mut tracks = Vec::new();
            for hour in start..end {
                let line = Border::new()
                    .border_brush(ThemeBrush::CardStroke)
                    .border_thickness(Thickness::new(1.0, 1.0, 0.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Top)
                    .height(top((hour + 1) * 60) - top(hour * 60))
                    .margin(Thickness::new(0.0, top(hour * 60), 0.0, 0.0));
                tracks.push(keyed(hour as u32, line));
            }
            for (item, lane) in timed.iter().zip(positions) {
                let slot = time_label(day.date, item.event, lang);
                let name = event_name(item.event, lang, &slot);
                let w = day_width / lane.count as f64;
                let h = top(item.period.end) - top(item.period.start);
                let label = TextBlock::new()
                    .text(format!("{}\n{}", slot, summary_title(item.event, lang)))
                    .text_wrapping(TextWrapping::Wrap)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .max_lines(((h - 6.0) / 18.0).floor() as i32)
                    .font_size(12.0);
                let button = Button::new()
                    .width(w - 4.0)
                    .height(h - 4.0)
                    .margin(Thickness::new(
                        w * lane.index as f64 + 2.0,
                        top(item.period.start) + 2.0,
                        0.0,
                        0.0,
                    ))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Top)
                    .horizontal_content_alignment(HorizontalAlignment::Left)
                    .vertical_content_alignment(VerticalAlignment::Top)
                    .padding(Thickness::xy(5.0, 2.0))
                    .automation_name(name)
                    .content(label)
                    .automation_id("PilotEvent")
                    .on_click(select(Some(item.event.id.clone())));
                tracks.push(keyed(item.event.id.as_str(), button));
            }
            cells.push(
                Grid::new()
                    .grid_row(1)
                    .grid_column(column)
                    .keyed_children(tracks)
                    .into(),
            );
        }
        let titles = Grid::new().columns(columns.clone()).children(headers);
        let body = Grid::new()
            .columns(columns)
            .rows([GridLength::Auto, GridLength::Pixel(height)])
            .children(cells);
        let grid = Grid::new()
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                titles,
                ScrollViewer::new()
                    .grid_row(1)
                    .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                    .content(body),
            ));
        ScrollViewer::new()
            .automation_id("WeekDates")
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(grid)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::layout::*;
    use chrono::DateTime;

    #[test]
    fn original_zone_labels_handle_travel_and_floating_dates() {
        use crate::language::Language::{Cs, En};
        let mut event = crate::demo::accounts().remove(0).events.remove(0);
        event.all_day = false;
        event.original_start_zone = Some("UTC".into());
        event.original_end_zone = Some("UTC".into());
        assert_eq!(super::original_zones(&event, En, "utc"), None);
        assert_eq!(
            super::original_zones(&event, Cs, "Central Europe Standard Time").as_deref(),
            Some("Původní pásmo · UTC")
        );
        event.original_end_zone = Some("Eastern Standard Time".into());
        assert_eq!(
            super::original_zones(&event, En, "UTC").as_deref(),
            Some("Original start zone · UTC\nOriginal end zone · Eastern Standard Time")
        );
        event.original_start_zone = None;
        event.original_end_zone = Some("tzone://Microsoft/Custom".into());
        assert_eq!(
            super::original_zones(&event, En, "").as_deref(),
            Some("Original end zone · custom time zone")
        );
        event.all_day = true;
        assert_eq!(super::original_zones(&event, En, ""), None);
    }

    #[test]
    fn reuses_lanes_and_resets_the_width_after_a_group() {
        let slots = lanes(&[0..60, 10..40, 20..30, 40..80, 60..90, 90..100]);
        let actual: Vec<_> = slots.iter().map(|p| (p.index, p.count)).collect();
        assert_eq!(actual, [(0, 3), (1, 3), (2, 3), (1, 3), (0, 3), (0, 1)]);
    }

    #[test]
    fn adjacent_slots_are_full_width_and_retain_a_click_target() {
        let periods = [540..541, 541..542, 542..550, 550..580];
        let y = ruler(&periods);
        for (period, position) in periods.iter().zip(lanes(&periods)) {
            assert_eq!(position.count, 1);
            assert!(y[period.end] - y[period.start] >= 66.0);
        }
        assert!(y.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(lanes(&[]).is_empty());
    }

    #[test]
    fn clips_overnight_and_respects_exclusive_end() {
        let start = DateTime::parse_from_rfc3339("2026-12-30T23:30:00+01:00").unwrap();
        let end = DateTime::parse_from_rfc3339("2027-01-01T00:00:00+01:00").unwrap();
        let day = start.date_naive();
        assert_eq!(on_day(day, &start, &end), Some(1410..1440));
        assert_eq!(on_day(day.succ_opt().unwrap(), &start, &end), Some(0..1440));
        assert_eq!(on_day(end.date_naive(), &start, &end), None);
    }

    #[test]
    fn only_a_real_continuation_gets_an_arrow() {
        let t = |s| DateTime::parse_from_rfc3339(s).unwrap();
        let a = t("2026-12-31T23:30:00+01:00");
        let d = a.date_naive();
        let next = d.succ_opt().unwrap();
        let b = t("2027-01-01T00:00:00+01:00");
        assert_eq!(day_label(d, &a, &b, None), "23:30–24:00");
        let c = t("2027-01-01T00:30:00+01:00");
        assert_eq!(day_label(d, &a, &c, None), "23:30–24:00 →");
        assert_eq!(day_label(next, &a, &c, None), "← 00:00–00:30");
        let last = t("2027-01-03T00:00:00+01:00");
        assert_eq!(day_label(next, &a, &last, None), "← 00:00–24:00 →");
        assert_eq!(day_label(next, &b, &last, Some("All day")), "All day →");
        assert_eq!(
            day_label(next.succ_opt().unwrap(), &b, &last, Some("Celý den")),
            "← Celý den"
        );
        assert_eq!(on_day(last.date_naive(), &b, &last), None);
    }

    #[test]
    fn repeated_hour_keeps_a_positive_duration() {
        let start = DateTime::parse_from_rfc3339("2026-10-25T02:55:00+02:00").unwrap();
        let end = DateTime::parse_from_rfc3339("2026-10-25T02:05:00+01:00").unwrap();
        assert_eq!(on_day(start.date_naive(), &start, &end), Some(175..185));
        assert_eq!(
            day_label(start.date_naive(), &start, &end, None),
            "02:55 UTC+02:00–02:05 UTC+01:00"
        );
        assert!(on_day(start.date_naive(), &end, &start).is_none());
    }
}
