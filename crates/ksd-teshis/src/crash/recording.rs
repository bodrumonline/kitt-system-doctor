//! What the black box kept of a start: the last measurements before an end
//! that no log can tell.

use ksd_olcum::reading::Why;
use ksd_olcum::setup::Part;
use ksd_olcum::tape::{Event, Sample, Tape, Value};

use super::{Ended, span};
use crate::text::{Lang, Text, num, text};

/// Points of a curve, as many as the graphs of the window have.
pub const POINTS: usize = 60;
/// Older last values say nothing about the end.
const NEAR: f64 = 60.0;
/// The last minutes are looked through for what is out of the ordinary.
const LATE: f64 = 300.0;

#[derive(Clone, Debug)]
pub struct Recording {
    pub tape: Tape,
    /// Seconds from its last measurement to the last known record; negative
    /// when the black box went on for longer.
    pub rest: f64,
    /// It covers the end of the session.
    pub at_end: bool,
    /// What the measurements show, without a verdict.
    pub notes: Vec<Text>,
    /// What stays open.
    pub open: Vec<Text>,
    /// Messages of the kernel that did not make it into the log.
    pub extra: Vec<Event>,
}

/// One measured quantity over the last minutes.
#[derive(Clone, Debug)]
pub struct Curve {
    pub id: String,
    pub title: Text,
    /// Empty unless there are several of a kind.
    pub subject: String,
    pub unit: &'static str,
    /// The top of its scale when it has one.
    pub full: Option<f32>,
    /// Oldest first, the highest of each stretch.
    pub points: Vec<Value>,
    pub last: Value,
    pub peak: Value,
}

impl Recording {
    /// `ran` is how long the session ran by its records, if there are any;
    /// `extra` are those of them that the log does not have.
    pub fn new(tape: Tape, extra: Vec<Event>, ran: Option<f64>, ended: Ended) -> Self {
        let open = !matches!(ended, Ended::Orderly | Ended::Running);
        let rest = ran.map_or(0.0, |r| r - tape.last());
        let mut out = Self {
            at_end: tape.ended.is_none() && open && rest <= NEAR,
            rest,
            notes: vec![],
            open: vec![],
            extra,
            tape,
        };
        if ran.is_some() && ended != Ended::Running {
            out.place();
        }
        out.look();
        out.doubt(ended);
        out
    }

    /// Where it ends beside the log.
    fn place(&mut self) {
        let rest = self.rest;
        self.notes.push(if rest < 0.0 {
            text!(l =>
                format!("Kara kutu, oturumun bilinen son kaydından sonra {} daha ölçüm yazmış.", span(l, -rest)),
                format!("The black box went on measuring for {} after the last known record of the session.", span(l, -rest)))
        } else {
            text!(l =>
                format!("Kara kutunun son ölçümü, oturumun bilinen son kaydından {} önce.", span(l, rest)),
                format!("The last measurement of the black box is {} before the last known record of the session.", span(l, rest)))
        });
    }

