//! Named groups of values, as most hardware pages show them. The models are
//! kept between samples, so that only a value that changed is drawn again.

use std::rc::Rc;

use ksd_olcum::reading::Reading;
use slint::{ModelRc, SharedString, VecModel};

use crate::lang;
use crate::ui::model::sync;
use crate::{InfoGroup, StatLine};

const NOT_MEASURED: i32 = 1;
const ATTENTION: i32 = 2;
const GOOD: i32 = 3;

pub struct Group {
    title: String,
    rows: Vec<StatLine>,
    note: String,
}

impl Group {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
            note: String::new(),
        }
    }

    fn push(&mut self, label: &str, value: String, level: i32) {
        self.rows.push(StatLine {
            label: label.into(),
            value: value.into(),
            separator: false,
            level,
        });
    }

    pub fn row(mut self, label: &str, value: impl Into<String>) -> Self {
        self.push(label, value.into(), 0);
        self
    }

    /// Leaves the row out when the system does not know the value at all.
    pub fn some(self, label: &str, value: Option<impl Into<String>>) -> Self {
        match value {
            Some(v) => self.row(label, v),
            None => self,
        }
    }

    /// The value, or why there is none.
    pub fn reading<T: Copy>(
        mut self,
        label: &str,
        r: &Reading<T>,
        show: impl Fn(T) -> String,
    ) -> Self {
        match (r.get(), r.why()) {
            (Some(v), _) => self.push(label, show(v), 0),
            (None, Some(why)) => {
                self.push(label, why.text(lang::current()).into(), NOT_MEASURED);
            }
            (None, None) => {}
        }
        self
    }

    /// Marks the last row when `bad`, or as good when it is known not to be.
    pub fn judged(mut self, bad: Option<bool>) -> Self {
        if let (Some(r), Some(bad)) = (self.rows.last_mut(), bad) {
            r.level = if bad { ATTENTION } else { GOOD };
        }
        self
    }

    /// Marks the last row when `bad`.
    pub fn warn_if(mut self, bad: bool) -> Self {
        if let Some(r) = self.rows.last_mut().filter(|_| bad) {
            r.level = ATTENTION;
        }
        self
    }

    pub fn unknown(mut self, label: &str, why: &str) -> Self {
        self.push(label, why.into(), NOT_MEASURED);
        self
    }

    pub fn note(mut self, text: impl Into<String>) -> Self {
        self.note = text.into();
        self
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.note.is_empty()
    }
}

#[derive(Default)]
struct Column {
    groups: Rc<VecModel<InfoGroup>>,
    rows: Vec<Rc<VecModel<StatLine>>>,
}

impl Column {
    fn show(&mut self, groups: Vec<Group>) -> ModelRc<InfoGroup> {
        let mut out = Vec::with_capacity(groups.len());
        for (i, g) in groups.into_iter().enumerate() {
            if self.rows.len() <= i {
                self.rows.push(Rc::default());
            }
            sync(&self.rows[i], g.rows);
            out.push(InfoGroup {
                title: SharedString::from(&g.title),
                rows: ModelRc::from(self.rows[i].clone()),
                note: SharedString::from(&g.note),
            });
        }
        sync(&self.groups, out);
        ModelRc::from(self.groups.clone())
    }
}

#[derive(Default)]
pub struct Groups {
    left: Column,
    right: Column,
}

impl Groups {
    /// Puts the groups into two columns by turns, so that a group never
    /// changes sides because another one grew.
    pub fn show(&mut self, groups: Vec<Group>) -> (ModelRc<InfoGroup>, ModelRc<InfoGroup>) {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (i, g) in groups.into_iter().filter(|g| !g.is_empty()).enumerate() {
            if i % 2 == 0 { &mut left } else { &mut right }.push(g);
        }
        (self.left.show(left), self.right.show(right))
    }
}

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;
