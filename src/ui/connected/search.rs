use super::*;

// Account::search is the committed filter of the current snapshot.
// The editable query must survive a response for an earlier submission.
#[derive(Default)]
pub(crate) struct Search {
    pub draft: String,
    pending: Option<String>,
    failure: Option<Failure>,
    invalid: bool,
}

impl Search {
    pub(super) fn changed(&self, applied: Option<&str>) -> bool {
        self.draft.trim() != applied.unwrap_or_default()
    }

    pub(super) fn edit(&mut self, value: String) {
        if self.draft != value {
            self.draft = value;
            self.invalid = false;
            self.failure = None;
        }
    }

    pub(super) fn start(&mut self) -> Option<String> {
        let term = self.draft.trim();
        self.failure = None;
        self.invalid = !term.is_empty() && !crate::graph::valid_search(term);
        self.pending = (!self.invalid).then(|| term.to_owned());
        self.pending.clone()
    }

    pub(super) fn loaded(&mut self, applied: Option<&str>, refreshed: bool) {
        let submitted = self.pending.take();
        if !refreshed && submitted.as_ref().is_none_or(|s| s == self.draft.trim()) {
            self.draft = applied.unwrap_or_default().into();
        }
        self.invalid = false;
        self.failure = None;
    }

    pub(super) fn failed(&mut self, error: Failure) -> bool {
        let Some(submitted) = self.pending.take() else {
            return false;
        };
        if submitted == self.draft.trim() {
            self.failure = Some(error);
        }
        true
    }

    pub(crate) fn unsuccessful(&self) -> bool {
        self.invalid || self.failure.is_some()
    }

    fn notice(&self, applied: Option<&str>, lang: Language) -> Option<(&'static str, String)> {
        if self.pending.is_some() {
            Some((
                "SearchLoading",
                lang.pick("Hledám v celé schránce…", "Searching the entire mailbox…")
                    .into(),
            ))
        } else if self.invalid {
            Some(("SearchInvalid", lang.pick(
                "Použijte nejvýše 256 znaků bez uvozovek, zpětných lomítek a řídicích znaků.",
                "Use up to 256 characters without double quotes, backslashes or control characters."
            ).into()))
        } else if let Some(error) = self.failure {
            Some((
                "SearchFailed",
                format!(
                    "{} {}",
                    lang.pick("Hledání selhalo.", "Search failed."),
                    explain(error, lang)
                ),
            ))
        } else if self.changed(applied) {
            Some((
                "SearchEdited",
                lang.pick(
                    "Změněný dotaz zatím nebyl odeslán.",
                    "Edited search has not been submitted.",
                )
                .into(),
            ))
        } else {
            None
        }
    }
}

impl Client {
    pub(crate) fn search_summary(&self, cx: &Ctx, interactive: bool) -> View {
        let link = &self.connection;
        let Some(account) = link.account.as_ref().filter(|a| a.is_live()) else {
            return Border::new().into();
        };
        let l = self.lang;
        let applied = account.search.as_deref();
        let notice = link.search.notice(applied, l);
        if applied.is_none() && notice.is_none() {
            return Border::new().into();
        }
        let mut lines = Vec::<View>::new();
        if let Some(term) = applied {
            let scope = format!(
                "{} · {}",
                l.pick("Celá schránka", "Entire mailbox"),
                crate::inspection::mark(term)
            );
            lines.push(
                inline(&scope)
                    .automation_id("SearchApplied")
                    .font_weight(FontWeight::SEMI_BOLD)
                    .tooltip(&scope),
            );
        }
        if let Some((id, message)) = notice {
            lines.push(
                TextBlock::new()
                    .text(message)
                    .automation_id(id)
                    .text_wrapping(TextWrapping::Wrap)
                    .font_size(13.)
                    .into(),
            );
        }
        let label = l.pick("Zrušit hledání", "Clear search");
        Grid::new()
            .grid_row(1)
            .columns([G::STAR, G::Auto])
            .margin(Thickness::new(12., 0., 8., 8.))
            .children((
                StackPanel::new().spacing(3.).children(lines),
                tool(Symbol::Cancel, label, false)
                    .grid_column(1)
                    .automation_id("ClearSearch")
                    .is_enabled(interactive && link.task.is_none())
                    .on_click(cx.message(Command::Network(Request::ClearSearch)))
                    .tooltip(label),
            ))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_search_and_refresh_do_not_replace_edits() {
        let mut s = Search::default();
        s.edit("first".into());
        assert_eq!(s.start().as_deref(), Some("first"));
        s.edit("second".into());
        s.loaded(Some("first"), false);
        assert_eq!(s.draft, "second");
        assert_eq!(
            s.notice(Some("first"), Language::En).unwrap().0,
            "SearchEdited"
        );
        s.loaded(Some("first"), true);
        assert_eq!(s.draft, "second");
        s.loaded(None, false);
        assert!(s.draft.is_empty());
    }

    #[test]
    fn errors_belong_only_to_the_submitted_query() {
        let mut s = Search::default();
        let error = Failure::Read(GraphError::Network);
        s.edit("invalid\"".into());
        assert!(s.start().is_none());
        assert!(s.unsuccessful());
        s.edit("valid".into());
        assert!(s.start().is_some());
        assert!(s.failed(error));
        assert_eq!(s.notice(None, Language::Cs).unwrap().0, "SearchFailed");
        assert!(s.start().is_some());
        s.edit("another".into());
        assert!(s.failed(error));
        assert!(!s.unsuccessful());
        assert!(!s.failed(error));
        s.edit(String::new());
        assert_eq!(s.start().as_deref(), Some(""));
        s.loaded(None, false);
        assert!(s.notice(None, Language::En).is_none());
    }
}
