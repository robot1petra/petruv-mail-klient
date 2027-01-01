//! Read-only day and range navigation using local calendar dates.
use super::*;
use crate::calendar::layout::{
    ClockChange, day_label, dial_span, dial_tick, lanes, point, visible_arcs,
};
use chrono::{Days, Local, TimeZone};

impl Client {
    pub(super) fn clear_spiral_mark(&mut self) {
        self.spiral_mark = None;
        self.spiral_preview = None;
    }

    pub(super) fn day_view(&self, cx: &Ctx) -> View {
        let lang = self.lang;
        let now = Local::now();
        let date = self.period.selected;
        let change = ClockChange::find(date, |utc| Local.offset_from_utc_datetime(&utc));
        let active = self.session.active();
        let mut today = active
            .events
            .iter()
            .filter_map(|e| Some((e, dial_span(date, change, &e.start, &e.end)?)))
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
            if change.is_some_and(|c| c.skipped() && (c.from..c.until).contains(&m) && m % 10 == 0)
            {
                continue;
            }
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
        let epoch = self.session.epoch;
        let request = self.connection.event_request;
        let marked = self.spiral_preview.as_ref().or(self.spiral_mark.as_ref());
        let mut marker = None;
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
            let slot = day_label(
                date,
                &e.start,
                &e.end,
                e.all_day.then(|| lang.pick("Celý den", "All day")),
            );
            let mut label = format!("{slot} · {title}");
            let next = !e.all_day && !upcoming && e.start >= now && e.start.date_naive() == date;
            if next {
                upcoming = true;
                label = format!("{} · {label}", lang.pick("Další", "Next"))
            }
            let selected = marked == Some(&e.id);
            let announce = if selected {
                format!("{} · {label}", lang.pick("Vybráno", "Selected"))
            } else {
                label.clone()
            };
            let button = Button::new()
                .automation_id("SpiralEvent")
                .automation_name(&announce)
                .style(if selected || (next && marked.is_none()) {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Left)
                .padding(Thickness::xy(12., 10.))
                .content(
                    Grid::new().columns([G::Pixel(22.), G::STAR]).children((
                        TextBlock::new()
                            .text(if selected { "◎" } else { "" })
                            .automation_id(if selected { "SpiralRowMark" } else { "" })
                            .vertical_alignment(VerticalAlignment::Center),
                        TextBlock::new()
                            .grid_column(1)
                            .text(&label)
                            .text_wrapping(TextWrapping::Wrap),
                    )),
                )
                .on_click(cx.message(Command::SelectEvent(Some(e.id.clone()))));
            let focus = Command::SpiralMark(epoch, request, Some(e.id.clone()));
            let hover = focus.clone();
            let button =
                Border::new()
                    .on_got_focus(cx.callback(move |_: FocusEventInfo| focus.clone()))
                    .on_pointer_entered(cx.callback(move |_: PointerEventInfo| hover.clone()))
                    .on_pointer_exited(cx.callback(move |_: PointerEventInfo| {
                        Command::SpiralMark(epoch, request, None)
                    }))
                    .content(button);
            if e.all_day {
                page.push(button.into());
                continue;
            }
            rows.push(button.into());
            let Some(lane) = tracks.next() else { continue };
            let band = side * 0.055;
            let width = band / lane.count as f64;
            let offset = -band / 2. + (lane.index as f64 + 0.5) * width;
            if selected && let Some(part) = visible_arcs(p.clone(), change).max_by_key(|r| r.len())
            {
                marker = Some(point((part.start + part.end) as f64 / 4., side, offset));
            }
            // Cap line count even for a pathological number of simultaneous meetings.
            let step = 2 * (timed.len() / 8 + 3).min(30);
            for part in visible_arcs(p, change) {
                for m in part.clone().step_by(step) {
                    if hits.len() >= 4096 {
                        break;
                    }
                    let a = point(m as f64 / 2., side, offset);
                    let b = point((m + step).min(part.end) as f64 / 2., side, offset);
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
                        if selected {
                            1.
                        } else if e.end < now {
                            0.52
                        } else if marked.is_some() {
                            0.72
                        } else {
                            1.
                        },
                    ));
                    hits.push((
                        (a.0 + b.0) * 0.5,
                        (a.1 + b.1) * 0.5,
                        width * 0.5 + 3.,
                        e.id.clone(),
                    ));
                }
            }
        }
        if date == now.date_naive() {
            let time = dial_tick(change, &now, false) as f64 / 2.;
            let c = side / 2.;
            let tip = point(time, side, 0.);
            let distance = (tip.0 - c).hypot(tip.1 - c);
            let inset = (side * 0.105).min(35.) / distance;
            let base = (c + (tip.0 - c) * inset, c + (tip.1 - c) * inset);
            dial.push(stroke(base, tip, 2., ThemeBrush::SystemCritical, 1.));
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
                    .automation_id("SpiralNow")
                    .font_weight(FontWeight::SEMI_BOLD)
                    .text_alignment(TextAlignment::Center)
                    .width(62.)
                    .canvas_left(c - 31.)
                    .canvas_top(c - 21.)
                    .into(),
            );
        }
        if let Some((x, y)) = marker {
            dial.push(
                Ellipse::new()
                    .width(14.)
                    .height(14.)
                    .automation_id("SpiralArcMark")
                    .fill(ThemeBrush::SolidBackground)
                    .stroke(ThemeBrush::PrimaryText)
                    .stroke_thickness(3.)
                    .canvas_left(x - 7.)
                    .canvas_top(y - 7.)
                    .into(),
            );
        }
        if let Some(c) = change {
            let clock = |m: usize| format!("{:02}:{:02}", m / 60, m % 60);
            let description = if c.skipped() {
                lang.pick("Vynechaný čas", "Skipped time")
            } else {
                let minute = (c.from + c.until) as f64 / 2.;
                dial.push(stroke(
                    point(minute, side, -side * 0.032),
                    point(minute, side, side * 0.032),
                    2.,
                    ThemeBrush::PrimaryText,
                    1.,
                ));
                lang.pick(
                    "Opakovaný čas · první a druhá polovina",
                    "Repeated time · first and second halves",
                )
            };
            page.push(
                text(format!(
                    "{}–{} · {description} · UTC{} → UTC{}",
                    clock(c.from),
                    clock(c.until),
                    c.before,
                    c.after
                ))
                .automation_id("SpiralClockChange")
                .into(),
            );
        }
        if rows.is_empty() {
            rows.push(text(lang.pick("Žádné časované události", "No timed events")).into())
        }
        // Hover and press must resolve the same lane at overlaps. Avoid sending
        // a render request for every pixel while moving along a single arc.
        let nearest = move |e: PointerEventInfo| {
            hits.iter()
                .filter_map(|(x, y, r, id)| {
                    let d = (x - e.x).hypot(y - e.y);
                    (d <= *r).then_some((d, id))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id)| id.clone())
        };
        let nearest = Rc::new(nearest);
        let hover = nearest.clone();
        let sender = cx.sender();
        let preview = self.spiral_preview.clone();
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
            .on_pointer_moved(RoutedCallback::new(move |e: PointerEventInfo| {
                let id = hover(e);
                if id != preview {
                    // A preview can be dropped if the window is already closing.
                    let _ = sender.send(Command::SpiralMark(epoch, request, id));
                }
                false
            }))
            .on_pointer_exited(
                cx.callback(move |_: PointerEventInfo| Command::SpiralMark(epoch, request, None)),
            )
            .on_pointer_pressed(cx.callback(move |e: PointerEventInfo| {
                nearest(e).map_or(Command::Ignore, |id| Command::SelectEvent(Some(id)))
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
