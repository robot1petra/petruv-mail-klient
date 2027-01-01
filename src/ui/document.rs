//! Projection of inert runs and locally encoded, verified frames. No URL source.
use super::*;
use crate::html::Block;

struct TableColumns {
    widths: Vec<f64>,
    numeric: Vec<bool>,
}

fn table_columns(cells: &[crate::html::Cell], cols: usize, width: f64) -> TableColumns {
    let equal = || TableColumns {
        widths: vec![width / cols as f64; cols],
        numeric: vec![false; cols],
    };
    // Keep presentation tables and complex layouts on the original grid.
    // A spanning label must not count as the first column's content.
    const MIN: f64 = 64.;
    if !cells.iter().any(|c| c.header) || width < MIN * cols as f64 {
        return equal();
    }
    let mut preferred = vec![MIN; cols];
    let mut numeric = vec![true; cols];
    let mut counts = vec![0; cols];
    for cell in cells
        .iter()
        .filter(|c| c.across == 1 && !c.content.is_empty())
    {
        let [
            Block::Paragraph {
                runs,
                quote: 0,
                heading: false,
                action: None,
                ..
            },
        ] = cell.content.as_slice()
        else {
            return equal();
        };
        let value: String = runs.iter().map(|r| r.text.as_str()).collect();
        // Approximate 16 DIP body text, capping the influence of long descriptions.
        // Reserve both cell insets and leave actual line wrapping to WinUI.
        let length = value
            .lines()
            .map(|s| s.chars().take(17).count())
            .max()
            .unwrap_or_default();
        let col = cell.col;
        preferred[col] = preferred[col].max(16. + length as f64 * 8.5);
        if !cell.header && !value.trim().is_empty() {
            counts[col] += 1;
            let value = value.trim();
            let amount = ["Kč", "CZK", "EUR", "USD", "GBP"]
                .iter()
                .find_map(|unit| {
                    value
                        .strip_suffix(unit)
                        .or_else(|| value.strip_prefix(unit))
                })
                .unwrap_or(value);
            numeric[col] &= amount.chars().any(|c| c.is_ascii_digit())
                && amount.chars().all(|c| {
                    c.is_ascii_digit()
                        || c.is_whitespace()
                        || matches!(c, '.' | ',' | '+' | '-' | '−' | '%' | '$' | '€' | '£')
                });
        }
    }
    for (flag, count) in numeric.iter_mut().zip(counts) {
        *flag &= count >= 2;
    }
    let total: f64 = preferred.iter().sum();
    let floor = MIN * cols as f64;
    for target in &mut preferred {
        if total <= width {
            *target += (width - total) / cols as f64;
        } else {
            *target = MIN + (*target - MIN) * (width - floor) / (total - floor);
        }
    }
    TableColumns {
        widths: preferred,
        numeric,
    }
}
pub(super) struct Images<'a> {
    pub state: &'a connected::Pictures,
    pub cx: &'a Ctx,
    pub epoch: u64,
    pub request: u64,
    pub index: usize,
}
fn paragraph_view(rich: RichTextBlock, quote: usize) -> View {
    if quote == 0 {
        return rich.into();
    }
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

// A row of blocked icons becomes a stack of native notices. Keep the
// intervening warnings in reading order, with less padding inside the row.
// Never include a large illustration, an embedded image or a logo.
fn icon_groups(blocks: &[Block]) -> Vec<bool> {
    let mut grouped = vec![false; blocks.len()];
    let mut last_icon = None;
    for (i, block) in blocks.iter().enumerate() {
        match block {
            Block::Placeholder {
                image,
                space: None,
                cid: None,
                logo: false,
                ..
            } => {
                if *image {
                    if let Some(start) = last_icon {
                        grouped[start..=i].fill(true);
                    }
                    last_icon = Some(i);
                }
            }
            Block::Inspection { .. } | Block::Link(_) => {}
            _ => last_icon = None,
        }
    }
    grouped
}

pub(super) fn is_newsletter(blocks: &[Block]) -> bool {
    blocks
        .iter()
        .filter(|b| matches!(b, Block::Paragraph { heading: true, .. }))
        .nth(1)
        .is_some()
}

// Keep system spacing for scripts with joining or combining characters.
// The compact setting is only for single-line labels with room to spare.
fn label_tracking(label: &str, available: f64) -> i32 {
    if available >= 240. && label.chars().all(|c| {
        c.is_ascii_graphic() || matches!(c, ' ' | '\u{a0}' | '\u{00a1}'..='\u{024f}' | '\u{2010}'..='\u{2027}' | '€' | '™' | '→' | '❮' | '❯')
    }) {
        -18
    } else {
        0
    }
}

pub(super) fn render(
    blocks: &[Block],
    lang: Language,
    available: f64,
    logo: bool,
    compact_images: bool,
    reveal: Callback<()>,
    images: Option<&Images<'_>>,
) -> View {
    let mut result = Vec::new();
    let hidden = lang.pick("Skrytý obsah", "Hidden content");
    let mut previous_hidden = false;
    let grouped = icon_groups(blocks);
    let mut leading_image = true;
    // The converter identifies a legal note followed by two short lines.
    // Keep the footer together without moving a warning across any text.
    let mut previous_action = None;
    let roomy = available >= 480.;
    // Use the same native typeface for plain copy and display text. A
    // RichTextBlock still owns mixed styles, quotes and multiline plan terms.
    let newsletter = is_newsletter(blocks);
    let mut after_note = false;
    let mut previous_fine_print = false;
    let mut resume = 0;
    for (position, b) in blocks.iter().enumerate() {
        if position < resume {
            continue;
        }
        // Collapse adjacent placeholders in the layout only. The details
        // panel keeps a separate entry and position for every finding.
        let is_hidden = matches!(b, Block::Placeholder{label,logo:false,..} if label==hidden);
        if is_hidden && previous_hidden {
            continue;
        }
        previous_hidden = is_hidden;
        // A standalone action directly before a centered heading ends a section.
        // Link metadata has no footprint. A visible notice or table breaks adjacency.
        if matches!(b, Block::Inspection { .. } | Block::Link(_)) {
            continue;
        }
        let section_gap = if roomy {
            match previous_action {
                Some(true) => 24.,
                Some(false) => 40.,
                None => 0.,
            }
        } else {
            0.
        };
        previous_action = match b {
            Block::Paragraph {
                heading: false,
                quote: 0,
                emphasis: true,
                secondary: false,
                centered,
                ..
            } => Some(*centered),
            _ => None,
        };
        let fine_print = after_note
            && matches!(
                b,
                Block::Paragraph {
                    small: true,
                    quote: 0,
                    ..
                }
            );
        let v: View = match b {
            Block::Inspection { .. } => continue,
            Block::Paragraph { link_row, .. }
                if !link_row.is_empty()
                    && let Some(context) = images =>
            {
                let mut children = Vec::<View>::new();
                let mut columns = Vec::new();
                for (i, choice) in link_row.iter().enumerate() {
                    if i != 0 {
                        columns.push(G::Auto);
                        children.push(
                            Border::new()
                                .grid_column((2 * i - 1) as i32)
                                .vertical_alignment(VerticalAlignment::Center)
                                .content(text(" · ").is_text_selection_enabled(false))
                                .into(),
                        );
                    }
                    columns.push(G::STAR);
                    let name = format!(
                        "{} · {}",
                        lang.pick("Zkontrolovat odkaz", "Review link"),
                        choice.label
                    );
                    // RichTextHyperlink installs a NavigateUri. Route activation
                    // exclusively through the client's own review and confirmation.
                    children.push(
                        Button::new()
                            .grid_column((2 * i) as i32)
                            .automation_id("BodyReview")
                            .automation_name(name)
                            .style(ButtonStyle::Subtle)
                            .min_width(0.)
                            .min_height(36.)
                            .padding(Thickness::xy(3., 4.))
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .content(
                                text(&choice.label)
                                    .automation_id("HtmlParagraph")
                                    .font_size(16.)
                                    .text_alignment(TextAlignment::Center)
                                    .foreground(ThemeBrush::AccentText)
                                    .is_text_selection_enabled(false),
                            )
                            .on_click(context.cx.message(Command::CheckLink(
                                context.epoch,
                                context.index,
                                choice.clone(),
                            )))
                            .into(),
                    );
                }
                Grid::new().columns(columns).children(children).into()
            }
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
                action,
                ..
            } => {
                let count = crate::html::reading_group(&blocks[position..]);
                if count > 1 {
                    resume = position + count;
                    let group = &blocks[position..resume];
                    let mut paragraphs = Vec::with_capacity(count);
                    let mut name = String::new();
                    for entry in group {
                        let Block::Paragraph { runs, .. } = entry else {
                            unreachable!()
                        };
                        if !name.is_empty() {
                            name.push('\n');
                        }
                        name.extend(runs.iter().map(|r| r.text.as_str()));
                        paragraphs.push(RichTextParagraph::new(runs.iter().map(|r| {
                            RichTextInline::Run(RichTextRun {
                                text: r.text.clone(),
                                is_bold: r.bold,
                                is_italic: r.italic,
                            })
                        })));
                    }
                    let body = RichTextBlock::new()
                        .automation_id("HtmlParagraph")
                        .automation_name(&name)
                        .paragraphs(RichText::new(paragraphs))
                        .text_wrapping(TextWrapping::Wrap)
                        .font_size(16.)
                        .is_text_selection_enabled(true);
                    result.push(paragraph_view(body, *quote));
                    previous_fine_print = false;
                    continue;
                }
                let accessible = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                // Use a fixed caption style only for wide newsletter copy.
                // Never pass through a sender-specified font size.
                let caption = newsletter && available >= 580. && *small && *quote == 0;
                let size = if *large {
                    (available * 0.071).clamp(26., 42.)
                } else if *heading && *compact_heading {
                    21.
                } else if *heading {
                    (available * 0.054).clamp(21., 32.)
                } else if caption {
                    10.5
                } else if *small {
                    13.
                } else if *footer_note {
                    13.5
                } else if *secondary {
                    16.
                } else if *emphasis {
                    18.
                } else {
                    16.
                };
                let outlined = *emphasis && !*secondary && !*small;
                // Native Segoe UI has wider advances than the print reference.
                // Tracking is in thousandths of an em. Outlined actions keep
                // native spacing so their measured padding stays unchanged.
                let tracking = if !newsletter
                    || available < 580.
                    || outlined
                    || *secondary
                    || *small
                    || *compact_heading
                {
                    0
                } else if *footer_note {
                    -9
                } else if *heading || *large {
                    -21
                } else {
                    -18
                };
                let uniform =
                    !runs.iter().any(|r| r.italic) && runs.iter().all(|r| r.bold == runs[0].bold);
                let weight = if *heading || outlined || runs.first().is_some_and(|r| r.bold) {
                    FontWeight::SEMI_BOLD
                } else {
                    FontWeight::NORMAL
                };
                let simple_copy = newsletter
                    && uniform
                    && runs.len() == 1
                    && !runs[0].bold
                    && !accessible.contains('\n');
                // Build formatted text only when needed. A button outline must not
                // override emphasis on individual words in a mixed label.
                let rich = |name: &str, selectable: bool| {
                    let runs = runs.iter().map(|r| {
                        RichTextInline::Run(RichTextRun {
                            text: r.text.clone(),
                            is_bold: r.bold,
                            is_italic: r.italic,
                        })
                    });
                    RichTextBlock::new()
                        .automation_id("HtmlParagraph")
                        .automation_name(name)
                        .paragraphs(RichText::single_paragraph(runs))
                        .text_wrapping(TextWrapping::Wrap)
                        .font_size(size)
                        .is_text_selection_enabled(selectable)
                };
                let control = action
                    .as_ref()
                    .filter(|_| images.is_some() && !*footer_note);
                if *footer_note && uniform && *quote == 0 {
                    text(accessible)
                        .font_family("Segoe UI")
                        .automation_id("HtmlParagraph")
                        .is_text_selection_enabled(true)
                        .font_weight(weight)
                        .font_size(size)
                        .character_spacing(tracking)
                        .line_height(if newsletter && available >= 580. {
                            18.
                        } else {
                            19.
                        })
                        .margin(Thickness::new(0., if roomy { 36. } else { 12. }, 0., 0.))
                        .into()
                } else if *quote == 0
                    && (*centered
                        || outlined
                        || *secondary
                        || *heading
                        || *small
                        || control.is_some())
                {
                    let mut box_view = Border::new()
                        .horizontal_alignment(if *centered {
                            HorizontalAlignment::Center
                        } else {
                            HorizontalAlignment::Left
                        })
                        .margin(
                            if fine_print
                                || (control.is_some()
                                    && !*centered
                                    && !outlined
                                    && !*secondary
                                    && !*small)
                            {
                                Thickness::xy(0., 0.)
                            } else if outlined {
                                // 24 DIP line, 8 DIP padding on each side and a 1 DIP stroke.
                                if *centered {
                                    // Keep the main action next to its introductory copy.
                                    Thickness::new(0., 5., 0., 18.)
                                } else {
                                    Thickness::new(0., 10., 0., 13.)
                                }
                            } else {
                                Thickness::new(
                                    0.,
                                    if *compact_heading {
                                        3.
                                    } else if *heading && *centered {
                                        16. + section_gap
                                    } else if *heading {
                                        16.
                                    } else if *centered && !*small && !*secondary {
                                        2.
                                    } else {
                                        3.
                                    },
                                    0.,
                                    if *heading
                                        && *centered
                                        && roomy
                                        && matches!(
                                            blocks.get(position + 1),
                                            Some(Block::Placeholder {
                                                space: Some(_),
                                                image: true,
                                                ..
                                            })
                                        )
                                        && !compact_images
                                    {
                                        // The reserved illustration already has a top margin.
                                        3.
                                    } else if *heading && *centered {
                                        7.
                                    } else if *heading {
                                        8.
                                    } else {
                                        5.
                                    },
                                )
                            },
                        );
                    if *secondary || (control.is_some() && !outlined) {
                        box_view = box_view
                            .border_brush(ThemeBrush::Accent)
                            .border_thickness(Thickness::new(0., 0., 0., 1.));
                    } else if outlined {
                        box_view = box_view
                            .border_brush(ThemeBrush::Accent)
                            .border_thickness(1.)
                            .corner_radius(2.)
                            .padding(if control.is_some() {
                                Thickness::xy(0., 0.)
                            } else {
                                Thickness::xy(20., 8.)
                            });
                    }
                    let label: View = if uniform {
                        let label_spacing = if !outlined
                            && *quote == 0
                            && (caption || *secondary || (*heading && *compact_heading))
                        {
                            label_tracking(&accessible, available)
                        } else if control.is_some() {
                            0
                        } else {
                            tracking
                        };
                        let label = text(accessible)
                            .font_family("Segoe UI")
                            .automation_id("HtmlParagraph")
                            .is_text_selection_enabled(control.is_none())
                            .text_alignment(if *centered {
                                TextAlignment::Center
                            } else {
                                TextAlignment::Left
                            })
                            .font_size(size)
                            .character_spacing(label_spacing)
                            .line_height(if outlined {
                                24.
                            } else if fine_print && caption {
                                13.5
                            } else if fine_print {
                                17.
                            } else {
                                (size * 1.35).max(if *small { 18. } else { 24. })
                            })
                            .font_weight(weight);
                        if outlined || *secondary || control.is_some() {
                            label.foreground(ThemeBrush::AccentText).into()
                        } else {
                            label.into()
                        }
                    } else {
                        rich(&accessible, control.is_none()).into()
                    };
                    if let (Some(choice), Some(images)) = (control, images) {
                        let name = format!(
                            "{} · {}",
                            lang.pick("Zkontrolovat odkaz", "Review link"),
                            link_caption(choice, lang)
                        );
                        // Native button handles keyboard, touch and UI Automation.
                        // The text remains a separate paragraph for the reader.
                        let button = Button::new()
                            .automation_id("BodyReview")
                            .automation_name(name)
                            .style(ButtonStyle::Subtle)
                            .min_width(0.)
                            .min_height(0.)
                            .padding(0.)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .vertical_alignment(VerticalAlignment::Stretch)
                            .on_click(images.cx.message(Command::CheckLink(
                                images.epoch,
                                images.index,
                                choice.clone(),
                            )));
                        let label = Border::new()
                            .is_hit_test_visible(false)
                            .padding(if outlined {
                                Thickness::xy(20., 8.)
                            } else {
                                Thickness::xy(0., 0.)
                            })
                            .content(label);
                        box_view
                            .content(Grid::new().children((button, label)))
                            .into()
                    } else {
                        box_view.content(label).into()
                    }
                } else if *quote == 0 && simple_copy {
                    text(accessible)
                        .font_family("Segoe UI")
                        .automation_id("HtmlParagraph")
                        .is_text_selection_enabled(true)
                        .font_size(size)
                        .character_spacing(tracking)
                        .line_height(24.)
                        .into()
                } else {
                    paragraph_view(rich(&accessible, true), *quote)
                }
            }
            Block::Table { rows, cols, cells } => {
                let pair = *rows == 1 && *cols == 2 && cells.iter().all(|c| !c.header);
                if pair && available < 390. {
                    for cell in cells {
                        result.push(render(
                            &cell.content,
                            lang,
                            available,
                            logo,
                            true,
                            reveal.clone(),
                            images,
                        ));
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
                    // Allow more leading space on desktop while preserving a
                    // minimum content width before the cards switch to stacking.
                    let leading = (available / 2. - 280.).clamp(7., 20.);
                    let gutter = (available / 2. - 270.).clamp(7., 30.);
                    for cell in [left, right] {
                        // Balance the extra gutter on the inner edges so both
                        // plans have the same room for labels and buttons.
                        let (inset, end) = if cell.col == 0 {
                            (leading, 7. + gutter - leading)
                        } else {
                            (gutter, 7.)
                        };
                        for (row, block) in cell.content.iter().enumerate() {
                            if matches!(block, Block::Link(_)) {
                                continue;
                            }
                            // Shift the primary action toward the terms, keeping the
                            // same total row height and a larger gap before the alternate.
                            let primary = matches!(
                                block,
                                Block::Paragraph {
                                    emphasis: true,
                                    secondary: false,
                                    ..
                                }
                            );
                            items.push(
                                Border::new()
                                    .grid_column(cell.col as i32)
                                    .grid_row(row as i32)
                                    .vertical_alignment(VerticalAlignment::Top)
                                    .padding(Thickness::new(
                                        inset,
                                        if row == 0 {
                                            // Move space below the plan heading without
                                            // shifting the terms or the actions below it.
                                            4.
                                        } else if primary {
                                            2.
                                        } else {
                                            5.
                                        },
                                        end,
                                        if row == 0 || primary {
                                            8.
                                        } else if row + 1 == cell.content.len() {
                                            7.
                                        } else {
                                            5.
                                        },
                                    ))
                                    .content(render(
                                        std::slice::from_ref(block),
                                        lang,
                                        available / 2. - inset - end - 2.,
                                        logo,
                                        true,
                                        reveal.clone(),
                                        images,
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
                let compact = cells.iter().any(|c| c.header) && available < 102. * *cols as f64;
                let inset = if compact { 4. } else { 7. };
                let minimum = if compact { 86. } else { 92. };
                let table_width = available.max(minimum * *cols as f64 / narrowest as f64);
                let columns = table_columns(cells, *cols, table_width);
                let cells = cells
                    .iter()
                    .map(|c| {
                        let width: f64 = columns.widths[c.col..c.col + c.across].iter().sum();
                        let content = render(
                            &c.content,
                            lang,
                            width - 2. * (inset + 1.),
                            logo,
                            true,
                            reveal.clone(),
                            images,
                        );
                        let content: View = if c.across == 1 && columns.numeric[c.col] {
                            StackPanel::new()
                                .horizontal_alignment(HorizontalAlignment::Right)
                                .children(vec![content])
                                .into()
                        } else {
                            content
                        };
                        let cell = Border::new()
                            .grid_row(c.row as i32)
                            .grid_column(c.col as i32)
                            .grid_row_span(c.down as i32)
                            .grid_column_span(c.across as i32)
                            .border_brush(ThemeBrush::CardStroke)
                            .border_thickness(if pair { 0. } else { 0.5 })
                            .padding(Thickness::xy(inset, 7.))
                            .content(content);
                        if c.header {
                            cell.background(ThemeBrush::CardBackground).into()
                        } else {
                            cell.into()
                        }
                    })
                    .collect::<Vec<View>>();
                let table = Grid::new()
                    .rows(vec![G::Auto; *rows])
                    .columns(columns.widths.into_iter().map(G::Star).collect::<Vec<_>>())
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
                cid: Some(id),
                label,
                ..
            } if let Some(images) = images
                && let Some(image) = images.state.data.get(id) =>
            {
                let width = f64::from(image.width).min(available.max(1.)).min(720.);
                let height =
                    (width * f64::from(image.height) / f64::from(image.width)).clamp(1., 640.);
                let event = |ok| {
                    images
                        .cx
                        .message(Command::Network(connected::Request::InlineDisplay(
                            images.epoch,
                            images.request,
                            images.index,
                            id.clone(),
                            ok,
                        )))
                };
                let alt = label
                    .split_once(" · ")
                    .map_or(lang.pick("Vložený obrázek", "Inline image"), |(_, s)| s);
                let mut native = Image::new()
                    .source_data(EncodedImage::new(image.data.clone()))
                    .automation_id("InlinePicture")
                    .automation_name(alt)
                    .stretch(Stretch::Uniform)
                    .width(width)
                    .height(height)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .on_failed(event(false));
                if !images.state.opened.contains(id) {
                    native = native.on_opened(event(true));
                }
                native.into()
            }
            Block::Placeholder {
                label, logo: true, ..
            } if logo && images.is_some() => {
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
            } if images.is_some() => Button::new()
                .on_click(reveal.clone())
                .content(
                    TextBlock::new()
                        .text_wrapping(TextWrapping::Wrap)
                        .text(format!("{} · {label}", lang.pick("Zobrazit", "Show"))),
                )
                .into(),
            Block::Placeholder {
                label,
                space: Some(size),
                image: true,
                ..
            } if !compact_images && available >= 200. => {
                // Only numeric geometry crosses from the message into this
                // native card. Let long alternative text extend it vertically.
                let first = leading_image;
                leading_image = false;
                let cover = first
                    && (size.1 != 0
                        || (newsletter
                            && !blocks[..position]
                                .iter()
                                .any(|b| matches!(b, Block::Paragraph { heading: true, .. }))));
                let height = if cover {
                    let other = blocks[position + 1..]
                        .iter()
                        .filter_map(|b| match b {
                            Block::Placeholder {
                                image: true,
                                space: Some(size),
                                ..
                            } => Some(crate::html::image_space::height(*size, available)),
                            _ => None,
                        })
                        .sum();
                    crate::html::image_space::cover_height(*size, available, other)
                } else {
                    crate::html::image_space::height(*size, available)
                };
                Border::new()
                    .min_height(height)
                    .margin(Thickness::xy(0., if roomy { 16. } else { 0. }))
                    .border_thickness(1.)
                    .border_brush(ThemeBrush::CardStroke)
                    .background(ThemeBrush::CardBackground)
                    .corner_radius(8.)
                    .padding(14.)
                    .content(
                        StackPanel::new()
                            .spacing(10.)
                            // Center the caption itself on tall covers, accounting for the icon.
                            .margin(Thickness::new(
                                0.,
                                0.,
                                0.,
                                if height > 320. && size.1 != 0 {
                                    38.
                                } else {
                                    0.
                                },
                            ))
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((
                                FontIcon::new()
                                    .glyph("\u{e8b9}")
                                    .font_size(28.)
                                    .horizontal_alignment(HorizontalAlignment::Center),
                                text(label)
                                    .automation_id("HtmlNotice")
                                    .font_size(14.)
                                    .text_alignment(TextAlignment::Center),
                            )),
                    )
                    .into()
            }
            Block::Placeholder { label, .. } if is_hidden && after_note => Border::new()
                .horizontal_alignment(HorizontalAlignment::Left)
                .border_brush(ThemeBrush::CardStroke)
                .border_thickness(1.)
                .corner_radius(4.)
                // The native text line already supplies vertical leading. Keep
                // the full warning between the legal note and the footer links.
                .padding(Thickness::xy(
                    6.,
                    if newsletter && available >= 580. {
                        0.
                    } else {
                        2.
                    },
                ))
                .content(text(label).automation_id("HtmlNotice").font_size(13.))
                .into(),
            Block::Placeholder { label, .. } => Border::new()
                .background(ThemeBrush::CardBackground)
                .border_thickness(1.)
                .border_brush(ThemeBrush::CardStroke)
                .corner_radius(5.)
                .padding(Thickness::xy(8., if grouped[position] { 4. } else { 8. }))
                .content(text(label).automation_id("HtmlNotice").font_size(12.))
                .into(),
            Block::Rule => Border::new()
                .height(1.)
                .background(ThemeBrush::CardStroke)
                .into(),
        };
        if after_note
            && (fine_print || is_hidden)
            && let Some(first) = result.pop()
        {
            result.push(
                StackPanel::new()
                    .spacing(0.)
                    .children(vec![first, v])
                    .into(),
            );
            after_note = !(fine_print && previous_fine_print);
            previous_fine_print = fine_print;
        } else {
            if matches!(
                b,
                Block::Paragraph {
                    footer_note: true,
                    ..
                }
            ) {
                after_note = true;
            }
            previous_fine_print = fine_print;
            result.push(v);
        }
    }
    StackPanel::new().spacing(10.).children(result).into()
}

pub(super) fn destinations(
    blocks: &[Block],
    lang: Language,
    cx: &Ctx,
    epoch: u64,
    index: usize,
) -> Option<View> {
    let hosts = crate::html::domains::collect(blocks);
    if hosts.is_empty() {
        return None;
    }
    let mut items: Vec<View> = vec![
        text(lang.pick("Cíle odkazů ve zprávě", "Link destinations in this message"))
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
    ];
    let mut number = 0;
    for host in hosts {
        host_lines(&mut items, lang, &host, "HtmlLinkTarget");
        let count = host.reviews.len();
        let mut controls = Vec::<View>::new();
        for choice in host.reviews {
            if let Some(warning) = label_warning(&choice, &host.ascii, lang, "LinkMismatch") {
                controls.push(warning);
            }
            let label = link_caption(&choice, lang);
            let name = format!(
                "{} · {label}",
                lang.pick("Zkontrolovat odkaz", "Review link")
            );
            controls.push(
                Button::new()
                    .automation_id(format!("ReviewLink{number}"))
                    .automation_name(&name)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Left)
                    .content(text(&name).is_text_selection_enabled(false))
                    .on_click(cx.message(Command::CheckLink(epoch, index, choice)))
                    .into(),
            );
            number += 1;
        }
        if count > 3 {
            let label = format!(
                "{} · {count}",
                lang.pick("Zkontrolovat odkazy", "Review links")
            );
            items.push(
                Expander::new()
                    .automation_id("ReviewList")
                    .automation_name(&label)
                    .header(text(&label).is_text_selection_enabled(false))
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .content(StackPanel::new().spacing(6.).children(controls))
                    .into(),
            );
        } else {
            items.extend(controls);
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

fn host_lines(
    items: &mut Vec<View>,
    lang: Language,
    host: &crate::html::domains::Destination,
    id: &'static str,
) {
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
            .automation_id(id)
            .automation_name(&name)
            .paragraphs(RichText::single_paragraph(runs))
            .text_wrapping(TextWrapping::Wrap)
            .font_size(14.)
            .is_text_selection_enabled(true)
            .into(),
    );
    if let Some(name) = &host.unicode {
        items.push(
            text(format!("Unicode · {name}"))
                .automation_id("HtmlLinkUnicode")
                .font_size(14.)
                .into(),
        );
    }
}
fn label_warning(
    choice: &crate::html::Review,
    target: &str,
    lang: Language,
    id: &'static str,
) -> Option<View> {
    let claimed = crate::html::domains::different_label_host(&choice.label, target)?;
    let message = lang.pick(
        "Popisek uvádí jiného hostitele",
        "The label shows a different host",
    );
    Some(
        Border::new()
            .background(ThemeBrush::SystemCriticalBackground)
            .padding(10.)
            .corner_radius(6.)
            .content(
                text(format!("{message} · {claimed}"))
                    .automation_id(id)
                    .font_weight(FontWeight::SEMI_BOLD),
            )
            .into(),
    )
}

fn link_caption(choice: &crate::html::Review, lang: Language) -> String {
    let label = choice
        .label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if label.is_empty() {
        return lang.pick("Odkaz bez popisku", "Unlabelled link").to_owned();
    }
    if label.chars().count() > 90 {
        format!("{}…", label.chars().take(89).collect::<String>())
    } else {
        label
    }
}

pub(super) fn review(
    cx: &Ctx,
    l: Language,
    choice: &std::sync::Arc<crate::html::Review>,
    failed: bool,
    live: bool,
) -> View {
    let back = l.pick("Zpět ke zprávě", "Back to message");
    let mut items: Vec<View> = vec![
        Button::new()
            .automation_id("CancelLink")
            .content(back)
            .on_click(cx.message(Command::CancelLink))
            .into(),
        text(l.pick("Kontrola odkazu", "Review link"))
            .font_size(22.)
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
        text(l.pick("Popisek ze zprávy", "Label from message"))
            .font_size(13.)
            .into(),
        text(link_caption(choice, l))
            .automation_id("ReviewLabel")
            .into(),
    ];
    let host = crate::html::domains::destination(&choice.address);
    host_lines(&mut items, l, &host, "ReviewHost");
    if let Some(warning) = label_warning(choice, &host.ascii, l, "ReviewMismatch") {
        items.push(warning);
    }
    items.push(
        text(l.pick("Úplná adresa HTTPS", "Full HTTPS address"))
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
    );
    items.push(text(&choice.address).automation_id("ReviewAddress").into());
    if failed {
        items.push(
            text(l.pick(
                "Prohlížeč se nepodařilo otevřít.",
                "Could not open the browser.",
            ))
            .into(),
        );
    } else if live {
        items.push(
            text(l.pick(
                "Po potvrzení se adresa otevře ve výchozím prohlížeči.",
                "Confirm to open this address in your default browser.",
            ))
            .into(),
        );
        items.push(
            Button::new()
                .automation_id("ConfirmLink")
                .content(l.pick("Otevřít v prohlížeči", "Open in browser"))
                .on_click(cx.message(Command::ConfirmLink(choice.clone())))
                .into(),
        );
    } else {
        items.push(
            text(l.pick(
                "V ukázce nelze otevřít prohlížeč.",
                "Opening a browser is disabled in this demo.",
            ))
            .automation_id("ReviewOffline")
            .into(),
        );
    }
    ScrollViewer::new()
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .content(StackPanel::new().spacing(12.).margin(18.).children(items))
        .into()
}

#[cfg(test)]
mod tests {
    use super::{Block, icon_groups};

    #[test]
    fn invoice_columns_fit_and_preserve_spans() {
        let doc = crate::html::document(1, crate::language::Language::Cs);
        let cells = doc
            .iter()
            .find_map(|b| match b {
                Block::Table { cells, .. } => Some(cells),
                _ => None,
            })
            .unwrap();
        for width in [368., 402., 456., 640.] {
            let layout = super::table_columns(cells, 4, width);
            assert_eq!(layout.numeric, [false, true, true, true]);
            assert!((layout.widths.iter().sum::<f64>() - width).abs() < 0.001);
            assert!(layout.widths.iter().all(|w| *w >= 64.));
            assert!(layout.widths[1] < layout.widths[3]);
            if width >= 402. {
                assert!(
                    layout.widths[0] >= 110.
                        && layout.widths[2] >= 105.
                        && layout.widths[3] >= 105.
                );
            }
        }
    }

    #[test]
    fn mixed_values_and_presentation_tables_keep_text_alignment() {
        let doc = crate::html::document(1, crate::language::Language::En);
        let mut cells = doc
            .into_iter()
            .find_map(|b| match b {
                Block::Table { cells, .. } => Some(cells),
                _ => None,
            })
            .unwrap();
        let value = cells.iter_mut().find(|c| c.col == 1 && !c.header).unwrap();
        if let Block::Paragraph { runs, .. } = &mut value.content[0] {
            runs[0].text = "10 boxes".into();
        }
        assert!(!super::table_columns(&cells, 4, 400.).numeric[1]);
        for cell in &mut cells {
            cell.header = false;
        }
        let layout = super::table_columns(&cells, 4, 400.);
        assert_eq!(layout.numeric, [false; 4]);
        assert_eq!(layout.widths, [100.; 4]);
    }

    fn card(image: bool) -> Block {
        Block::Placeholder {
            label: String::new(),
            image,
            space: None,
            cid: None,
            logo: false,
        }
    }

    #[test]
    fn compact_labels_preserve_narrow_multiline_and_complex_script_spacing() {
        for label in [
            "Český tarif",
            "Plan – 10 €",
            "Monthly →",
            "Monthly ❯",
            "❮ Zpět",
        ] {
            assert_eq!(super::label_tracking(label, 240.), -18);
            assert_eq!(super::label_tracking(label, 239.), 0);
        }
        for label in ["two\nlines", "c\u{030c}", "العربية", "文字", "a\u{200d}b"] {
            assert_eq!(super::label_tracking(label, 600.), 0);
        }
    }

    #[test]
    fn only_tighten_notices_between_icons() {
        let blocks = [
            card(false),
            card(true),
            card(false),
            card(true),
            card(true),
            card(false),
        ];
        assert_eq!(icon_groups(&blocks), [false, true, true, true, true, false]);
    }

    #[test]
    fn separate_icons_across_visible_content() {
        let mut illustration = card(true);
        if let Block::Placeholder { space, .. } = &mut illustration {
            *space = Some((480, 240));
        }
        let mut inline = card(true);
        if let Block::Placeholder { cid, .. } = &mut inline {
            *cid = Some("local".into());
        }
        for divider in [Block::Rule, illustration, inline] {
            assert_eq!(icon_groups(&[card(true), divider, card(true)]), [false; 3]);
        }
    }
}
