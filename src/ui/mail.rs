use super::*;

#[derive(Clone, Default)]
pub(super) struct RowRefs(
    Rc<std::cell::RefCell<std::collections::HashMap<usize, ElementRef<Button>>>>,
);
impl RowRefs {
    pub(super) fn button(&self, id: usize) -> ElementRef<Button> {
        self.0.borrow_mut().entry(id).or_default().clone()
    }
}

// Reactor compares the source callbacks by identity. Recreating them when
// only reader state changes schedules every realized row for reconciliation.
pub(super) struct CachedRows {
    items: Rc<Vec<Rc<Item>>>,
    rows: Rc<Vec<usize>>,
    appearance: Appearance,
    source: VirtualSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Appearance {
    theme: WindowTheme,
    interactive: bool,
    read_only: bool,
    selected: Option<usize>,
    epoch: u64,
    compact: bool,
    initials: bool,
    addresses: bool,
    lang: Language,
    revision: u64,
}
#[derive(Clone)]
struct RowStyle {
    appearance: Appearance,
    sender: LocalSender<Command>,
    refs: RowRefs,
    rows: Rc<Vec<usize>>,
}
// A change of selection invalidates the virtual source. Give each realized
// row its own inputs so Reactor can skip rebuilding unrelated buttons,
// key handlers and text. RowRefs and the sender belong to the parent Client.
#[derive(Clone)]
struct RowInput {
    style: RowStyle,
    position: usize,
    item: Rc<Item>,
    group: Option<String>,
}

impl PartialEq for RowInput {
    fn eq(&self, other: &Self) -> bool {
        self.position == other.position
            && Rc::ptr_eq(&self.item, &other.item)
            && self.group == other.group
            && self.style.appearance == other.style.appearance
            && Rc::ptr_eq(&self.style.rows, &other.style.rows)
            && Rc::ptr_eq(&self.style.refs.0, &other.style.refs.0)
    }
}

struct MessageRow;
impl Component for MessageRow {
    type Input = RowInput;
    type Message = ();

    fn create(_: &RowInput, _: &ComponentContext<Self>) -> Self {
        Self
    }

    fn view(&self, input: &RowInput, _: &mut ViewContext<Self>) -> View {
        let n = input.position;
        input
            .style
            .render(n, input.style.rows[n], &input.item, input.group.as_deref())
    }
}

impl RowStyle {
    fn render(&self, n: usize, i: usize, item: &Item, group: Option<&str>) -> View {
        let l = self.appearance.lang;
        let m = &item.mail;
        let from = if self.appearance.read_only
            && item.to.is_empty()
            && matches!(item.folder, Folder::Sent | Folder::Drafts)
        {
            item.folder.label(l).to_owned()
        } else {
            sender_name(item, l)
        };
        let label = item.origin.label(l);
        let accessible_from = label.map_or_else(|| from.clone(), |tag| format!("{tag} · {from}"));
        let selected = self.appearance.selected == Some(i);
        let state = if m.unread {
            l.pick("Nepřečtená", "Unread")
        } else {
            l.pick("Přečtená", "Read")
        };
        let weight = if m.unread {
            FontWeight::SEMI_BOLD
        } else {
            FontWeight::NORMAL
        };
        let act = |a| self.sender.message(Command::Mail(self.appearance.epoch, a));
        let subject = subject(item, l);
        let mut byline: Vec<View> = vec![
            inline(&from).grid_column(1).font_weight(weight).into(),
            inline(&m.time).grid_column(2).font_size(12.).into(),
        ];
        if let Some(tag) = label {
            byline.push(
                inline(tag)
                    .font_size(12.)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(ThemeBrush::AccentText)
                    .automation_id(format!("ExternalLabel{i}"))
                    .into(),
            );
        }
        let mut lines: Vec<View> = vec![
            Grid::new()
                .columns([G::Auto, G::STAR, G::Auto])
                .column_spacing(if label.is_some() { 4. } else { 2. })
                .children(byline)
                .into(),
        ];
        let mut head = vec![inline(subject).font_weight(weight).into()];
        if m.attachment {
            head.push(
                icon(Symbol::Attach)
                    .grid_column(1)
                    .automation_name(l.pick("Příloha", "Attachment"))
                    .into(),
            );
        }
        lines.push(
            Grid::new()
                .columns([G::STAR, G::Auto])
                .children(head)
                .into(),
        );
        if self.appearance.addresses || (self.appearance.read_only && m.preview.is_empty()) {
            lines.push(
                TextBlock::new()
                    .font_size(12.)
                    .text_wrapping(TextWrapping::Wrap)
                    .text(if matches!(item.folder, Folder::Sent | Folder::Drafts) {
                        &item.to
                    } else {
                        &m.from
                    })
                    .into(),
            );
        } else {
            lines.push(inline(&m.preview).font_size(12.).into());
        }
        let mut children: Vec<View> = vec![
            StackPanel::new()
                .grid_column(2)
                .spacing(3.)
                .children(lines)
                .into(),
        ];
        if m.unread {
            children.push(inline("●").font_size(11.).foreground(AZURE).into());
        }
        if self.appearance.initials {
            children.push(
                initials(&from, 32.)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .into(),
            );
        }
        let up = n.checked_sub(1).map(|p| self.refs.button(self.rows[p]));
        let down = self.rows.get(n + 1).map(|&id| self.refs.button(id));
        let (sender, epoch, revision) = (
            self.sender.clone(),
            self.appearance.epoch,
            self.appearance.revision,
        );
        let (read_only, folder) = (self.appearance.read_only, item.folder);
        let host =
            Border::new().on_preview_key_down(RoutedCallback::new(move |key: KeyEventInfo| {
                if key.modifiers != InputModifiers::NONE {
                    return false;
                }
                match key.key {
                    VirtualKey::UP | VirtualKey::DOWN => {
                        let neighbor = if key.key == VirtualKey::UP {
                            &up
                        } else {
                            &down
                        };
                        if let Some(button) = neighbor {
                            // Let the parent ScrollViewer process the arrow as well.
                            let _ = button.request_focus();
                            false
                        } else {
                            true
                        }
                    }
                    VirtualKey::DELETE | VirtualKey::BACK => {
                        if read_only || key.status.was_down {
                            return true;
                        }
                        let target = match key.key {
                            VirtualKey::DELETE if folder != Folder::Deleted => Folder::Deleted,
                            VirtualKey::BACK if folder == Folder::Inbox => Folder::Archive,
                            _ => return true,
                        };
                        sender.send(Command::RowMove(epoch, revision, i, target))
                    }
                    _ => false,
                }
            }));
        let open = Button::new()
            .element_ref(&self.refs.button(i))
            .is_enabled(self.appearance.interactive)
            .automation_id(format!("PilotMessage{i}"))
            .style(ButtonStyle::Subtle)
            .padding(Thickness::xy(5., 9.))
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .automation_name(format!(
                "{state} · {accessible_from} · {subject} · {}{}",
                m.time,
                if m.attachment {
                    l.pick(" · Příloha", " · Attachment")
                } else {
                    ""
                }
            ))
            .on_click(act(Action::Open(i)))
            .content(
                Grid::new()
                    .columns([
                        G::Pixel(12.),
                        G::Pixel(if self.appearance.initials { 40. } else { 0. }),
                        G::STAR,
                    ])
                    .children(children),
            );
        let mut actions: Vec<View> = vec![host.content(open).into()];
        if !self.appearance.read_only && matches!(item.folder, Folder::Inbox | Folder::Archive) {
            let label = l.pick("Nahlásit spam", "Report spam");
            actions.push(
                tool(Symbol::ReportHacked, label, false)
                    .is_enabled(self.appearance.interactive)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .automation_name(format!("{label} · {subject}"))
                    .on_click(act(Action::Report(i)))
                    .tooltip(label),
            );
        }
        let mut row = Border::new()
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(Thickness::new(0., 0., 0., 1.))
            // Reserve the selection stripe without moving the hit target.
            .padding(Thickness::new(3., 0., 0., 0.))
            .content(Grid::new().columns([G::STAR, G::Auto]).children(actions));
        if selected {
            row = row
                .border_brush(AZURE)
                .border_thickness(Thickness::new(3., 0., 0., 0.))
                .padding(Thickness::new(0., 0., 0., 1.))
                .background(selection(self.appearance.theme));
        }
        if let Some(name) = group {
            StackPanel::new()
                .children((
                    inline(name)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .font_size(12.)
                        .margin(Thickness::xy(
                            if self.appearance.compact { 10. } else { 16. },
                            6.,
                        )),
                    row,
                ))
                .into()
        } else {
            row.into()
        }
    }
}

impl Client {
    pub(super) fn list(&self, cx: &mut Ctx, width: f64) -> View {
        let a = self.session.active();
        let interactive = self.width > 680. || a.selected.is_none();
        let l = self.lang;
        let searching = self
            .connection
            .account
            .as_ref()
            .is_some_and(|a| a.search.is_some());
        let heading = if a.query.trim().is_empty() && !searching {
            self.connection
                .account
                .as_ref()
                .and_then(|a| a.other.as_ref())
                .map_or(a.folder.label(l), |f| f.display_name.as_str())
        } else {
            l.pick("Výsledky", "Results")
        };
        let filter = l.pick("Jen nepřečtené", "Unread only");
        let order = if a.reverse {
            l.pick("Od nejnovějších", "Newest first")
        } else {
            l.pick("Od nejstarších", "Oldest first")
        };
        let mut toggle =
            tool(Symbol::Filter, filter, width >= 370.).on_click(self.act(cx, Action::Unread));
        if a.unread {
            toggle = toggle.style(ButtonStyle::Accent);
        }
        let header = Grid::new()
            .columns([G::STAR, G::Auto])
            .margin(Thickness::xy(12., 0.))
            .min_height(50.)
            .children((
                title(heading).automation_id(if searching {
                    "PilotResults".to_owned()
                } else {
                    format!("PilotList{:?}", a.folder)
                }),
                hbox(3.).grid_column(1).children((
                    toggle.is_enabled(interactive).tooltip(filter),
                    tool(
                        if a.reverse { Symbol::Up } else { Symbol::Sort },
                        order,
                        false,
                    )
                    .is_enabled(interactive)
                    .on_click(self.act(cx, Action::Reverse))
                    .tooltip(order),
                )),
            ));
        let list: View = if a.visible.is_empty() {
            self.row_source.take();
            let previous = self.connection.search.unsuccessful();
            text(if previous {
                l.pick(
                    "Předchozí seznam je prázdný.",
                    "The previous list is empty.",
                )
            } else if a.query.trim().is_empty() && !a.unread && !searching {
                l.pick("Složka je prázdná.", "This folder is empty.")
            } else {
                l.pick("Žádné výsledky.", "No results.")
            })
            .automation_id(if previous {
                "PreviousEmpty"
            } else if searching && a.items.is_empty() {
                "SearchEmpty"
            } else if a.query.trim().is_empty() && !a.unread && !searching {
                "PilotEmpty"
            } else {
                "NoMatches"
            })
            .margin(16.)
            .into()
        } else {
            let appearance = Appearance {
                theme: self.theme,
                interactive,
                read_only: a.read_only,
                selected: a.selected,
                epoch: self.session.epoch,
                compact: width < 300.,
                initials: self.initials && width >= 285.,
                addresses: self.addresses,
                lang: l,
                revision: self.session.revision,
            };
            let mut cache = self.row_source.borrow_mut();
            let source = if let Some(current) = cache.as_ref()
                && current.appearance == appearance
                && Rc::ptr_eq(&current.items, &a.items)
                && Rc::ptr_eq(&current.rows, &a.visible)
            {
                current.source.clone()
            } else {
                let style = RowStyle {
                    appearance,
                    sender: cx.sender(),
                    refs: self.row_refs.clone(),
                    rows: a.visible.clone(),
                };
                let items = a.items.clone();
                let identities = items.clone();
                let keys = a.visible.clone();
                let rows = keys.clone();
                let source = VirtualSource::new(
                    self.session.revision,
                    rows.len(),
                    move |n| identities[keys[n]].mail.id.clone(),
                    move |n| {
                        let id = rows[n];
                        let date = |i: usize| {
                            if items[i].mail.time.contains(':') {
                                l.pick("Dnes", "Today")
                            } else {
                                items[i].mail.time.as_str()
                            }
                        };
                        let label = date(id);
                        let group = (n == 0 || date(rows[n - 1]) != label).then_some(label);
                        let mut local = style.clone();
                        local.appearance.selected =
                            appearance.selected.filter(|&active| active == id);
                        View::component::<MessageRow>(RowInput {
                            style: local,
                            position: n,
                            item: items[id].clone(),
                            group: group.map(str::to_owned),
                        })
                    },
                );
                *cache = Some(CachedRows {
                    items: a.items.clone(),
                    rows: a.visible.clone(),
                    appearance,
                    source: source.clone(),
                });
                source
            };
            ScrollViewer::new()
                .automation_id("Messages")
                .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                .content(ItemsRepeater::new().virtual_source(source))
                .into()
        };
        Grid::new()
            .rows([G::Auto, G::Auto, G::STAR])
            .children((
                header,
                self.search_summary(cx, interactive),
                Border::new().grid_row(2).content(list),
            ))
            .into()
    }