    fn look(&mut self) {
        let t = &self.tape;
        let Some(end) = t.samples.last() else {
            return;
        };
        let known = self.notes.len();
        for (i, p) in t.head.sleepers.iter().enumerate() {
            let letter = |s: &Sample| s.power.as_bytes().get(i).copied().unwrap_or(b'?');
            let state = letter(end);
            let since = (t.samples.iter().rev())
                .take_while(|s| letter(s) == state)
                .last()
                .map_or(0.0, |s| end.up - s.up);
            let name = named(p);
            match state {
                b'E' => self.notes.push(text!(l =>
                    format!("{name}: çekirdeğe göre güç durumu hatalı; aygıt uykudan dönememiş."),
                    format!("{name}: the kernel has its power state as failed; the device did not come back from sleep."))),
                b'r' | b's' if since >= 10.0 => {
                    let wakes = state == b'r';
                    self.notes.push(text!(l =>
                        format!("{name}: son ölçümde {} süredir {} ve bunu bitirememiş.", span(l, since), if wakes { "uyanmaya çalışıyor" } else { "uykuya geçmeye çalışıyor" }),
                        format!("{name}: at the last measurement it had been trying to {} for {} and had not finished.", if wakes { "wake up" } else { "fall asleep" }, span(l, since))));
                }
                _ => {}
            }
        }
        for (i, c) in t.head.cards.iter().enumerate() {
            let silent = |s: &&Sample| s.cards.get(i).is_some_and(|c| c.load == Err(Why::TimedOut));
            let n = t.samples.iter().rev().take_while(silent).count();
            if n > 0 {
                let name = named(c);
                self.notes.push(text!(l =>
                    format!("{name}: son {n} ölçümde sürücü iki saniye içinde yanıt vermemiş."),
                    format!("{name}: in the last {n} measurements the driver did not answer within two seconds.")));
            }
        }
        let late = || t.samples.iter().filter(|s| end.up - s.up <= LATE);
        let most = |f: &dyn Fn(&Sample) -> Value| late().filter_map(|s| f(s).ok()).reduce(f32::max);
        if let Some(c) = most(&|s| s.celsius).filter(|c| *c >= 95.0) {
            self.notes.push(text!(l =>
                format!("İşlemci son dakikalarda {} °C'ye çıkmış. Yüksek sıcaklık tek başına kapanmanın nedeni sayılmaz.", num(l, f64::from(c), 0)),
                format!("The processor reached {} °C in the last minutes. A high temperature alone is no proof of what ended the session.", num(l, f64::from(c), 0))));
        }
        for (i, c) in t.head.cards.iter().enumerate() {
            let heat = |s: &Sample| s.cards.get(i).map_or(Err(Why::NotReported), |c| c.celsius);
            if let Some(h) = most(&heat).filter(|h| *h >= 95.0) {
                let name = named(c);
                self.notes.push(text!(l =>
                    format!("{name} son dakikalarda {} °C'ye çıkmış.", num(l, f64::from(h), 0)),
                    format!("{name} reached {} °C in the last minutes.", num(l, f64::from(h), 0))));
            }
        }
        let all = t.head.memory as f32;
        let least = late().filter_map(|s| s.free.ok()).reduce(f32::min);
        if let Some(free) = least.filter(|f| all > 0.0 && f / all < 0.03) {
            self.notes.push(text!(l =>
                format!("Bellek son dakikalarda neredeyse bitmiş: {} MiB kalmış.", num(l, f64::from(free), 0)),
                format!("Memory was nearly used up in the last minutes: {} MiB were left.", num(l, f64::from(free), 0))));
        }
        for (most, tr, en) in [
            (most(&|s| s.waits.memory_all), "bellek", "memory"),
            (most(&|s| s.waits.io_all), "disk", "the disk"),
        ] {
            if let Some(w) = most.filter(|w| *w >= 40.0) {
                self.notes.push(text!(l =>
                    format!("Son dakikalarda bütün işler zamanın %{} kadarında {tr} bekledi.", num(l, f64::from(w), 0)),
                    format!("In the last minutes all work waited for {en} {} % of the time.", num(l, f64::from(w), 0))));
            }
        }
        if !self.extra.is_empty() {
            let n = self.extra.len();
            self.notes.push(text!(l =>
                format!("Günlüğe ulaşamayan {n} çekirdek iletisi yalnızca kara kutuda bulundu; aşağıdaki çizelgeye katıldı."),
                format!("Messages of the kernel that did not reach the log and were found only in the black box: {n}. They are part of the time line below.")));
        }
        if self.notes.len() == known && self.at_end {
            self.notes.push(text!(
                "Son dakikalarda ölçülen değerlerin hiçbiri olağandışı değil. Bu, donanımın sağlam olduğunu göstermez.",
                "None of the values measured in the last minutes is out of the ordinary. That does not show the hardware is sound."
            ));
        }
    }

