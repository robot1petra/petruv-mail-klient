//! Projection of inert runs. There is deliberately no hyperlink, URI, shell or encoded image sink.
use super::*;
use crate::html::Block;
pub(super) fn render(
    blocks: &[Block],
    lang: Language,
    available: f64,
    logo: bool,
    reveal: Callback<()>,
) -> View {
    let mut result = Vec::new();
    let hidden = lang.pick("Skrytý obsah", "Hidden content");
    let mut previous_hidden = false;
    for b in blocks {
        // Collapse adjacent placeholders in the layout only. The details
        // panel keeps a separate entry and position for every finding.
        let is_hidden = matches!(b, Block::Placeholder{label,logo:false,..} if label==hidden);
        if is_hidden && previous_hidden {
            continue;
        }
        previous_hidden = is_hidden;
        let v: View = match b {
            Block::Inspection { .. } => continue,
            Block::Paragraph {
                runs,
                quote,
                heading,
                centered,
                large,
                emphasis,
                secondary,
                small,
                footer_note,
                compact_heading,
            } => {
                let accessible = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                let size = if *large {
                    (available * 0.071).clamp(26., 42.)
                } else if *heading && *compact_heading {
                    21.
                } else if *heading {
                    (available * 0.054).clamp(21., 32.)
                } else if *small {
                    13.
                } else if *footer_note {
                    14.
                } else if *secondary {
                    16.
                } else if *emphasis {
                    18.
                } else {
                    16.
                };
                let outlined = *emphasis && !*secondary && !*small;
                let uniform =
                    !runs.iter().any(|r| r.italic) && runs.iter().all(|r| r.bold == runs[0].bold);
                let weight = if *heading || outlined || runs.first().is_some_and(|r| r.bold) {
                    FontWeight::SEMI_BOLD
                } else {
                    FontWeight::NORMAL
                };
                let runs = runs.iter().map(|r| {
                    RichTextInline::Run(RichTextRun {
                        text: r.text.clone(),
                        is_bold: r.bold || outlined,
                        is_italic: r.italic,
                    })
                });
                let rich = RichTextBlock::new()
                    .automation_id("HtmlParagraph")
                    .automation_name(&accessible)
                    .paragraphs(RichText::single_paragraph(runs))
                    .text_wrapping(TextWrapping::Wrap)
                    .font_size(size)
                    .is_text_selection_enabled(true);
                if *quote == 0 && (*centered || outlined || *secondary || *heading || *small) {
                    let mut box_view = Border::new()
                        .horizontal_alignment(if *centered {
                            HorizontalAlignment::Center
                        } else {
                            HorizontalAlignment::Left
                        })
                        .margin(Thickness::new(0., if *heading { 16. } else { 3. }, 0., 5.));
                    if *secondary {
                        box_view = box_view
                            .border_brush(ThemeBrush::Accent)
                            .border_thickness(Thickness::new(0., 0., 0., 1.));
                    } else if outlined {
                        box_view = box_view
                            .border_brush(ThemeBrush::Accent)
                            .border_thickness(1.)
                            .corner_radius(4.)
                            .padding(Thickness::xy(20., 9.));
                    }
                    if uniform {
                        let label = text(accessible)
                            .automation_id("HtmlParagraph")
                            .is_text_selection_enabled(true)
                            .text_alignment(if *centered {
                                TextAlignment::Center
                            } else {
                                TextAlignment::Left
                            })
                            .font_size(size)
                            .line_height((size * 1.35).max(if *small { 18. } else { 24. }))
                            .font_weight(weight);
                        box_view
                            .content(if outlined || *secondary {
                                label.foreground(ThemeBrush::AccentText)
                            } else {
                                label
                            })
                            .into()
                    } else {
                        box_view.content(rich).into()
                    }
                } else if *quote == 0 {
                    rich.into()
                } else {
                    Border::new()
                        .border_brush(ThemeBrush::Accent)
                        .border_thickness(Thickness::new(2., 0., 0., 0.))
                        .margin(Thickness::new(
                            (quote.saturating_sub(1).min(4) * 14) as f64,
                            0.,
                            0.,
                            0.,
                        ))
                        .padding(Thickness::new(10., 0., 0., 0.))
                        .content(rich)
                        .into()
                }
            }
            Block::Table { rows, cols, cells } => {
                let pair = *rows == 1 && *cols == 2 && cells.iter().all(|c| !c.header);
                if pair && available < 390. {
                    for cell in cells {
                        result.push(render(&cell.content, lang, available, logo, reveal.clone()));
                    }
                    continue;
                }
                // Match heights across corresponding offer rows, while keeping
                // the visual tree and text selection in column reading order.
                if pair
                    && let [left, right] = cells.as_slice()
                    && matches!(
                        left.content.first(),
                        Some(Block::Paragraph {
                            compact_heading: true,
                            ..
                        })
                    )
                    && matches!(
                        right.content.first(),
                        Some(Block::Paragraph {
                            compact_heading: true,
                            ..
                        })
                    )
                    && left.content.len() == right.content.len()
                    && left.content.iter().zip(&right.content).all(|(a, b)| {
                        matches!(
                            (a, b),
                            (Block::Paragraph { .. }, Block::Paragraph { .. })
                                | (
                                    Block::Placeholder { logo: false, .. },
                                    Block::Placeholder { logo: false, .. }
                                )
                                | (Block::Link(_), Block::Link(_))
                        )
                    })
                {
                    let mut items = Vec::<View>::new();
                    for cell in [left, right] {
                        for (row, block) in cell.content.iter().enumerate() {
                            if matches!(block, Block::Link(_)) {
                                continue;
                            }
                            items.push(
                                Border::new()
                                    .grid_column(cell.col as i32)
                                    .grid_row(row as i32)
                                    .vertical_alignment(VerticalAlignment::Top)
                                    .padding(Thickness::new(
                                        7.,
                                        if row == 0 { 7. } else { 5. },
                                        7.,
                                        if row + 1 == cell.content.len() {
                                            7.
                                        } else {
                                            5.
                                        },
                                    ))
                                    .content(render(
                                        std::slice::from_ref(block),
                                        lang,
                                        available / 2. - 16.,
                                        logo,
                                        reveal.clone(),
                                    ))
                                    .into(),
                            );
                        }
                    }
                    result.push(
                        Grid::new()
                            .rows(vec![G::Auto; left.content.len()])
                            .columns(vec![G::STAR; 2])
                            .width(available)
                            .children(items)
                            .into(),
                    );
                    continue;
                }
                // ScrollViewer measures in infinite horizontal space. Constrain the
                // star columns so long labels wrap and totals stay in view when possible.
                // Reserve the minimum width for the narrowest actual cell.
                // A six-column span needs one readable label, not six.
                let narrowest = cells.iter().map(|c| c.across).min().unwrap_or(1).max(1);
                let table_width = available.max(92. * *cols as f64 / narrowest as f64);
                let cells = cells
                    .iter()
                    .map(|c| {
                        let cell = Border::new()
                            .grid_row(c.row as i32)
                            .grid_column(c.col as i32)
                            .grid_row_span(c.down as i32)
                            .grid_column_span(c.across as i32)
                            .border_brush(ThemeBrush::CardStroke)
                            .border_thickness(if pair { 0. } else { 0.5 })
                            .padding(7.)
                            .content(render(
                                &c.content,
                                lang,
                                table_width * c.across as f64 / *cols as f64 - 16.,
                                logo,
                                reveal.clone(),
                            ));
                        if c.header {
                            cell.background(ThemeBrush::CardBackground).into()
                        } else {
                            cell.into()
                        }
                    })
                    .collect::<Vec<View>>();
                let table = Grid::new()
                    .rows(vec![G::Auto; *rows])
                    .columns(vec![G::STAR; *cols])
                    .width(table_width)
                    .children(cells);
                ScrollViewer::new()
                    .horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
                    .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                    .content(table)
                    .into()
            }
            Block::Link(_) => continue,
            Block::Placeholder {
                label, logo: true, ..
            } if logo => {
                // The only bundled CID is an authored 96 x 32 wordmark, constructed with
                // native elements. No bytes from mail ever reach the platform decoder.
                Border::new()
                    .width(96.)
                    .height(32.)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .automation_name(label)
                    .background(ThemeBrush::CardBackground)
                    .corner_radius(6.)
                    .content(
                        title("L Í P A")
                            .foreground(ThemeBrush::AccentText)
                            .horizontal_alignment(HorizontalAlignment::Center),
                    )
                    .into()
            }
            Block::Placeholder {
                label, logo: true, ..
            } => Button::new()
                .on_click(reveal.clone())
                .content(
                    TextBlock::new()
                        .text_wrapping(TextWrapping::Wrap)
                        .text(format!("{} · {label}", lang.pick("Zobrazit", "Show"))),
                )
                .into(),
            Block::Placeholder { label, .. } => Border::new()
                .background(ThemeBrush::CardBackground)
                .border_thickness(1.)
                .border_brush(ThemeBrush::CardStroke)
                .corner_radius(5.)
                .padding(8.)
                .content(text(label).automation_id("HtmlNotice").font_size(12.))
                .into(),
            Block::Rule => Border::new()
                .height(1.)
                .background(ThemeBrush::CardStroke)
                .into(),
        };
        result.push(v)
    }
    StackPanel::new().spacing(10.).children(result).into()
}

