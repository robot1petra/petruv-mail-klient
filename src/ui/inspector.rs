//! Read-only diagnostics. No network, analysis, persistence or link actions.
use super::*;

#[derive(Default)]
pub(super) struct State {
    pub(super) target: Option<AnalysisKey>,
    pub(super) focus_request: Option<(AnalysisKey, bool)>,
    more: ElementRef<Button>,
    close: ElementRef<Button>,
}

impl State {
    pub(super) fn focus(&self, cx: &mut Ctx) {
        let request = self.focus_request;
        let target = request.map(|(_, open)| {
            if open {
                self.close.clone()
            } else {
                self.more.clone()
            }
        });
        cx.use_effect("inspector-focus", request, move || {
            if let Some(button) = target {
                let _ = button.request_focus();
            }
            None
        });
    }

    pub(super) fn menu(&self, cx: &Ctx, key: AnalysisKey, l: Language) -> View {
        let more = l.pick("Další akce zprávy", "More message actions");
        tool(Symbol::More, more, false)
            .automation_id("MessageActions")
            .element_ref(&self.more)
            .menu(Menu::new(
                [MenuItem::item(
                    "inspect",
                    l.pick("Inspektor zprávy", "Message inspector"),
                )],
                cx.callback(move |id: Key| {
                    if id.as_str() == Some("inspect") {
                        Command::InspectMessage(key, true)
                    } else {
                        Command::Ignore
                    }
                }),
            ))
    }
}

fn number(n: f64, l: Language) -> String {
    let v = format!("{n:.6}");
    if l == Language::Cs {
        v.replace('.', ",")
    } else {
        v
    }
}

fn scores(row: &minilm::Row, l: Language) -> Vec<View> {
    let mut parts: Vec<View> = vec![
        text(format!(
            "{} {} · {}",
            l.pick("Práh", "Threshold"),
            number(minilm::THRESHOLD, l),
            l.pick(
                "Skóre podobnosti není pravděpodobnost podvodu.",
                "Similarity is not a probability of fraud."
            )
        ))
        .into(),
    ];
    for ((cs, en), &value) in minilm::TAGS.iter().zip(row) {
        parts.push(
            text(format!(
                "{} · {} · Δ {}",
                l.pick(cs, en),
                number(value, l),
                number(value - minilm::THRESHOLD, l)
            ))
            .automation_id("InspectorScore")
            .into(),
        );
    }
    parts
}

fn links(blocks: &[crate::html::Block], l: Language) -> Vec<View> {
    use crate::html::domains::{collect, different_label_host};
    let mut rows = Vec::new();
    let mut budget = 32768usize;
    for host in collect(blocks) {
        if rows.len() >= 60 {
            rows.push(text(l.pick("Další cíle nezobrazeny.", "Further targets omitted.")).into());
            break;
        }
        rows.push(
            text(host.ascii.as_str())
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        );
        for review in host.reviews {
            if rows.len() >= 60 || review.address.len() + review.label.len() > budget {
                rows.push(
                    text(l.pick("Další cíle nezobrazeny.", "Further targets omitted.")).into(),
                );
                return rows;
            }
            budget -= review.address.len() + review.label.len();
            let mismatch = different_label_host(&review.label, &host.ascii).is_some();
            let label = crate::inspection::mark_identifier(&review.label);
            let target = crate::inspection::mark_identifier(&review.address);
            rows.push(
                text(format!(
                    "{} · {label}\n{} · {target}{}",
                    l.pick("Popisek", "Label"),
                    l.pick("Cíl", "Target"),
                    if mismatch {
                        l.pick("\nOdlišné domény", "\nDifferent hosts")
                    } else {
                        ""
                    }
                ))
                .automation_id("InspectorLink")
                .into(),
            );
        }
    }
    if rows.is_empty() {
        rows.push(text(l.pick("Žádné dostupné cíle.", "No targets available.")).into());
    }
    rows
}

impl Client {
    pub(super) fn inspect_message(&mut self, key: AnalysisKey, open: bool) {
        if self.session.accounts.is_empty()
            || self.calendar
            || self.analysis_key(key.index) != key
            || self.session.active().selected != Some(key.index)
            || self.connection.task.is_some()
            || self.connection.writing.as_ref().is_some_and(|d| d.visible)
            || (!open && self.inspector.target != Some(key))
        {
            return;
        }
        self.inspector.target = open.then_some(key);
        self.inspector.focus_request = Some((key, open));
    }