    pub(super) fn detail(&self, cx: &Ctx, width: f64) -> View {
        let a = self.session.active();
        let l = self.lang;
        let Some(i) = a.selected else {
            return StackPanel::new()
                .spacing(10.)
                .margin(20.)
                .vertical_alignment(VerticalAlignment::Center)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    FontIcon::new()
                        .glyph("\u{E8C3}")
                        .font_size(38.)
                        .foreground(ThemeBrush::AccentText)
                        .horizontal_alignment(HorizontalAlignment::Center),
                    title(l.pick("Vyberte zprávu", "Select a message"))
                        .horizontal_alignment(HorizontalAlignment::Center),
                    TextBlock::new()
                        .text(if a.read_only {
                            l.pick(
                                "Otevření nezmění stav přečtení.",
                                "Opening a message keeps its read status.",
                            )
                        } else {
                            l.pick(
                                "Zde si ji můžete přečíst a odpovědět na ni.",
                                "Read and reply to it here.",
                            )
                        })
                        .text_wrapping(TextWrapping::Wrap)
                        .horizontal_alignment(HorizontalAlignment::Center),
                ))
                .into();
        };
        let item = &a.items[i];
        if !a.read_only && item.folder == Folder::Drafts {
            return Grid::new()
                .keyed_children([keyed(item.mail.id.clone(), self.editor(cx, i, item))])
                .into();
        }
        self.reader(cx, i, item, width)
    }

    fn reader(&self, cx: &Ctx, i: usize, item: &Item, width: f64) -> View {
        let l = self.lang;
        if let Some((review, failed)) = &self.review {
            return document::review(
                cx,
                l,
                review,
                *failed,
                self.live_links
                    && self.connection.account.is_some()
                    && self.session.active().read_only,
            );
        }
        let key = self.analysis_key(i);
        if self.inspector.target == Some(key) {
            return self.inspector_panel(cx, key, item);
        }
        let m = &item.mail;
        let single = self.width <= 680.;
        let reply = l.pick("Odpovědět", "Reply");
        let close = if single {
            l.pick("Zpět na seznam", "Back to list")
        } else {
            l.pick("Zavřít zprávu", "Close message")
        };
        let back = tool(
            if single { Symbol::Back } else { Symbol::Cancel },
            close,
            false,
        )
        .automation_id("ReaderBack")
        .on_click(self.act(cx, Action::Close))
        .tooltip(close);
        let read_only = self.session.active().read_only;
        let bar = if read_only {
            let mut actions = Vec::new();
            if self.report_target(i).is_some() {
                let name = l.pick("Nahlásit nebo přesunout", "Report or move");
                actions.push(
                    tool(Symbol::ReportHacked, name, false)
                        .automation_id("OpenReport")
                        .on_click(cx.message(Command::Reporting(reporting::Event::Open(
                            self.analysis_key(i),
                        ))))
                        .tooltip(name),
                );
            }
            if item.folder == Folder::Drafts
                && !self.parked_draft()
                && self.connection.writing.is_none()
                && self.connection.account.as_ref().is_some_and(|a| {
                    !a.is_proton() && a.folder == Folder::Drafts && a.search.is_none()
                })
            {
                actions.push(
                    Button::new()
                        .content(l.pick("Upravit", "Edit"))
                        .automation_id("ResumeServerDraft")
                        .is_enabled(
                            self.connection.resume_task.is_none()
                                && self.connection.task.is_none()
                                && self.connection.body_task.is_none(),
                        )
                        .on_click(cx.message(Command::ResumeDraft(
                            self.session.epoch,
                            self.connection.body_request,
                            i,
                        )))
                        .into(),
                );
            }
            if item.folder != Folder::Drafts
                && self.connection.writing.is_none()
                && !self.parked_draft()
            {
                for (symbol, label, id, action) in [
                    (Symbol::MailReply, reply, "LocalReply", Action::Reply(i)),
                    (
                        Symbol::MailReplyAll,
                        l.pick("Odpovědět všem", "Reply all"),
                        "LocalReplyAll",
                        Action::ReplyAll(i),
                    ),
                    (
                        Symbol::MailForward,
                        l.pick("Přeposlat", "Forward"),
                        "LocalForward",
                        Action::Forward(i),
                    ),
                ] {
                    actions.push(
                        tool(symbol, label, false)
                            .automation_id(id)
                            .is_enabled(
                                self.connection.body_task.is_none()
                                    && self.connection.body_error.is_none()
                                    && self.connection.task.is_none(),
                            )
                            .on_click(cx.message(Command::Prepare(self.session.epoch, action)))
                            .tooltip(label),
                    );
                }
            }
            actions.push(self.inspector.menu(cx, self.analysis_key(i), l));
            Grid::new()
                .columns([G::Auto, G::STAR, G::Auto])
                .column_spacing(6.)
                .children((
                    back,
                    inline(if self.connection.body_task.is_some() {
                        l.pick("Načítám…", "Loading…")
                    } else if item.html.is_some() {
                        l.pick("Formátovaná zpráva", "Formatted message")
                    } else {
                        l.pick("Prostý text", "Plain text")
                    })
                    .grid_column(1)
                    .automation_id(
                        if item.html.is_some()
                            && self.connection.body_task.is_none()
                            && self.connection.body_error.is_none()
                        {
                            "PilotBody"
                        } else {
                            "ReaderMode"
                        },
                    ),
                    hbox(3.).grid_column(2).children(actions),
                ))
                .into()
        } else {
            let mut tools = vec![
                tool(Symbol::MailReply, reply, width >= 435.)
                    .on_click(self.act(cx, Action::Reply(i)))
                    .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
                        AcceleratorKey::R,
                        AcceleratorModifiers::Control,
                        self.act(cx, Action::Reply(i)),
                    )]))
                    .tooltip(reply),
            ];
            let (symbol, caption, id) = if m.unread {
                (
                    Symbol::Read,
                    l.pick("Označit jako přečtené", "Mark as read"),
                    "MarkRead",
                )
            } else {
                (
                    Symbol::Mail,
                    l.pick("Označit jako nepřečtené", "Mark as unread"),
                    "MarkUnread",
                )
            };
            tools.push(
                tool(symbol, caption, false)
                    .automation_id(id)
                    .on_click(self.act(cx, Action::SetUnread(i, !m.unread)))
                    .tooltip(caption),
            );
            if matches!(
                item.folder,
                Folder::Junk | Folder::Archive | Folder::Deleted
            ) {
                tools.push(labeled(
                    Symbol::MoveToFolder,
                    l.pick("Do Doručené", "Move to Inbox"),
                    false,
                    self.act(cx, Action::Move(i, Folder::Inbox)),
                ));
            } else {
                tools.push(labeled(
                    Symbol::Folder,
                    l.pick("Archivovat", "Archive"),
                    false,
                    self.act(cx, Action::Move(i, Folder::Archive)),
                ));
            }
            if item.folder != Folder::Deleted {
                tools.push(labeled(
                    Symbol::Delete,
                    l.pick("Odstranit", "Delete"),
                    false,
                    self.act(cx, Action::Move(i, Folder::Deleted)),
                ));
            }
            if matches!(item.folder, Folder::Inbox | Folder::Archive) {
                tools.push(labeled(
                    Symbol::ReportHacked,
                    l.pick("Nahlásit spam", "Report spam"),
                    width >= 533.,
                    self.act(cx, Action::Report(i)),
                ));
            }
            tools.push(self.inspector.menu(cx, self.analysis_key(i), l));
            if single {
                tools.insert(0, back);
                hbox(6.).children(tools).into()
            } else {
                Grid::new()
                    .columns([G::STAR, G::Auto])
                    .children((
                        hbox(6.).children(tools),
                        Border::new().grid_column(1).content(back),
                    ))
                    .into()
            }
        };
        let mut pieces: Vec<View> = vec![
            text(subject(item, l))
                .automation_id("HtmlReady")
                .font_size(21.)
                .font_weight(FontWeight::SEMI_BOLD)
                .automation_heading_level(AutomationHeadingLevel::Level1)
                .into(),
            Grid::new()
                .columns([G::Pixel(44.), G::STAR, G::Auto])
                .column_spacing(6.)
                .children((
                    initials(&m.name, 40.),
                    text(&m.name)
                        .automation_id("MessageDisplayName")
                        .automation_name(&m.name)
                        .max_lines(2)
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center),
                    inline(&m.time).grid_column(2).font_size(12.),
                ))
                .into(),
            text(format!(
                "{}  {}",
                l.pick("Od", "From"),
                address_label(&m.from, l)
            ))
            .automation_id("MessageFrom")
            .into(),
        ];
        if let Some(account) = self.connection.account.as_ref()
            && let Some(profile) = account.bridge_profile()
        {
            pieces.push(profile.badge(&account.data.address, l, "ReaderBridgeProfile"));
        }
        if !m.sender.is_empty() && !m.sender.eq_ignore_ascii_case(&m.from) {
            pieces.push(
                text(format!("{}  {}", l.pick("Odeslal", "Sent by"), m.sender))
                    .automation_id("MessageSender")
                    .into(),
            );
        }
        if let Some(warning) = item.origin.warning(&m.from, l) {
            pieces.push(address_warning("ExternalWarning", warning));
        }
        // Keep a changed reply destination next to the sender, even when the
        // message has many recipients or a long list of attachments.
        if item.different_reply() {
            pieces.push(address_warning(
                "MessageReplyTo",
                format!(
                    "{} · {}",
                    l.pick(
                        "Pozor, odpověď půjde na jinou adresu",
                        "Replies go to a different address"
                    ),
                    reply_addresses(item, l)
                ),
            ));
        }
        if item.folder == Folder::Drafts && self.connection.resume_failed {
            pieces.push(text(l.pick("Koncept nelze bezpečně upravit. Ověřte v Outlooku formát, adresáty a přílohy. Originál se nezměnil.","Cannot safely edit this draft. Check its format, recipients and attachments in Outlook. The original is unchanged.")).automation_id("ResumeDraftError").into());
        }
        if m.read_receipt_requested == Some(true)
            && !matches!(item.folder, Folder::Sent | Folder::Drafts)
            && !m.from.eq_ignore_ascii_case(&self.session.active().address)
        {
            pieces.push(Border::new()
                .background(ThemeBrush::CardBackground)
                .padding(12.)
                .corner_radius(6.)
                .content(text(l.pick(
                    "Odesílatel žádá potvrzení o přečtení. Petr Mail ho automaticky neodesílá.",
                    "The sender requested a read receipt. Petr Mail does not send one automatically.",
                )).automation_id("ReadReceiptNotice"))
                .into());
        }
        let to = if item.to.is_empty() {
            l.pick("Neuvedeno", "Not listed")
        } else {
            &item.to
        };
        pieces.push(
            text(format!("{}  {to}", l.pick("Komu", "To")))
                .automation_id("MessageTo")
                .into(),
        );
        if !item.cc.is_empty() {
            pieces.push(
                text(format!("{}  {}", l.pick("Kopie", "Cc"), item.cc))
                    .automation_id("MessageCc")
                    .into(),
            );
        }
        if !item.bcc.is_empty() && item.folder == Folder::Sent {
            pieces.push(text(format!("{}  {}", l.pick("Skrytá kopie", "Bcc"), item.bcc)).into());
        }
        if [
            &m.subject,
            &m.name,
            &m.from,
            &m.sender,
            &m.reply_to.join("; "),
            &item.to,
            &item.cc,
        ]
        .iter()
        .any(|s| s.contains("[U+"))
        {
            pieces.push(warning(l.pick("Upozornění · Neviditelné znaky v hlavičce jsou označeny kódem Unicode. Zkontrolujte skutečnou adresu.","Warning · Invisible header characters are marked with Unicode codes. Check the actual address.").to_owned()));
        }
        if m.attachment {
            // Keep a single slot above the document even as metadata arrives.
            // Changing the number of cards must not replace the reader below.
            let mut cards = Vec::new();
            if read_only && self.connection.attachment_task.is_some() {
                cards.push(
                    text(l.pick("Načítám seznam příloh…", "Loading attachment list…"))
                        .automation_id("AttachmentsLoading")
                        .into(),
                );
            } else if let Some(Ok(list)) = &item.attachments {
                attachment_rows(&mut cards, list, l);
            } else {
                cards.push(warning(
                    l.pick(
                        "Seznam příloh není dostupný. Obsah souborů se nestahoval.",
                        "Attachment list unavailable. File contents were not requested.",
                    )
                    .to_owned(),
                ));
            }
            pieces.push(
                StackPanel::new()
                    .automation_id("AttachmentSection")
                    .spacing(8.)
                    .children(cards)
                    .into(),
            );
        }
        if let Some(blocks) = &item.html
            && (!read_only
                || (self.connection.body_task.is_none() && self.connection.body_error.is_none()))
        {
            reader_notices(blocks, l, &mut pieces);
            if minilm::enabled() {
                let key = self.analysis_key(i);
                let hint = l.pick(
                    "Místní experiment MiniLM A0 kontroluje předmět a viditelný text. Neověřuje přílohy ani původ zprávy.",
                    "Local MiniLM A0 experiment checks the subject and visible text. It cannot verify attachments or sender identity.",
                );
                let mut controls: Vec<View> = Vec::new();
                if let Some((_, Some(row))) = self.a0_result.filter(|(k, _)| *k == key) {
                    controls.push(minilm::reader_verdict(&row, l));
                } else {
                    if self.a0_result.is_some_and(|(k, v)| k == key && v.is_none()) {
                        controls.push(text(l.pick("Zprávu se nepodařilo vyhodnotit. Může chybět ověřený text nebo není dostupný model.","Unable to assess this message. Verified text or the model may be unavailable.")).automation_id("A0Unavailable").into());
                    }
                    controls.push(
                        Button::new()
                            .automation_id("A0Check")
                            .is_enabled(!self.check_pending(key))
                            .horizontal_alignment(HorizontalAlignment::Left)
                            .content(
                                text(
                                    l.pick("Zkontrolovat phishing · A0", "Check for phishing · A0"),
                                )
                                .is_text_selection_enabled(false),
                            )
                            .on_click(cx.message(Command::CheckA0(key)))
                            .tooltip(hint),
                    );
                }
                if self.connection.account.is_some() {
                    let auto = self.connection.auto_a0;
                    let label = if auto {
                        l.pick(
                            "Vypnout automatické kontroly A0",
                            "Turn off automatic A0 checks",
                        )
                    } else {
                        l.pick(
                            "Kontrolovat při otevření · tento účet a relace",
                            "Check on open · this account and session",
                        )
                    };
                    controls.push(
                        Button::new()
                            .automation_id(if auto { "A0AutoOff" } else { "A0AutoOn" })
                            .horizontal_alignment(HorizontalAlignment::Left)
                            .is_enabled(!self.check_pending(key) || auto)
                            .content(text(label).is_text_selection_enabled(false))
                            .on_click(cx.message(Command::SetAutoA0(key, !auto)))
                            .tooltip(hint),
                    );
                }
                // One stable reader slot, including during pending and error states.
                pieces.push(StackPanel::new().spacing(4.).children(controls).into());
            }
            if blocks.iter().any(|b| {
                matches!(
                    b,
                    crate::html::Block::Placeholder {
                        space: Some(_),
                        image: true,
                        ..
                    }
                )
            }) {
                let label = if self.compact_images {
                    l.pick("Zachovat místo pro obrázky", "Reserve image space")
                } else {
                    l.pick("Zmenšit místa pro obrázky", "Compact image spaces")
                };
                pieces.push(
                    Button::new()
                        .automation_id("ImageLayout")
                        .automation_name(label)
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .content(text(label).is_text_selection_enabled(false))
                        .on_click(cx.message(Command::ImageLayout(
                            self.session.epoch,
                            i,
                            !self.compact_images,
                        )))
                        .into(),
                );
            }
            let pictures = &self.connection.pictures;
            use crate::graph::images::{InlineIds, MAX_INLINE};
            let inline = if read_only {
                crate::graph::images::ids(blocks)
            } else {
                InlineIds::Absent
            };
            if inline == InlineIds::TooMany {
                let reason = l.pick(
                    "Vložené obrázky se nezobrazí. Zpráva překračuje povolený počet vložených obrázků",
                    "Inline images cannot be displayed. This message exceeds the inline image limit",
                );
                pieces.push(
                    text(format!("{reason} ({MAX_INLINE})."))
                        .automation_id("InlineLimit")
                        .into(),
                );
            } else if matches!(inline, InlineIds::Ready(_)) {
                // Retain the same slot through both the worker and native
                // ImageOpened callbacks. Removing it for one frame remounts
                // every following sibling, including the selected text.
                let status: View = if pictures.failed {
                    text(l.pick(
                        "Vložené obrázky nelze bezpečně zobrazit.",
                        "Inline images could not be displayed safely.",
                    ))
                    .automation_id("InlineError")
                    .into()
                } else if pictures.task.is_some() {
                    text(l.pick("Kontroluji vložené obrázky…", "Checking inline images…"))
                        .automation_id("InlineBusy")
                        .into()
                } else if pictures.data.is_empty() {
                    let caption = l.pick("Zobrazit vložené obrázky", "Show inline images");
                    Button::new()
                        .automation_id("ShowInline")
                        .automation_name(caption)
                        .content(text(caption).is_text_selection_enabled(false))
                        .on_click(cx.message(Command::Network(connected::Request::ShowInline(
                            self.session.epoch,
                            self.connection.body_request,
                            i,
                        ))))
                        .into()
                } else if pictures.opened.len() < pictures.data.len() {
                    text(l.pick("Zobrazuji vložené obrázky…", "Displaying inline images…"))
                        .automation_id("InlineBusy")
                        .into()
                } else {
                    text(l.pick("Vložené obrázky zobrazeny", "Inline images displayed"))
                        .automation_id("InlineRendered")
                        .into()
                };
                pieces.push(
                    Border::new()
                        .min_height(36.)
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .content(status)
                        .into(),
                );
            }
            // A 600 DIP newsletter column inside 18 DIP padding and a 1 DIP stroke.
            let column_limit = if document::is_newsletter(blocks) {
                600.
            } else {
                640.
            };
            let available = width - 2. * (width * 0.05).clamp(14., 26.) - 16.;
            // Reclaim horizontal space for amounts and short labels in narrow panes.
            let inset = if available < 440. { 8. } else { 18. };
            let content = document::render(
                blocks,
                l,
                (available - 2. * inset - 4.).clamp(100., column_limit),
                self.logo,
                self.compact_images,
                cx.message(Command::Logo(self.session.epoch, i)),
                Some(&document::Images {
                    state: pictures,
                    cx,
                    epoch: self.session.epoch,
                    request: self.connection.body_request,
                    index: i,
                }),
            );
            pieces.push(
                Border::new()
                    .automation_id("FormattedDocument")
                    .max_width(if column_limit == 600. { 638. } else { 680. })
                    .corner_radius(8.)
                    .padding(Thickness::xy(inset, 18.))
                    .border_thickness(1.)
                    .border_brush(ThemeBrush::CardStroke)
                    .background(ThemeBrush::CardBackground)
                    .content(content)
                    .into(),
            );
            if let Some(panel) = document::destinations(blocks, l, cx, self.session.epoch, i) {
                pieces.push(panel);
            }
            let copy = crate::html::citation(blocks);
            if !copy.is_empty() {
                pieces.push(View::component::<ReaderPanel>(PanelInput::Copy(
                    l,
                    copy.into(),
                )));
            }
        } else if read_only {
            if self.connection.body_task.is_some() {
                pieces.push(
                    text(l.pick("Načítám zprávu…", "Loading message…"))
                        .automation_id("PilotBodyLoading")
                        .into(),
                );
            } else if let Some(error) = self.connection.body_error {
                pieces.push(warning(connected::explain(error, l).to_owned()));
                if matches!(
                    error,
                    crate::connection::Failure::Bridge(crate::bridge::Error::Offline)
                ) {
                    pieces.push(
                        Button::new()
                            .automation_id("BridgeRetryBody")
                            .content(l.pick("Načíst zprávu znovu", "Retry message"))
                            .is_enabled(self.connection.task.is_none())
                            .on_click(cx.message(Command::Network(connected::Request::RetryBody(
                                self.session.epoch,
                                self.connection.body_request,
                                i,
                            ))))
                            .into(),
                    );
                }
            } else {
                plain_notices(&item.plain_locations, l, &mut pieces);
                let body = if item.body.trim().is_empty() {
                    l.pick("(prázdná zpráva)", "(empty message)")
                } else {
                    &item.body
                };
                pieces.push(
                    text(body)
                        .automation_id("PilotBody")
                        .font_size(14.)
                        .line_height(22.)
                        .into(),
                );
            }
        } else {
            pieces.push(text(&item.body).font_size(14.).line_height(22.).into());
        }
        if !item.quote.is_empty() {
            pieces.push(text(&item.quote).font_size(13.).into());
        }
        if !read_only {
            pieces.push(
                StackPanel::new()
                    .orientation(if width >= 410. {
                        Orientation::Horizontal
                    } else {
                        Orientation::Vertical
                    })
                    .spacing(8.)
                    .children((
                        Button::new()
                            .automation_id("DraftReply")
                            .content(reply)
                            .on_click(self.act(cx, Action::Reply(i))),
                        Button::new()
                            .automation_id("ReplyAll")
                            .content(l.pick("Odpovědět všem", "Reply all"))
                            .on_click(self.act(cx, Action::ReplyAll(i))),
                        Button::new()
                            .automation_id("DraftForward")
                            .content(l.pick("Přeposlat", "Forward"))
                            .on_click(self.act(cx, Action::Forward(i))),
                    ))
                    .into(),
            );
        }
        if let Some(view) = self.report_panel(cx, i, item) {
            return view;
        }
        let content = StackPanel::new()
            .spacing(if minilm::enabled() { 10. } else { 16. })
            .margin(Thickness::xy((width * 0.05).clamp(14., 26.), 21.))
            .children(pieces);
        pane(bar, content, &m.id)
    }

    pub(super) fn working_editor(
        &self,
        cx: &Ctx,
        draft: &connected::WorkingDraft,
        options: &Options,
    ) -> View {
        let l = self.lang;
        let epoch = self.session.epoch;
        let version = self.connection.edit_version;
        let root = Grid::new()
            .rows([G::Auto, G::STAR])
            .margin(Thickness::new(12., 38., 12., 8.))
            .children((
                if let Some(account) = self.connection.account.as_ref()
                    && let Some(profile) = account.bridge_profile()
                {
                    let label = if draft.sending.is_some() {
                        l.pick("Odesílám…", "Sending…")
                    } else {
                        l.pick("Odeslat", "Send")
                    };
                    let status = match draft.send_error {
                        None if draft.sending.is_some() => l.pick(
                            "Zprávu zatím neupravujte ani neodesílejte znovu.",
                            "Please wait before editing or resending.",
                        ),
                        Some(crate::bridge::Error::Configuration) => l.pick(
                            "Zkontrolujte adresáty, předmět a text.",
                            "Check recipients, subject and message.",
                        ),
                        Some(error) => {
                            connected::explain(crate::connection::Failure::Bridge(error), l)
                        }
                        None if draft.item.mail.from.is_empty() => l.pick(
                            "Vyberte adresu odesílatele. Původní příjemce není jednoznačný.",
                            "Choose a sending address. The original recipient is ambiguous.",
                        ),
                        None => l.pick("Koncept je pouze v paměti.", "Draft held in memory only."),
                    };
                    StackPanel::new()
                        .spacing(4.)
                        .children((
                            hbox(8.).children((tool(Symbol::Send, label, true)
                                .automation_id("BridgeSend")
                                .style(ButtonStyle::Accent)
                                .is_enabled(
                                    draft.sending.is_none()
                                        && draft.send_error
                                            != Some(crate::bridge::Error::Uncertain)
                                        && !draft.item.mail.from.is_empty()
                                        && (!draft.item.review || draft.item.approved),
                                )
                                .on_click(cx.message(Command::SendBridge(epoch, version))),)),
                            profile.badge(&account.data.address, l, "DraftBridgeProfile"),
                            text(status).automation_id("BridgeSendStatus"),
                        ))
                        .into()
                } else {
                    draft
                        .sync
                        .controls(cx, options, epoch, version, draft.guard.installed.get())
                },
                Border::new()
                    .grid_row(1)
                    .content(if draft.sending.is_some() {
                        text(l.pick(
                            "Čekám na potvrzení od Bridge…",
                            "Waiting for Bridge confirmation…",
                        ))
                        .into()
                    } else {
                        self.editor(cx, 0, &draft.item)
                    }),
            ));
        if let Some(intent) = draft.confirming {
            let (question, accept) = match intent {
                unsaved::Intent::Discard if draft.sync.server_copy() => (
                    l.pick("Zavřít místní koncept?", "Close the local draft?"),
                    l.pick("Zavřít", "Close"),
                ),
                unsaved::Intent::Discard => (
                    l.pick("Zahodit rozepsanou zprávu?", "Discard this draft?"),
                    l.pick("Zahodit", "Discard"),
                ),
                unsaved::Intent::Exit => (
                    l.pick(
                        "Zahodit změny a zavřít aplikaci?",
                        "Discard changes and close the app?",
                    ),
                    l.pick("Zahodit a zavřít", "Discard and close"),
                ),
                unsaved::Intent::Disconnect => (
                    l.pick(
                        "Zahodit změny a odpojit účet?",
                        "Discard changes and disconnect the account?",
                    ),
                    l.pick("Zahodit a odpojit", "Discard and disconnect"),
                ),
            };
            root.content_dialog(
                ContentDialog::new()
                    .title(question)
                    .is_open(true)
                    .content(text(if draft.sync.server_copy() {
                        l.pick(
                            "Neuložené změny ztratíte. Kopie v Outlooku zůstane zachovaná.",
                            "Unsaved changes will be lost. Any copy in Outlook will remain.",
                        )
                    } else {
                        l.pick("Text nelze obnovit.", "The text cannot be recovered.")
                    }))
                    .primary_button_text(accept)
                    .close_button_text(l.pick("Zrušit", "Cancel"))
                    .default_button(ContentDialogButton::Close)
                    .on_closed(cx.callback(move |result| {
                        Command::Working(
                            epoch,
                            version,
                            Action::Confirm(0, matches!(result, ContentDialogResult::Primary)),
                        )
                    })),
            )
        } else {
            root.into()
        }
    }

    fn editor(&self, cx: &Ctx, id: usize, item: &Item) -> View {
        let l = self.lang;
        let epoch = self.session.epoch;
        let working = self.connection.writing.as_ref().filter(|d| d.visible);
        let version = working.map(|_| self.connection.edit_version);
        let command = move |action| match version {
            Some(v) => Command::Working(epoch, v, action),
            None => Command::Mail(epoch, action),
        };
        let input = |field, label: &str, value: &str| {
            TextBox::new()
                .text(value)
                .automation_id(match field {
                    Field::To => "DraftTo",
                    Field::Cc => "DraftCc",
                    Field::Bcc => "DraftBcc",
                    Field::Subject => "DraftSubject",
                    Field::Body => "DraftBody",
                })
                .automation_name(label)
                .placeholder_text(label)
                .on_text_changed(
                    cx.callback(move |s: Rc<str>| command(Action::Edit(id, field, s.to_string()))),
                )
        };
        let send = l.pick("Odeslat nanečisto", "Simulate send");
        let bar = if let Some(draft) = working {
            hbox(6.).children((
                tool(Symbol::Back, l.pick("Zpět do pošty", "Back to mail"), true)
                    .automation_id("KeepLocalDraft")
                    .on_click(cx.message(command(Action::Close))),
                tool(
                    if draft.sync.server_copy() {
                        Symbol::Cancel
                    } else {
                        Symbol::Delete
                    },
                    if draft.sync.server_copy() {
                        l.pick("Zavřít", "Close")
                    } else {
                        l.pick("Zahodit", "Discard")
                    },
                    true,
                )
                .automation_id("DiscardLocalDraft")
                .on_click(cx.message(command(Action::Cancel))),
            ))
        } else {
            hbox(6.).children((
                tool(Symbol::Send, send, true)
                    .automation_id("SimulateSend")
                    .style(ButtonStyle::Accent)
                    .on_click(self.act(cx, Action::Send(id))),
                labeled(
                    Symbol::Save,
                    l.pick("Uložit a zavřít", "Save and close"),
                    false,
                    self.act(cx, Action::Close),
                ),
                labeled(
                    Symbol::Delete,
                    l.pick("Do koše", "Move to trash"),
                    false,
                    self.act(cx, Action::Move(id, Folder::Deleted)),
                ),
            ))
        };
        let sender: View = if let Some(v) = version
            && let Some(account) = self
                .connection
                .account
                .as_ref()
                .filter(|a| a.is_proton() && !a.data.reply_aliases.is_empty())
            && let Some(senders) = account.bridge_senders()
        {
            let options: Vec<View> =
                senders
                    .enumerate()
                    .map(|(index, from)| {
                        Button::new()
                            .automation_id(format!("BridgeSender{index}"))
                            .content(text(from).is_text_selection_enabled(false))
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .is_enabled(working.is_some_and(|d| {
                                d.send_error != Some(crate::bridge::Error::Uncertain)
                            }))
                            .on_click(cx.message(Command::ChooseBridgeSender(epoch, v, index)))
                            .into()
                    })
                    .collect();
            let from = if item.mail.from.is_empty() {
                l.pick("Vybrat adresu", "Choose an address")
            } else {
                &item.mail.from
            };
            Expander::new()
                .automation_id("BridgeSenderList")
                .automation_name(l.pick("Vybrat odesílatele", "Choose sender"))
                .header(
                    text(format!("{} · {}", l.pick("Od", "From"), from))
                        .automation_id("DraftFrom")
                        .font_weight(FontWeight::SEMI_BOLD)
                        .is_text_selection_enabled(false),
                )
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .is_expanded(item.mail.from.is_empty())
                .content(StackPanel::new().spacing(4.).children(options))
                .into()
        } else {
            text(format!("{} · {}", l.pick("Od", "From"), item.mail.from))
                .automation_id("DraftFrom")
                .font_weight(FontWeight::SEMI_BOLD)
                .into()
        };
        let mut fields: Vec<View> = vec![
            sender,
            input(Field::To, l.pick("Komu", "To"), &item.to)
                .element_ref(&self.to)
                .into(),
            Expander::new()
                .header(inline(l.pick("Kopie a skrytá kopie", "Cc and Bcc")))
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .is_expanded(!item.cc.is_empty() || !item.bcc.is_empty())
                .content(StackPanel::new().spacing(6.).children((
                    input(Field::Cc, l.pick("Kopie", "Cc"), &item.cc),
                    input(Field::Bcc, l.pick("Skrytá kopie", "Bcc"), &item.bcc),
                )))
                .into(),
            input(
                Field::Subject,
                l.pick("Předmět", "Subject"),
                &item.mail.subject,
            )
            .into(),
        ];
        let original = match working {
            Some(draft) => draft.original.as_deref(),
            None => item.source.map(|i| self.session.active().items[i].as_ref()),
        };
        if let Some(original) = original {
            fields.push(
                text(format!(
                    "{} · {}",
                    l.pick("Původní adresa Od", "Original From"),
                    address_label(&original.mail.from, l)
                ))
                .automation_id("OriginalFrom")
                .into(),
            );
            if !original.mail.sender.is_empty()
                && !original
                    .mail
                    .sender
                    .eq_ignore_ascii_case(&original.mail.from)
            {
                fields.push(
                    text(format!(
                        "{} · {}",
                        l.pick("Odeslal", "Sent by"),
                        original.mail.sender
                    ))
                    .automation_id("OriginalSender")
                    .into(),
                );
            }
            if original.different_reply() {
                fields.push(address_warning(
                    "OriginalReplyTo",
                    format!("Reply-To · {}", reply_addresses(original, l)),
                ));
            }
            if item.reply_all {
                for (id, label, value) in [
                    (
                        "OriginalTo",
                        l.pick("Původní Komu", "Original To"),
                        &original.to,
                    ),
                    (
                        "OriginalCc",
                        l.pick("Původní kopie", "Original Cc"),
                        &original.cc,
                    ),
                ] {
                    if !value.is_empty() {
                        fields.push(text(format!("{label} · {value}")).automation_id(id).into());
                    }
                }
            }
        }
        if item.review && !item.approved {
            fields.push(warning(l.pick("Odpověď míří do jiné domény nebo na více adres. Zkontrolujte všechny příjemce.","The reply goes to another domain or multiple addresses. Review all recipients.").into()));
            fields.push(
                Button::new()
                    .automation_id("ApproveRecipients")
                    .content(l.pick("Potvrdit příjemce", "Confirm recipients"))
                    .on_click(cx.message(command(Action::ApproveRecipients(id))))
                    .into(),
            );
        }
        fields.push(
            input(Field::Body, l.pick("Text zprávy", "Message"), &item.body)
                .element_ref(&self.body)
                .accepts_return(true)
                .text_wrapping(TextWrapping::Wrap)
                .min_height(180.)
                .into(),
        );
        if working.is_none() {
            fields.push(
                text(l.pick(
                    "Koncept je pouze v paměti. Po zavření aplikace zmizí.",
                    "Drafts are kept in memory until you close the app.",
                ))
                .font_size(12.)
                .into(),
            );
        } else if original.is_some() && item.quote.is_empty() {
            fields.push(
                text(l.pick(
                    "Zpráva nemá ověřený text k citování.",
                    "No verified text is available to quote.",
                ))
                .automation_id("LocalNoQuote")
                .into(),
            );
        }
        if !item.quote.is_empty() {
            fields.push(
                text(&item.quote)
                    .automation_id("DraftCitation")
                    .font_size(13.)
                    .into(),
            );
        }
        if let Some(other) = working.and_then(|d| d.sync.comparison.as_deref()) {
            fields.push(compare_draft(l, item, other));
        }
        pane(
            bar.into(),
            StackPanel::new().spacing(12.).margin(16.).children(fields),
            &item.mail.id,
        )
    }
}
fn compare_draft(l: Language, local: &Item, server: &Item) -> View {
    // All server values remain inert. The editable controls above always
    // belong to the local draft, even when the comparison is visible.
    let mut fields: Vec<View> = vec![
        text(l.pick(
            "Verze z Outlooku při konfliktu · jen pro čtení",
            "Outlook version at conflict · read only",
        ))
        .font_weight(FontWeight::SEMI_BOLD)
        .automation_id("ConflictSummary")
        .into(),
    ];
    let body = crate::graph::drafts::visible_body(local);
    for (id, label, ours, theirs) in [
        ("ConflictTo", l.pick("Komu", "To"), &local.to, &server.to),
        ("ConflictCc", l.pick("Kopie", "Cc"), &local.cc, &server.cc),
        (
            "ConflictBcc",
            l.pick("Skrytá kopie", "Bcc"),
            &local.bcc,
            &server.bcc,
        ),
        (
            "ConflictSubject",
            l.pick("Předmět", "Subject"),
            &local.mail.subject,
            &server.mail.subject,
        ),
        (
            "ConflictBody",
            l.pick("Text zprávy", "Message"),
            &body,
            &server.body,
        ),
    ] {
        let status = if ours == theirs {
            l.pick("shodné", "same")
        } else {
            l.pick("liší se", "different")
        };
        let title = format!("{label} · {status}");
        fields.push(
            TextBox::new()
                .automation_id(id)
                .automation_name(&title)
                .header(text(&title).is_text_selection_enabled(false))
                .is_read_only(true)
                .accepts_return(true)
                .text_wrapping(TextWrapping::Wrap)
                .text(theirs)
                .into(),
        );
    }
    StackPanel::new().spacing(8.).children(fields).into()
}
fn pane(bar: View, content: StackPanel, id: &str) -> View {
    // Keep the command strip mounted. Only the scroll surface owns the
    // message-specific selection, expanded panels and scroll offset.
    Grid::new()
        .rows([G::Auto, G::STAR])
        .keyed_children([
            keyed(
                "commands",
                Border::new()
                    .min_height(50.)
                    .margin(Thickness::xy(8., 0.))
                    .content(bar),
            ),
            keyed(
                format!("message-{id}"),
                ScrollViewer::new()
                    .automation_id("HtmlBody")
                    .grid_row(1)
                    .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                    .content(content),
            ),
        ])
        .into()
}
fn file_size(bytes: u64, lang: Language) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let (unit, divisor) = match bytes {
        ..=999_949 => ("kB", 1000u128),
        999_950..=999_949_999 => ("MB", 1_000_000),
        _ => ("GB", 1_000_000_000),
    };
    let tenths = (u128::from(bytes) * 10 + divisor / 2) / divisor;
    let whole = tenths / 10;
    let digit = tenths % 10;
    if digit == 0 {
        format!("{whole} {unit}")
    } else {
        format!("{whole}{}{digit} {unit}", lang.pick(",", "."))
    }
}