    fn doubt(&mut self, ended: Ended) {
        let t = &self.tape;
        let closed = ended == Ended::Orderly;
        let open = !closed && ended != Ended::Running;
        if open && let Some((_, up)) = t.ended {
            let before = up - t.last() + self.rest;
            self.open.push(text!(l =>
                format!("Kara kutu bitişten {} önce durdurulmuş; son dakikalar kayıtlı değil.", span(l, before.max(0.0))),
                format!("The black box was stopped {} before the end; the last minutes are not recorded.", span(l, before.max(0.0)))));
        } else if open && !self.at_end {
            let rest = self.rest;
            self.open.push(text!(l =>
                format!("Kara kutu bitişten {} önce susmuş; o ana ait ölçüm yok.", span(l, rest)),
                format!("The black box fell silent {} before the end; there is no measurement of that moment.", span(l, rest))));
        } else if closed && t.ended.is_none() {
            self.open.push(text!(
                "Oturum düzgün kapanmış, ama kara kutunun kapanış işareti yok: kaydedici ondan önce sonlanmış.",
                "The session ended in order, but the black box has no mark of its end: the recorder ended before that."
            ));
        }
        if self.at_end {
            self.open.push(text!(
                "Ölçümler diske on saniyede bir yazılır; donma ya da elektrik kesintisi anındaki son saniyeler eksik olabilir.",
                "Measurements reach the disk every ten seconds; the last seconds before a freeze or a power cut may be missing."
            ));
        }
        let step = t.head.interval as f64 * 3.0;
        let gap = (t.samples.windows(2))
            .filter(|w| !w[1].slept)
            .map(|w| w[1].up - w[0].up)
            .fold(0.0, f64::max);
        if gap > step {
            self.open.push(text!(l =>
                format!("Ölçümler arasında {} süren boşluk var.", span(l, gap)),
                format!("There is a gap of {} between measurements.", span(l, gap))));
        }
        if t.damaged > 0 {
            let n = t.damaged;
            self.open.push(text!(l =>
                format!("Kara kutunun {n} satırı bozuk ya da yarım; bunlar kullanılmadı."),
                format!("{n} lines of the black box are damaged or half written; they were left out.")));
        }
        if let Some(why) = t.head.log {
            self.open.push(text!(l =>
                format!("Kara kutu çekirdek iletilerini okuyamamış: {}.", why.text(l)),
                format!("The black box could not read the messages of the kernel: {}.", why.text(l))));
        }
    }

    /// Curves over the last `secs`; they end with the last measurement.
    pub fn curves(&self, secs: f64) -> Vec<Curve> {
        let t = &self.tape;
        let mut out = Vec::new();
        let mut add =
            |id: String, title, subject: &str, unit, full, f: &dyn Fn(&Sample) -> Value| {
                let (points, last, peak) = self.points(secs, f);
                out.push(Curve {
                    id,
                    title,
                    subject: subject.into(),
                    unit,
                    full,
                    points,
                    last,
                    peak,
                });
            };
        let all = t.head.memory as f32;
        let used = move |free: Value| match free {
            Ok(_) if all <= 0.0 => Err(Why::NotReported),
            v => v.map(|f| (1.0 - f / all) * 100.0),
        };
        let pct = Some(100.0);
        add(
            "cpu".into(),
            text!("İşlemci yükü", "Processor load"),
            "",
            "%",
            pct,
            &|s| s.cpu,
        );
        add(
            "cpu-temperature".into(),
            text!("İşlemci sıcaklığı", "Processor temperature"),
            "",
            "°C",
            None,
            &|s| s.celsius,
        );
        add(
            "memory".into(),
            text!("Kullanılan bellek", "Memory in use"),
            "",
            "%",
            pct,
            &|s| used(s.free),
        );
        add(
            "swap".into(),
            text!("Kullanılan takas", "Swap in use"),
            "",
            "MiB",
            None,
            &|s| s.swap,
        );
        add(
            "memory-wait".into(),
            text!("Bellek bekleyen işler", "Work waiting for memory"),
            "",
            "%",
            pct,
            &|s| s.waits.memory,
        );
        add(
            "disk-wait".into(),
            text!("Disk bekleyen işler", "Work waiting for the disk"),
            "",
            "%",
            pct,
            &|s| s.waits.io,
        );
        for (i, d) in t.head.disks.iter().enumerate() {
            let of = move |s: &Sample| s.disks.get(i).map_or(Err(Why::NotReported), |d| d.busy);
            let slow = move |s: &Sample| s.disks.get(i).map_or(Err(Why::NotReported), |d| d.wait);
            add(
                format!("disk{i}-busy"),
                text!("Disk meşgul", "Disk busy"),
                d,
                "%",
                pct,
                &of,
            );
            add(
                format!("disk{i}-latency"),
                text!("Disk yanıt süresi", "Disk response time"),
                d,
                "ms",
                None,
                &slow,
            );
        }
        for (i, c) in t.head.cards.iter().enumerate() {
            let name = named(c);
            let of = move |s: &Sample| s.cards.get(i).copied();
            let none = Err(Why::NotReported);
            add(
                format!("gpu{i}-load"),
                text!("GPU yükü", "GPU load"),
                &name,
                "%",
                pct,
                &|s| of(s).map_or(none, |c| c.load),
            );
            add(
                format!("gpu{i}-memory"),
                text!("GPU belleği", "GPU memory"),
                &name,
                "MiB",
                None,
                &|s| of(s).map_or(none, |c| c.memory),
            );
            add(
                format!("gpu{i}-temperature"),
                text!("GPU sıcaklığı", "GPU temperature"),
                &name,
                "°C",
                None,
                &|s| of(s).map_or(none, |c| c.celsius),
            );
            add(
                format!("gpu{i}-power"),
                text!("GPU gücü", "GPU power"),
                &name,
                "W",
                None,
                &|s| of(s).map_or(none, |c| c.watts),
            );
        }
        out
    }

