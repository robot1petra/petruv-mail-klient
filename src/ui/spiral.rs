//! Read-only day and range navigation using local calendar dates.
use super::*;
use crate::calendar::layout::{lanes, on_day, point};
use chrono::{Days, Local, TimeZone, Timelike};

impl Client {
    pub(super) fn day_view(&self, cx: &Ctx) -> View {
        let lang = self.lang;
        let now = Local::now();
        let date = self.period.selected;
        let active = self.session.active();
        let mut today = active
            .events
            .iter()
            .filter_map(|e| Some((e, on_day(date, &e.start, &e.end)?)))
            .collect::<Vec<_>>();
        today.sort_by_key(|(e, p)| (!e.all_day, p.start, e.start));
        let side = (if self.width < 810. {
            self.width - 52.
        } else {
            self.width * 0.49
        })
        .clamp(280., 478.);
        let mut dial: Vec<View> = Vec::new();
        let mut rows: Vec<View> = Vec::new();
        let mut page: Vec<View> = vec![
            hbox(6.)
                .children((
                    Button::new()
                        .content("‹")
                        .automation_name(lang.pick("Předchozí den", "Previous day"))
                        .automation_id("DayPrevious")
                        .on_click(cx.message(Command::Day(date - Days::new(1)))),
                    Button::new()
                        .content(lang.pick("Dnes", "Today"))
                        .automation_id("DayToday")
                        .on_click(cx.message(Command::Day(now.date_naive()))),
                    Button::new()
                        .content("›")
                        .automation_name(lang.pick("Další den", "Next day"))
                        .automation_id("DayNext")
                        .on_click(cx.message(Command::Day(date + Days::new(1)))),
                    inline(date.format("%d.%m.%Y").to_string())
                        .automation_id("DayDate")
                        .font_weight(FontWeight::SEMI_BOLD),
                ))
                .into(),
        ];
        let timed = today
            .iter()
            .filter(|(e, _)| !e.all_day)
            .map(|(_, p)| p.clone())
            .collect::<Vec<_>>();
        let mut tracks = lanes(&timed).into_iter();
        let stroke =
            |a: (f64, f64), b: (f64, f64), weight: f64, brush: ThemeBrush, opacity: f64| -> View {
                Line::new()
                    .x1(a.0)
                    .y1(a.1)
                    .x2(b.0)
                    .y2(b.1)
                    .stroke(brush)
                    .stroke_thickness(weight)
                    .opacity(opacity)
                    .into()
            };
        for m in (0..1440).step_by(5) {
            dial.push(stroke(
                point(m as f64, side, 0.),
                point((m + 5) as f64, side, 0.),
                1.8,
                ThemeBrush::PrimaryText,
                0.28,
            ));
        }
        for hour in 0..24 {
            let minute = hour as f64 * 60.;
            dial.push(stroke(
                point(minute, side, -3.),
                point(minute, side, 4.),
                1.8,
                ThemeBrush::PrimaryText,
                0.7,
            ));
            let (x, y) = point(minute, side, side * 0.043);
            dial.push(
                TextBlock::new()
                    .text(format!("{hour:02}"))
                    .width(24.)
                    .text_alignment(TextAlignment::Center)
                    .font_size(if hour % 3 == 0 { 14. } else { 12. })
                    .font_weight(if hour % 3 == 0 {
                        FontWeight::SEMI_BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .canvas_left(x - 12.)
                    .canvas_top(y - 10.)
                    .into(),
            );
        }
        let mut hits = Vec::new();
        let mut upcoming = false;
        for (e, p) in today {
            let title = if e.subject.is_empty() {
                lang.pick("(bez názvu)", "(untitled)")
            } else {
                &e.subject
            };
            let title = match e.attendance.label(lang) {
                Some(status) => format!("{status} · {title}"),
                None => title.to_owned(),
            };
            let mut label = if e.all_day {
                format!("{} · {title}", lang.pick("Celý den", "All day"))
            } else {
                let from = if e.start.date_naive() < date {
                    "← 00:00".to_owned()
                } else {
                    e.start.format("%H:%M").to_string()
                };
                let until = if e.end.date_naive() > date {
                    "24:00 →".to_owned()
                } else {
                    e.end.format("%H:%M").to_string()
                };
                format!("{from} – {until}   {title}")
            };
            let next = !e.all_day && !upcoming && e.start >= now;
            if next {
                upcoming = true;
                label = format!("{} · {label}", lang.pick("Další", "Next"))
            }
            let button = Button::new()
                .automation_id("SpiralEvent")
                .automation_name(&label)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Left)
                .padding(Thickness::xy(12., 10.))
                .content(
                    TextBlock::new()
                        .text(&label)
                        .text_wrapping(TextWrapping::Wrap),
                )
                .on_click(cx.message(Command::SelectEvent(Some(e.id.clone()))));
            if e.all_day {
                page.push(button.into());
                continue;
            }
            rows.push(
                button
                    .style(if next {
                        ButtonStyle::Accent
                    } else {
                        ButtonStyle::Default
                    })
                    .into(),
            );
            let Some(lane) = tracks.next() else { continue };
            let band = side * 0.055;
            let width = band / lane.count as f64;
            let offset = -band / 2. + (lane.index as f64 + 0.5) * width;
            // Cap line count even for a pathological number of simultaneous meetings.
            let step = (timed.len() / 8 + 3).min(30);
            for m in p.clone().step_by(step) {
                if hits.len() >= 4096 {
                    break;
                }
                let a = point(m as f64, side, offset);
                let b = point((m + step).min(p.end) as f64, side, offset);
                let brush = if lane.index % 2 == 0 {
                    ThemeBrush::Accent
                } else {
                    ThemeBrush::PrimaryText
                };
                dial.push(stroke(
                    a,
                    b,
                    (width - 1.).max(1.),
                    brush,
                    if e.end < now { 0.52 } else { 1. },
                ));
                hits.push((
                    (a.0 + b.0) * 0.5,
                    (a.1 + b.1) * 0.5,
                    width * 0.5 + 3.,
                    e.id.clone(),
                ));
            }
        }
        if date == now.date_naive() {
            let time = now.hour() * 60 + now.minute();
            let c = side / 2.;
            let tip = point(time as f64, side, 0.);
            dial.push(stroke((c, c), tip, 2., ThemeBrush::SystemCritical, 1.));
            dial.push(
                Ellipse::new()
                    .width(10.)
                    .height(10.)
                    .fill(ThemeBrush::SystemCritical)
                    .canvas_left(tip.0 - 5.)
                    .canvas_top(tip.1 - 5.)
                    .into(),
            );
            dial.push(
                TextBlock::new()
                    .text(format!(
                        "{}\n{}",
                        lang.pick("Nyní", "Now"),
                        now.format("%H:%M")
                    ))
                    .foreground(ThemeBrush::SystemCritical)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .text_alignment(TextAlignment::Center)
                    .width(62.)
                    .canvas_left(c - 31.)
                    .canvas_top(c - 21.)
                    .into(),
            );
        }
        for hour in 0..24 {
            if let Some(t) = date.and_hms_opt(hour, 30, 0) {
                let notice = match Local.from_local_datetime(&t) {
                    chrono::LocalResult::None => format!(
                        "{hour:02}:00 · {}",
                        lang.pick("Vynechaná hodina", "Skipped hour")
                    ),
                    chrono::LocalResult::Ambiguous(a, b) => {
                        format!("{hour:02}:00 · UTC{} / UTC{}", a.offset(), b.offset())
                    }
                    _ => continue,
                };
                page.push(text(notice).into())
            }
        }
        if rows.is_empty() {
            rows.push(text(lang.pick("Žádné časované události", "No timed events")).into())
        }
        let graph = Border::new()
            .width(side)
            .height(side)
            .background(ThemeBrush::CardBackground)
            .corner_radius(10.)
            .automation_id("DaySpiral")
            .content(
                Canvas::new()
                    .width(side)
                    .height(side)
                    .is_hit_test_visible(false)
                    .children(dial),
            )
            .on_pointer_pressed(cx.callback(move |e: PointerEventInfo| {
                let nearest = hits
                    .iter()
                    .filter_map(|(x, y, r, id)| {
                        let d = (x - e.x).hypot(y - e.y);
                        (d <= *r).then_some((d, id))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                nearest.map_or(Command::Ignore, |(_, id)| {
                    Command::SelectEvent(Some(id.clone()))
                })
            }));
        let schedule = StackPanel::new().spacing(8.).children(rows);
        if self.width >= 810. {
            page.push(
                Grid::new()
                    .columns([G::Pixel(side), G::STAR])
                    .column_spacing(20.)
                    .children((graph, schedule.grid_column(1)))
                    .into(),
            );
        } else {
            page.push(graph.into());
            page.push(schedule.into())
        }
        ScrollViewer::new()
            .content(StackPanel::new().margin(14.).spacing(10.).children(page))
            .into()
    }
    pub(super) fn calendar_content(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let first = self.period.first;
        let last = first + Days::new(6);
        let fmt = l.pick("%-d. %-m. %Y", "%b %-d, %Y");
        let dates = format!("{} – {}", first.format(fmt), last.format(fmt));
        let nav = hbox(6.).margin(Thickness::xy(8., 4.)).children((
            Button::new()
                .content("‹")
                .automation_id("PeriodPrevious")
                .automation_name(l.pick("Předchozích sedm dní", "Previous seven days"))
                .on_click(cx.message(Command::Period(-1))),
            Button::new()
                .content(l.pick("Dnes", "Today"))
                .automation_id("PeriodToday")
                .on_click(cx.message(Command::Period(0))),
            Button::new()
                .content("›")
                .automation_id("PeriodNext")
                .automation_name(l.pick("Dalších sedm dní", "Next seven days"))
                .on_click(cx.message(Command::Period(1))),
            inline(dates)
                .automation_id("PeriodDates")
                .font_weight(FontWeight::SEMI_BOLD),
        ));
        let with_nav = |body: View| -> View {
            Grid::new()
                .rows([G::Auto, G::STAR])
                .children((nav, Border::new().grid_row(1).content(body)))
                .into()
        };
        if self.connection.period_task.is_some() {
            return with_nav(
                text(l.pick("Načítám události…", "Loading events…"))
                    .automation_id("PeriodLoading")
                    .margin(16.)
                    .into(),
            );
        }
        if let Some(error) = self
            .connection
            .account
            .as_ref()
            .and_then(|a| a.calendar_issue)
        {
            return with_nav(
                text(format!(
                    "{} · {}",
                    l.pick("Kalendář není dostupný", "Calendar unavailable"),
                    connected::explain(crate::connection::Failure::Read(error), l)
                ))
                .automation_id("PeriodError")
                .margin(16.)
                .into(),
            );
        }
        if let Some(event) = self
            .session
            .active()
            .events
            .iter()
            .find(|e| Some(&e.id) == self.selected_event.as_ref())
        {
            calendar::detail(
                event,
                self.lang,
                &self.session.active().address,
                cx.message(Command::SelectEvent(None)),
                self.event_description(cx),
            )
        } else if self.spiral {
            self.day_view(cx)
        } else {
            with_nav(calendar::view(
                &self.session.active().events,
                self.lang,
                self.period,
                self.width as f32,
                &|id| cx.message(Command::SelectEvent(id)),
                &|day| cx.message(Command::Day(day)),
            ))
        }
    }
}