#[test]
fn attachment_sizes_use_decimal_units_and_local_separator() {
    for (bytes, cs, en) in [
        (0, "0 B", "0 B"),
        (999, "999 B", "999 B"),
        (1000, "1 kB", "1 kB"),
        (1536, "1,5 kB", "1.5 kB"),
        (184000, "184 kB", "184 kB"),
        (999950, "1 MB", "1 MB"),
        (24000000, "24 MB", "24 MB"),
        (u64::MAX, "18446744073,7 GB", "18446744073.7 GB"),
    ] {
        assert_eq!(file_size(bytes, Language::Cs), cs);
        assert_eq!(file_size(bytes, Language::En), en);
    }
}

fn attachment_rows(pieces: &mut Vec<View>, list: &crate::graph::attachments::List, l: Language) {
    use crate::graph::attachments::Declaration;
    for entry in &list.entries {
        let kind = if entry.inline {
            l.pick("Vložená příloha", "Inline attachment")
        } else {
            l.pick("Příloha", "Attachment")
        };
        let suffix = entry
            .extension
            .as_deref()
            .unwrap_or(l.pick("neurčena", "unknown"));
        let mut rows: Vec<View> = vec![
            text(&entry.name)
                .automation_id("AttachmentName")
                .automation_name(format!("{kind} · {}", entry.name))
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        ];
        let encoded = if entry.transfer_size {
            l.pick("po zakódování ", "encoded ")
        } else {
            ""
        };
        let size = file_size(entry.bytes, l);
        rows.push(
            text(format!(
                "{}{encoded}{size}",
                if entry.inline {
                    l.pick("Vložená · ", "Inline · ")
                } else {
                    ""
                }
            ))
            .font_size(12.)
            .opacity(0.78)
            .automation_id("AttachmentDetails")
            .automation_name(format!(
                "{} {} · {encoded}{} B",
                l.pick("Přípona", "Extension"),
                suffix,
                entry.bytes
            ))
            .into(),
        );
        let mark = entry.extension.as_deref().map_or_else(
            || "?".to_owned(),
            |ext| ext.trim_start_matches('.').to_ascii_uppercase(),
        );
        let sheet = StackPanel::new()
            .spacing(1.)
            .vertical_alignment(VerticalAlignment::Center)
            .horizontal_alignment(HorizontalAlignment::Center)
            .children((
                icon(Symbol::Document).horizontal_alignment(HorizontalAlignment::Center),
                text(mark)
                    .automation_id("AttachmentType")
                    .font_size(11.)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .max_width(68.)
                    .horizontal_alignment(HorizontalAlignment::Center),
            ));
        let mut reasons = Vec::new();
        if entry.suspicious {
            reasons.push(l.pick("Podezřelý název přílohy", "Suspicious attachment name"));
        }
        let reason = match entry.declaration {
            Declaration::File => None,
            Declaration::UnsupportedExtension => {
                Some(l.pick("Nepodporovaná přípona", "Unsupported extension"))
            }
            Declaration::UnknownMedia => Some(l.pick(
                "Server neuvedl konkrétní typ souboru",
                "No specific file type reported by the server",
            )),
            Declaration::ConflictingMedia => Some(l.pick(
                "Přípona neodpovídá typu uvedenému serverem",
                "Extension does not match the type reported by the server",
            )),
            Declaration::OutlookItem => Some(l.pick(
                "Položku Outlooku nelze uložit jako soubor",
                "Outlook items cannot be saved as files",
            )),
            Declaration::Reference => Some(l.pick(
                "Odkaz na cloudový dokument nelze uložit jako přílohu",
                "Cloud links cannot be saved as attachments",
            )),
            Declaration::UnknownKind => {
                Some(l.pick("Neznámý druh přílohy", "Unknown attachment type"))
            }
        };
        if let Some(reason) = reason {
            reasons.push(reason);
        }
        if entry.oversized() {
            reasons.push(if entry.transfer_size {
                l.pick(
                    "Zakódovaná část přesahuje 25 MiB",
                    "Encoded part exceeds 25 MiB",
                )
            } else {
                l.pick("Překročen limit 25 MiB", "Exceeds 25 MiB limit")
            });
        }
        if !reasons.is_empty() {
            rows.push(
                Border::new()
                    .background(ThemeBrush::SystemCriticalBackground)
                    .padding(8.)
                    .corner_radius(4.)
                    .content(text(reasons.join(" · ")).automation_id("AttachmentWarning"))
                    .into(),
            );
        }
        pieces.push(
            Border::new()
                .automation_id("AttachmentCard")
                .horizontal_alignment(HorizontalAlignment::Left)
                .background(Color::argb(30, 128, 128, 128))
                .corner_radius(8.)
                .padding(Thickness::xy(12., 8.))
                .content(
                    Grid::new()
                        .columns([G::Auto, G::STAR])
                        .column_spacing(10.)
                        .children((
                            sheet,
                            StackPanel::new()
                                .grid_column(1)
                                .vertical_alignment(VerticalAlignment::Center)
                                .spacing(2.)
                                .children(rows),
                        )),
                )
                .into(),
        );
    }
    if list.more {
        pieces.push(warning(
            l.pick(
                "Seznam není úplný. Další přílohy nebyly načteny.",
                "Incomplete list. More attachments were not loaded.",
            )
            .to_owned(),
        ));
    }
}
fn incomplete_warning(l: Language) -> View {
    Border::new()
        .background(ThemeBrush::SystemCriticalBackground)
        .padding(12.)
        .corner_radius(6.)
        .content(
            text(l.pick(
                "Kontrola skrytého obsahu není úplná",
                "Hidden content inspection is incomplete",
            ))
            .automation_id("IncompleteInspection"),
        )
        .into()
}
fn address_label(value: &str, l: Language) -> &str {
    if value.trim().is_empty() {
        l.pick("Neuvedeno", "Not listed")
    } else {
        value
    }
}