    pub(super) fn inspector_panel(&self, cx: &Ctx, key: AnalysisKey, item: &Item) -> View {
        let l = self.lang;
        let unavailable = l.pick("Nedostupné", "Unavailable");
        let blocks = item.html.as_deref().map(Vec::as_slice).unwrap_or_default();
        let result = self.a0_result.filter(|(k, _)| *k == key).map(|(_, r)| r);
        let status = if self.check_pending(key) {
            l.pick("Probíhá místní kontrola", "Local check in progress")
        } else if !minilm::enabled() {
            l.pick("AI není zapnutá", "AI is off")
        } else {
            match result {
                None => l.pick("Bez výsledku AI", "No AI result"),
                Some(None) => l.pick("Kontrola nedokončena", "Check incomplete"),
                Some(Some(_)) if self.computed_ms.is_some() => {
                    l.pick("Dokončeno · místní výpočet", "Complete · local computation")
                }
                Some(Some(_)) => l.pick("Dokončeno · místní cache", "Complete · local cache"),
            }
        };
        let mut rows: Vec<View> = vec![
            text(l.pick("Přehled", "Overview"))
                .font_size(18.)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            text(&item.mail.subject)
                .automation_id("InspectorSubject")
                .into(),
            text(status).automation_id("InspectorStatus").into(),
        ];
        if let Some((claimed, actual)) = crate::html::domains::first_mismatch(blocks) {
            rows.push(
                text(format!(
                    "{} · {claimed} → {actual}",
                    l.pick("Neshoda domén", "Different hosts")
                ))
                .into(),
            );
        }
        if let Some(reason) =
            crate::mailbox::origin::reply_warning(&item.mail.from, &item.mail.reply_to, l)
        {
            rows.push(text(reason).into());
        }
        for block in blocks {
            if let crate::html::Block::Inspection { fields, .. } = block
                && let Some(warning) = fields.warning(l)
            {
                rows.push(
                    text(warning)
                        .automation_id("InspectorSensitiveFields")
                        .into(),
                );
            }
        }
        rows.push(
            text("AI / SLM")
                .font_size(18.)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        );
        if let Some(Some(row)) = result {
            rows.push(text("Multilingual MiniLM L12 v2 · A0 · INT8 · CPU").into());
            rows.push(
                text(minilm::reader_guidance(&row, l).0)
                    .automation_id("InspectorDecision")
                    .into(),
            );
            if let Some(ms) = self.computed_ms {
                rows.push(
                    text(format!(
                        "{} · {ms} ms",
                        l.pick("Doba kontroly", "Check duration")
                    ))
                    .into(),
                );
            }
            rows.push(
                Expander::new()
                    .automation_id("InspectorScores")
                    .header(inline(l.pick(
                        "15 kategorií a rozdíl od prahu",
                        "15 categories and margin",
                    )))
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .content(StackPanel::new().spacing(6.).children(scores(&row, l)))
                    .into(),
            );
            if let Some(info) = self.a0_diagnostics.as_ref() {
                let segments = &info.segments;
                rows.push(
                    text(format!(
                        "{} {} · {} {}",
                        l.pick("Segmenty", "Segments"),
                        segments.count,
                        l.pick("Tokeny bez CLS a SEP", "Tokens excluding CLS and SEP"),
                        segments.tokens
                    ))
                    .automation_id("InspectorTokens")
                    .into(),
                );
                let lengths = segments
                    .lengths
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let label = if segments.count > segments.lengths.len() {
                    l.pick(
                        "Tokeny v prvních 64 segmentech",
                        "Tokens in the first 64 segments",
                    )
                } else {
                    l.pick("Tokeny v jednotlivých segmentech", "Tokens per segment")
                };
                rows.push(
                    text(format!("{label} · {lengths}"))
                        .automation_id("InspectorLengths")
                        .into(),
                );
                let history = if info.history {
                    l.pick(
                        " · od oddělovače včetně",
                        " · including history from the separator",
                    )
                } else {
                    ""
                };
                rows.push(
                    text(format!(
                        "{} {}{history}",
                        l.pick(
                            "Vynechané řádky citací a historie",
                            "Excluded quotation and history lines"
                        ),
                        info.omitted
                    ))
                    .automation_id("InspectorOmitted")
                    .into(),
                );
                if let Some(input) =
                    info.matching_input(&item.mail.subject, &crate::html::citation(blocks))
                {
                    rows.push(
                        Expander::new()
                            .automation_id("InspectorInput")
                            .header(inline(
                                l.pick("Vstup před segmentací", "Input before segmentation"),
                            ))
                            .horizontal_content_alignment(HorizontalAlignment::Stretch)
                            .content(text(input))
                            .into(),
                    );
                } else {
                    rows.push(
                        text(l.pick(
                            "Původní vstup není dostupný.",
                            "Original input unavailable.",
                        ))
                        .into(),
                    );
                }
            } else {
                rows.push(text(l.pick("Místní cache neobsahuje vstup, segmenty ani počty tokenů a vynechaných řádků.", "Local cache does not include input, segments, token counts or omitted line counts.")).automation_id("InspectorNoInput").into());
            }
        } else {
            rows.push(text(unavailable).into());
        }
        rows.push(
            text(l.pick("Odkazy", "Links"))
                .font_size(18.)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        );
        rows.extend(links(blocks, l));
        rows.push(
            text(l.pick("Technické údaje", "Technical details"))
                .font_size(18.)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        );
        for (name, value) in [
            ("From", item.mail.from.clone()),
            ("Sender", item.mail.sender.clone()),
            ("Reply-To", item.mail.reply_to.join(", ")),
        ] {
            if !value.is_empty() {
                rows.push(text(format!("{name} · {value}")).into());
            }
        }
        for block in blocks {
            if let crate::html::Block::Inspection {
                entries,
                incomplete,
                ..
            } = block
            {
                let reasons = entries
                    .iter()
                    .filter(|e| !e.preview)
                    .map(|e| e.reason.as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                if *incomplete {
                    rows.push(
                        text(l.pick(
                            "Kontrola obsahu není úplná.",
                            "Content inspection incomplete.",
                        ))
                        .into(),
                    );
                }
                if !reasons.is_empty() {
                    rows.push(
                        text(format!(
                            "{} · {}",
                            l.pick("Skrytý obsah", "Hidden content"),
                            reasons.into_iter().collect::<Vec<_>>().join(" · ")
                        ))
                        .into(),
                    );
                }
            }
        }
        rows.push(
            text(l.pick(
                "SPF, DKIM, DMARC, zkrácení zdrojové zprávy a využití paměti nejsou dostupné.",
                "SPF, DKIM, DMARC, source message truncation and memory use are unavailable.",
            ))
            .font_size(12.)
            .into(),
        );
        let sender = cx.sender();
        let close = l.pick("Zavřít inspektor", "Close inspector");
        Border::new()
            .padding(12.)
            .on_preview_key_down(RoutedCallback::new(move |e: KeyEventInfo| {
                e.key == VirtualKey::ESCAPE && sender.send(Command::InspectMessage(key, false))
            }))
            .content(
                Grid::new()
                    .rows([G::Auto, G::STAR])
                    .row_spacing(10.)
                    .children((
                        Grid::new().columns([G::STAR, G::Auto]).children((
                            text(l.pick("Inspektor zprávy", "Message inspector"))
                                .automation_id("InspectorHeading")
                                .font_size(20.)
                                .font_weight(FontWeight::SEMI_BOLD),
                            tool(Symbol::Cancel, close, false)
                                .automation_id("InspectorClose")
                                .element_ref(&self.inspector.close)
                                .grid_column(1)
                                .on_click(cx.message(Command::InspectMessage(key, false)))
                                .tooltip(close),
                        )),
                        ScrollViewer::new()
                            .grid_row(1)
                            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                            .content(
                                StackPanel::new()
                                    .spacing(10.)
                                    .margin(Thickness::xy(4., 8.))
                                    .children(rows),
                            ),
                    )),
            )
            .into()
    }
}
