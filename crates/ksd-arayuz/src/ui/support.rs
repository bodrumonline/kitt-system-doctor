//! The page for voluntary support. Nothing here is shown, counted or opened
//! unless the user came to the page and pressed the button.

use slint::{ModelRc, SharedString, VecModel};

use crate::MainWindow;
use crate::lang::{Lang, current, t};
use crate::support::{AMOUNTS, PAGES, Page, Pages};
use crate::ui::task::Task;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Note {
    #[default]
    None,
    /// This build has no page for payments, so nothing was opened.
    Tried,
    Opened,
    NoBrowser,
}

pub struct State {
    pages: Pages,
    opener: &'static str,
    chosen: usize,
    note: Note,
    opening: Option<Task<bool>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            pages: PAGES,
            opener: "xdg-open",
            chosen: 0,
            note: Note::None,
            opening: None,
        }
    }
}

impl State {
    pub fn choose(&mut self, i: usize) {
        if i < AMOUNTS.len() && self.opening.is_none() {
            self.chosen = i;
            self.note = Note::None;
        }
    }

    pub fn amount(&self) -> u32 {
        AMOUNTS[self.chosen]
    }

    pub fn page(&self) -> Option<Page> {
        self.pages.of(self.chosen)
    }

    /// The button. Without a page for payments it only says so.
    pub fn press(&mut self) {
        if self.opening.is_some() {
            return;
        }
        let Some(Page { link, .. }) = self.page() else {
            self.note = Note::Tried;
            return;
        };
        self.note = Note::None;
        let opener = self.opener;
        self.opening = Some(Task::run(move || link.open(opener)));
    }

    /// Call while the page is on screen; tells whether something new came in.
    pub fn poll(&mut self) -> bool {
        let Some(opened) = Task::take(&mut self.opening) else {
            return false;
        };
        self.note = if opened {
            Note::Opened
        } else {
            Note::NoBrowser
        };
        true
    }

    fn told(&self) -> String {
        match self.note {
            Note::None => String::new(),
            Note::Tried => format!(
                "{} USD: {}",
                self.amount(),
                t(
                    "seçim çalışıyor. Test modunda olduğu için hiçbir adres açılmadı.",
                    "the choice works. Nothing was opened, because this is test mode."
                )
            ),
            Note::Opened => {
                let sent = t(
                    "PayPal sayfası tarayıcınıza gönderildi.",
                    "PayPal's page was handed to your browser.",
                );
                let sum = self.amount();
                let enter = match (self.page(), current()) {
                    (Some(Page { fixed: false, .. }), Lang::Tr) => {
                        format!(" Oradaki tutar alanına {sum} USD yazın.")
                    }
                    (Some(Page { fixed: false, .. }), Lang::En) => {
                        format!(" Enter {sum} USD into the amount field there.")
                    }
                    _ => String::new(),
                };
                let paid = t(
                    "Ödeme ancak siz orada onaylarsanız yapılır.",
                    "Nothing is paid unless you approve it there.",
                );
                format!("{sent}{enter} {paid}")
            }
            Note::NoBrowser => t(
                "Tarayıcı açılamadı. Adresi kopyalayıp tarayıcınıza kendiniz yapıştırabilirsiniz.",
                "No browser could be opened. You can copy the address and paste it into your browser.",
            )
            .into(),
        }
    }
}

pub fn apply(window: &MainWindow, st: &State) {
    let sums: Vec<SharedString> = (AMOUNTS.iter())
        .map(|a| format!("{a} USD").into())
        .collect();
    window.set_support_amounts(ModelRc::new(VecModel::from(sums)));
    window.set_support_chosen(st.chosen as i32);
    window.set_support_busy(st.opening.is_some());
    window.set_support_failed(st.note == Note::NoBrowser);
    window.set_support_note(st.told().into());
    let page = st.page();
    window.set_support_test(page.is_none());
    window.set_support_typed(page.as_ref().is_some_and(|p| !p.fixed));
    let link = page.as_ref().map_or("", |p| p.link.as_str());
    window.set_support_link(link.into());
}

#[cfg(test)]
#[path = "support_tests.rs"]
mod tests;