fn reply_addresses(item: &Item, l: Language) -> String {
    let addresses = item
        .mail
        .reply_to
        .iter()
        .map(|value| address_label(value, l))
        .collect::<Vec<_>>()
        .join("; ");
    match crate::mailbox::origin::reply_warning(&item.mail.from, &item.mail.reply_to, l) {
        Some(reason) => format!("{addresses}\n{reason}"),
        None => addresses,
    }
}

fn address_warning(id: &'static str, value: String) -> View {
    warning_box(text(value).automation_id(id))
}

fn warning(value: String) -> View {
    warning_box(text(value))
}

fn warning_box(label: TextBlock) -> View {
    Border::new()
        .background(ThemeBrush::SystemCriticalBackground)
        .padding(12.)
        .corner_radius(6.)
        .content(label)
        .into()
}

fn plain_notices(locations: &crate::inspection::Locations, l: Language, pieces: &mut Vec<View>) {
    pieces.push(incomplete_warning(l));
    if locations.total == 0 {
        return;
    }
    pieces.push(warning(
        l.pick(
            "V textu jsou označené neviditelné znaky Unicode.",
            "Invisible Unicode characters are marked in the text.",
        )
        .to_owned(),
    ));
    let label = format!(
        "{} ({})",
        l.pick("Zobrazit skrytý obsah", "Show hidden content"),
        locations.total
    );
    let mut details = Vec::<View>::new();
    if locations.total > locations.entries.len() {
        details.push(
            text(l.pick(
                "Zobrazeno prvních 128 nálezů. V textu jsou označeny všechny.",
                "Showing the first 128 findings. All are marked in the text.",
            ))
            .into(),
        );
    }
    for &(line, column, code) in &locations.entries {
        let reason = match code {
            0x061c | 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069 => {
                l.pick("Řízení směru textu", "Text direction control")
            }
            0xe0000..=0xe007f => l.pick("Skrytá značka Unicode", "Invisible Unicode tag"),
            _ => l.pick("Neviditelný znak", "Invisible character"),
        };
        let description = format!(
            "{} {line} · {} {column} · {reason}",
            l.pick("Řádek", "Line"),
            l.pick("Znak", "Character")
        );
        details.push(
            TextBox::new()
                .automation_id("PlainFinding")
                .automation_name(&description)
                .header(
                    text(&description)
                        .font_size(14.)
                        .is_text_selection_enabled(false),
                )
                .text(format!("[U+{code:04X}]"))
                .is_read_only(true)
                .into(),
        );
    }
    pieces.push(
        Expander::new()
            .automation_id("PlainInspectionPanel")
            .automation_name(&label)
            .header(text(&label).is_text_selection_enabled(false))
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .content(StackPanel::new().spacing(12.).children(details))
            .into(),
    );
}