    fn points(&self, secs: f64, f: &dyn Fn(&Sample) -> Value) -> (Vec<Value>, Value, Value) {
        let end = self.tape.last();
        let step = secs / POINTS as f64;
        let mut points: Vec<Value> = vec![Err(Why::NoBaseline); POINTS];
        let mut last = Err(Why::NoBaseline);
        let mut peak = Err(Why::NoBaseline);
        let higher = |old: Value, new: Value| match (old, new) {
            (Ok(a), Ok(b)) => Ok(a.max(b)),
            (Ok(a), Err(_)) => Ok(a),
            (Err(_), new) => new,
        };
        for s in &self.tape.samples {
            // Measurements come a little early or late.
            let back = ((end - s.up) / step).round();
            if back < POINTS as f64 && back >= 0.0 {
                let p = &mut points[POINTS - 1 - back as usize];
                last = f(s);
                *p = higher(*p, last);
                peak = higher(peak, last);
            }
        }
        (points, last, peak)
    }

    /// How long the recording is, in seconds.
    pub fn length(&self) -> f64 {
        let first = self.tape.samples.first().map_or(0.0, |s| s.up);
        (self.tape.last() - first).max(0.0)
    }

    /// Changes of how devices sleep, oldest first: seconds before the last
    /// measurement, the device, the state before and after.
    pub fn sleeps(&self) -> Vec<(f64, &Part, char, char)> {
        let end = self.tape.last();
        let mut out = Vec::new();
        for w in self.tape.samples.windows(2) {
            for (p, (a, b)) in
                (self.tape.head.sleepers.iter()).zip(w[0].power.chars().zip(w[1].power.chars()))
            {
                if a != b {
                    out.push((end - w[1].up, p, a, b));
                }
            }
        }
        out
    }
}

/// The word for a letter of [`tape::state`](ksd_olcum::tape::state).
pub fn sleep_word(state: char) -> Text {
    match state {
        'A' => text!("uyanık", "awake"),
        'S' => text!("uyuyor", "asleep"),
        's' => text!("uykuya geçiyor", "falling asleep"),
        'r' => text!("uyanıyor", "waking up"),
        'E' => text!("hatalı", "failed"),
        '-' => text!("uyku desteği yok", "cannot sleep"),
        _ => text!("okunamadı", "not readable"),
    }
}

impl Curve {
    /// A value with its unit, or why there is none.
    pub fn shown(&self, v: Value, l: Lang) -> String {
        match v {
            Ok(v) => match self.unit {
                "%" => crate::text::pct(l, f64::from(v) / 100.0),
                "MiB" => format!("{} MiB", num(l, v.into(), 0)),
                unit => format!("{} {unit}", num(l, v.into(), 1)),
            },
            Err(why) => missing(why, l).into(),
        }
    }

    /// Nothing was measured in the whole stretch.
    pub fn empty(&self) -> bool {
        self.peak.is_err()
    }
}

/// A gap in a recording is no "first sample", and a disk without a request has
/// no response time.
fn missing(why: Why, l: Lang) -> &'static str {
    match (why, l) {
        (Why::NoBaseline, Lang::Tr) => "ölçüm yok",
        (Why::NoBaseline, Lang::En) => "no measurement",
        (Why::NoTarget, Lang::Tr) => "istek olmadı",
        (Why::NoTarget, Lang::En) => "no requests",
        (why, l) => why.text(l),
    }
}

pub fn named(p: &Part) -> String {
    match p.name.as_str() {
        "" => p.bdf.clone(),
        n => format!("{n} ({})", p.bdf),
    }
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