pub(super) fn destinations(blocks: &[Block], lang: Language) -> Option<View> {
    let hosts = crate::html::domains::collect(blocks);
    if hosts.is_empty() {
        return None;
    }
    let mut items: Vec<View> = vec![
        text(lang.pick("Cíle odkazů ve zprávě", "Link destinations in this message"))
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
    ];
    for host in hosts {
        let label = lang.pick("Cíl odkazu", "Link target");
        let name = format!("{label} · {}", host.ascii);
        let (prefix, domain) = host
            .ascii
            .split_at(host.bold_from.unwrap_or(host.ascii.len()));
        let runs = [
            (format!("{label} · {prefix}"), false),
            (domain.to_owned(), true),
        ]
        .into_iter()
        .filter(|(s, _)| !s.is_empty())
        .map(|(text, is_bold)| {
            RichTextInline::Run(RichTextRun {
                text,
                is_bold,
                is_italic: false,
            })
        });
        items.push(
            RichTextBlock::new()
                .automation_id("HtmlLinkTarget")
                .automation_name(&name)
                .paragraphs(RichText::single_paragraph(runs))
                .text_wrapping(TextWrapping::Wrap)
                .font_size(14.)
                .is_text_selection_enabled(true)
                .into(),
        );
        if let Some(name) = host.unicode {
            items.push(
                text(format!("Unicode · {name}"))
                    .automation_id("HtmlLinkUnicode")
                    .font_size(14.)
                    .into(),
            );
        }
    }
    Some(
        Border::new()
            .automation_id("LinkDestinations")
            .padding(12.)
            .corner_radius(6.)
            .background(ThemeBrush::CardBackground)
            .border_thickness(1.)
            .border_brush(ThemeBrush::CardStroke)
            .content(StackPanel::new().spacing(6.).children(items))
            .into(),
    )
}