// Native TextBoxes are expensive even inside a collapsed Expander. Mount them
// on first use and keep them stable through later updates of this message.
// The reader's keyed scroll surface owns the lifetime of these components.
#[derive(Clone, PartialEq)]
enum PanelInput {
    Copy(Language, Rc<str>),
    Findings(Language, Rc<[crate::inspection::Finding]>),
}

#[derive(Default)]
struct ReaderPanel {
    opened: bool,
}

impl Component for ReaderPanel {
    type Input = PanelInput;
    type Message = bool;

    fn create(_: &PanelInput, _: &ComponentContext<Self>) -> Self {
        Self::default()
    }

    fn update(&mut self, expanded: bool, _: &ComponentContext<Self>) {
        self.opened |= expanded;
    }

    fn view(&self, input: &PanelInput, cx: &mut ViewContext<Self>) -> View {
        let expander = Expander::new()
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .on_is_expanded_changed(cx.callback(|expanded| expanded));
        match input {
            PanelInput::Copy(l, copy) => {
                let label = l.pick("Vybrat text pro kopírování", "Select text to copy");
                let panel = expander
                    .automation_id("CopyPanel")
                    .automation_name(label)
                    .header(inline(label));
                if !self.opened {
                    return panel.content(StackPanel::new()).into();
                }
                let field = TextBox::new()
                    .automation_id("SafeSelection")
                    .automation_name(label)
                    .text(copy.as_ref())
                    .accepts_return(true)
                    .is_read_only(true)
                    .text_wrapping(TextWrapping::Wrap)
                    .min_height(110.)
                    .max_height(280.);
                panel
                    .content(
                        StackPanel::new().spacing(8.).children((
                            text(l.pick(
                                "Označte část textu nebo stiskněte Ctrl+A a poté Ctrl+C.",
                                "Select a passage or press Ctrl+A, then Ctrl+C.",
                            ))
                            .font_size(13.),
                            field,
                        )),
                    )
                    .into()
            }
            PanelInput::Findings(l, entries) => {
                let label = format!(
                    "{} ({})",
                    l.pick("Zobrazit skrytý obsah", "Show hidden content"),
                    entries.len()
                );
                let panel = expander
                    .automation_id("InspectionPanel")
                    .automation_name(&label)
                    .header(text(&label).is_text_selection_enabled(false));
                if !self.opened {
                    return panel.content(StackPanel::new()).into();
                }
                let details = entries
                    .iter()
                    .map(|e| {
                        let kind = if e.preview {
                            l.pick("Informace · možný náhled", "Info · possible preview")
                        } else {
                            l.pick("Upozornění", "Warning")
                        };
                        let description = format!(
                            "{kind} · {} {} · {}",
                            l.pick("Prvek", "Element"),
                            e.position,
                            e.reason,
                        );
                        // Keep trusted metadata outside the selectable value.
                        // TextBox supports keyboard navigation and plain copy.
                        TextBox::new()
                            .automation_id("InspectionFinding")
                            .automation_name(&description)
                            .header(
                                text(&description)
                                    .font_size(14.)
                                    .is_text_selection_enabled(false),
                            )
                            .text(&e.text)
                            .is_read_only(true)
                            .accepts_return(true)
                            .text_wrapping(TextWrapping::Wrap)
                            .max_height(240.)
                            .into()
                    })
                    .collect::<Vec<View>>();
                panel
                    .content(StackPanel::new().spacing(12.).children(details))
                    .into()
            }
        }
    }
}

