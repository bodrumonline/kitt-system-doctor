//! JSON with stable English keys whatever the language of the texts. Units are
//! part of the keys, and a value that could not be measured is never a number.

use crate::doc::{Block, Cell, Doc, FORMAT, Fact, Item, Method, Table};
use crate::words::iso;
use ksd_cozum::json::Writer as Json;
use ksd_cozum::seal::Target;

pub use ksd_cozum::REPORT as NAME;

pub(super) fn write(doc: &Doc) -> String {
    let mut j = Json::default();
    let m = &doc.meta;
    j.object(|j| {
        j.key("format").text(NAME);
        j.key("format_version").number(f64::from(FORMAT));
        j.key("language").text(match doc.lang {
            ksd_teshis::text::Lang::Tr => "tr",
            ksd_teshis::text::Lang::En => "en",
        });
        j.key("program").object(|j| {
            j.key("name").text("KITT System Doctor");
            j.key("version").text(&m.version);
        });
        j.key("report").object(|j| {
            j.key("kind").text(doc.kind.id());
            j.key("title").text(&doc.title);
            j.key("created").text(&iso(m.created));
            j.key("created_unix").number(m.created.floor());
        });
        j.key("measurement").object(|j| {
            j.key("method").text(m.method.id());
            j.key("explanation").text(match m.method {
                Method::Window => "averages of what the open window had measured before",
                Method::Timed => "averages of a measurement made for this report",
            });
            j.key("from").text(&iso(m.from));
            j.key("seconds").number((m.secs * 10.0).round() / 10.0);
        });
        j.key("log_period");
        match m.log {
            Some((from, to)) => j.object(|j| {
                j.key("from").text(&iso(from));
                j.key("from_unix").number(from.floor());
                j.key("to").text(&iso(to));
            }),
            None => j.raw("null"),
        }
        j.key("privacy").object(|j| {
            j.key("anonymized").boolean(m.anonymous);
            j.key("secrets_removed").boolean(true);
        });
        if let Some(o) = &doc.origin {
            j.key("origin").value(&o.value());
            j.key("targets").array(|j| {
                for t in &doc.targets {
                    j.item().object(|j| target(j, t));
                }
            });
        }
        j.key("checked").array(|j| {
            for c in &m.checked {
                j.item().text(c);
            }
        });
        j.key("overview").array(|j| facts(j, &doc.head));
        j.key("metrics").array(|j| {
            for x in &doc.metrics {
                j.item().object(|j| {
                    j.key("key").text(&x.key);
                    j.key("label").text(&x.label);
                    j.key("unit").text(x.unit.id());
                    match &x.stat {
                        Ok(s) => {
                            j.key("mean").number(s.mean);
                            j.key("min").number(s.min);
                            j.key("max").number(s.max);
                            j.key("last").number(s.last);
                            j.key("samples").number(s.samples as f64);
                        }
                        Err(why) => j.key("unmeasured").text(why),
                    }
                });
            }
        });
        j.key("sections").array(|j| {
            for s in &doc.sections {
                j.item().object(|j| {
                    j.key("id").text(s.id);
                    j.key("title").text(&s.title);
                    j.key("notes").array(|j| lines(j, &s.intro));
                    j.key("blocks").array(|j| {
                        for b in &s.blocks {
                            j.item().object(|j| block(j, b));
                        }
                    });
                });
            }
        });
    });
    j.out.push('\n');
    j.out
}

fn target(j: &mut Json, t: &Target) {
    j.key("id").text(&t.id);
    j.key("kind").text(t.kind.id());
    j.key("name").text(&t.name);
    j.key("detail").text(&t.detail);
    if let Some(pid) = t.pid {
        j.key("pid").number(f64::from(pid));
    }
    j.key("actions").array(|j| {
        for a in &t.actions {
            j.item().text(a);
        }
    });
}

fn lines(j: &mut Json, all: &[String]) {
    for line in all {
        j.item().text(line);
    }
}

fn block(j: &mut Json, b: &Block) {
    let mut head = |kind: &str, id: &str, title: &str| {
        j.key("type").text(kind);
        j.key("id").text(id);
        j.key("title").text(title);
    };
    match b {
        Block::Facts {
            id,
            title,
            facts: all,
        } => {
            head("facts", id, title);
            j.key("facts").array(|j| facts(j, all));
        }
        Block::Lines {
            id,
            title,
            lines: all,
        } => {
            head("lines", id, title);
            j.key("lines").array(|j| lines(j, all));
        }
        Block::Items { id, title, items } => {
            head("findings", id, title);
            j.key("findings").array(|j| {
                for i in items {
                    j.item().object(|j| item(j, i));
                }
            });
        }
        Block::Table(t) => {
            head("table", t.id, &t.title);
            table(j, t);
        }
        Block::Tree { id, title, nodes } => {
            head("tree", id, title);
            j.key("nodes").array(|j| {
                for n in nodes {
                    j.item().object(|j| {
                        j.key("pid").number(f64::from(n.pid));
                        j.key("parent_pid");
                        match n.parent {
                            Some(p) => j.number(f64::from(p)),
                            None => j.raw("null"),
                        }
                        j.key("depth").number(n.depth as f64);
                        j.key("name").text(&n.name);
                        j.key("unit").text(&n.unit);
                        j.key("note").text(&n.note);
                    });
                }
            });
        }
    }
}

fn facts(j: &mut Json, all: &[Fact]) {
    for f in all {
        j.item().object(|j| {
            j.key("key").text(&f.key);
            j.key("label").text(&f.label);
            j.key("value");
            cell(j, &f.value);
            if let Cell::Number(_, text) = &f.value {
                j.key("text").text(text);
            }
        });
    }
}

fn cell(j: &mut Json, c: &Cell) {
    match c {
        Cell::Text(s) => j.text(s),
        Cell::Number(v, _) => j.number(*v),
        Cell::Time(at) => j.text(&iso(*at)),
        Cell::Missing(why) => j.object(|j| j.key("unmeasured").text(why)),
        Cell::Empty => j.raw("null"),
    }
}

fn table(j: &mut Json, t: &Table) {
    if !t.note.is_empty() {
        j.key("note").text(&t.note);
    }
    j.key("columns").object(|j| {
        for c in &t.columns {
            j.key(c.key).text(&c.title);
        }
    });
    j.key("rows").array(|j| {
        for row in &t.rows {
            j.item().object(|j| {
                for (c, v) in t.columns.iter().zip(row) {
                    j.key(c.key);
                    cell(j, v);
                }
            });
        }
    });
}

fn item(j: &mut Json, i: &Item) {
    j.key("key").text(&i.key);
    j.key("title").text(&i.title);
    j.key("state").text(i.when.id());
    j.key("current").boolean(i.when.is_current());
    j.key("severity").text(i.severity.0);
    j.key("certainty");
    match &i.certainty {
        Some((id, _)) => j.text(id),
        None => j.raw("null"),
    }
    for (key, at) in [("first", i.first), ("last", i.last)] {
        if let Some(at) = at {
            j.key(key).text(&iso(at));
            // The clock of the texts may have changed between two reports.
            j.key(&format!("{key}_unix")).number(at.floor());
        }
    }
    if let Some(n) = i.times {
        j.key("times").number(n as f64);
    }
    j.key("details").object(|j| {
        for p in &i.parts {
            j.key(p.key).array(|j| lines(j, &p.lines));
        }
    });
}