fn reader_notices(blocks: &[crate::html::Block], l: Language, pieces: &mut Vec<View>) {
    if let Some((claimed, actual)) = crate::html::domains::first_mismatch(blocks) {
        pieces.push(address_warning(
            "ReaderLinkMismatch",
            match l {
                Language::Cs => format!("Odkaz vede jinam, než uvádí popisek. Službu otevřete přímo.\nPopisek · {claimed}\nCíl · {actual}"),
                Language::En => format!("A link goes to a different host than shown. Open the service directly.\nLabel · {claimed}\nTarget · {actual}"),
            },
        ));
    }
    if crate::html::images_without_text(blocks) {
        pieces.push(Border::new().background(ThemeBrush::CardBackground).padding(12.).corner_radius(6.)
                    .content(text(l.pick("Zpráva obsahuje obrázky bez běžného textu. Část sdělení může chybět.","This message contains images without body text. Some information may be missing.")).automation_id("ImageOnlyWarning")).into());
    }
    for block in blocks.iter() {
        if let crate::html::Block::Inspection {
            fields,
            entries,
            incomplete,
        } = block
        {
            if let Some(notice) = fields.warning(l) {
                pieces.push(address_warning("ReaderSensitiveFields", notice));
            }
            if *incomplete {
                pieces.push(incomplete_warning(l));
            }
            let mut reasons = Vec::new();
            for entry in entries.iter().filter(|e| !e.preview) {
                if !reasons.contains(&entry.reason.as_str()) {
                    reasons.push(entry.reason.as_str());
                }
            }
            if !reasons.is_empty() {
                let summary = if reasons.len() <= 2 {
                    reasons.join(" · ")
                } else {
                    format!(
                        "{} · {} (+{})",
                        reasons[0],
                        reasons[reasons.len() - 1],
                        reasons.len() - 2
                    )
                };
                pieces.push(warning(format!(
                    "{} · {summary}",
                    l.pick("Skrytý obsah", "Hidden content")
                )));
            }
            if !entries.is_empty() {
                if entries.iter().all(|e| e.preview) {
                    pieces.push(
                        text(l.pick(
                            "Zpráva může obsahovat skrytý náhled.",
                            "This message may include hidden preview text.",
                        ))
                        .automation_id("InspectionPreview")
                        .font_size(14.)
                        .into(),
                    );
                }
                pieces.push(View::component::<ReaderPanel>(PanelInput::Findings(
                    l,
                    entries.as_slice().into(),
                )));
            }
        }
    }
}

impl Client {
    pub(super) fn event_description(&self, cx: &Ctx) -> View {
        use crate::graph::{EventNotes, Reading};
        let l = self.lang;
        let mut pieces: Vec<View> = Vec::new();
        if self.connection.account.is_none() {
            return Border::new().into();
        }
        let status = match self.connection.event_notes.as_ref() {
            None => {
                return text(l.pick("Načítám popis…", "Loading description…"))
                    .automation_id("EventNotesLoading")
                    .into();
            }
            Some(Err(e)) => {
                return text(format!(
                    "{} · {}",
                    l.pick("Popis není dostupný", "Description unavailable"),
                    connected::explain(crate::connection::Failure::Read(*e), l)
                ))
                .automation_id("EventNotesError")
                .into();
            }
            Some(Ok(EventNotes::Cancelled)) => {
                return text(l.pick("Událost byla zrušena.", "This event was cancelled."))
                    .automation_id("EventCancelled")
                    .into();
            }
            Some(Ok(EventNotes::Empty)) => {
                return text(l.pick("Bez popisu", "No description"))
                    .automation_id("EventNotesEmpty")
                    .into();
            }
            Some(Ok(EventNotes::Body(value))) => value,
        };
        pieces.push(
            title(l.pick("Popis události", "Event description"))
                .automation_id("EventNotesReady")
                .into(),
        );
        match status {
            Reading::UnverifiedText(value) => {
                plain_notices(&value.locations, l, &mut pieces);
                pieces.push(text(&value.text).automation_id("EventPlainText").into());
            }
            Reading::Document(blocks) => {
                reader_notices(blocks, l, &mut pieces);
                let width = (self.width - 90.).clamp(100., 600.);
                pieces.push(
                    Border::new()
                        .max_width(638.)
                        .padding(18.)
                        .background(ThemeBrush::CardBackground)
                        .corner_radius(8.)
                        .content(document::render(
                            blocks,
                            l,
                            width,
                            false,
                            true,
                            cx.message(Command::Ignore),
                            None,
                        ))
                        .into(),
                );
                for target in crate::html::domains::collect(blocks) {
                    pieces.push(
                        text(format!(
                            "{} · {}",
                            l.pick("Neaktivní odkaz", "Inactive link"),
                            target.ascii
                        ))
                        .automation_id("EventLinkHost")
                        .into(),
                    );
                }
            }
        }
        StackPanel::new().spacing(10.).children(pieces).into()
    }
}
