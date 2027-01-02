//! Turns the records of the system log into incidents: what belongs together,
//! whether it still goes on, what its codes mean and what can be done. Works
//! on records alone, so that every rule can be tested with invented ones.

mod codes;
mod crash;
mod desktop;
mod explain;
mod level;
pub(crate) mod sort;

use std::collections::{HashMap, HashSet};

use ksd_olcum::faults::limits::{self, BESIDE, SHUTDOWN, TOGETHER};
use ksd_olcum::faults::{self, Class, End, Fault, Faults, Level, Link, Outcome, Pattern};
use ksd_olcum::journal::Kind;
use ksd_olcum::records::{Log, Note, Present, Record};
use ksd_olcum::schedule::local_time;
use ksd_olcum::services::{ServiceInfo, ServiceScope};

use crate::Severity;
use crate::chain;
use crate::faults as texts;
use crate::finding::Place;
use crate::remedy::{self, Remedy};
use crate::text::{Lang, Text, text};
pub use sort::Area;
use sort::Topic;

const MOST_TOGETHER: usize = 4;
/// Raw records kept for one incident; the newest ones.
const RAW: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Checked just now, not concluded from old records.
    Ongoing,
    Repeating,
    Past,
}

impl State {
    pub fn text(self, l: Lang) -> &'static str {
        match (self, l) {
            (State::Ongoing, Lang::Tr) => "Sürüyor",
            (State::Ongoing, Lang::En) => "Ongoing",
            (State::Repeating, Lang::Tr) => "Tekrarlıyor",
            (State::Repeating, Lang::En) => "Repeating",
            (State::Past, Lang::Tr) => "Geçmiş",
            (State::Past, Lang::En) => "Past",
        }
    }
}

/// How firmly something about an incident is known. Every page and every format
/// of a report shows the three under headings of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    Proven,
    Likely,
    Guessed,
}

pub const CLAIMS: [Claim; 3] = [Claim::Proven, Claim::Likely, Claim::Guessed];

impl Claim {
    pub fn text(self, l: Lang) -> &'static str {
        match (self, l) {
            (Claim::Proven, Lang::Tr) => "Kanıtlanan",
            (Claim::Proven, Lang::En) => "Proven",
            (Claim::Likely, Lang::Tr) => "Muhtemel neden ya da sonuç",
            (Claim::Likely, Lang::En) => "Likely cause or effect",
            (Claim::Guessed, Lang::Tr) => "Doğrulanmamış olasılık",
            (Claim::Guessed, Lang::En) => "Unverified possibility",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Incident {
    pub area: Area,
    pub state: State,
    /// 0 note, 1 warning, 2 serious; how much it matters while it goes on.
    pub weight: u8,
    /// Why it has this weight, by what it did.
    pub gravity: Vec<Text>,
    /// Temporary or harmless; must not stand between real errors.
    pub minor: bool,
    pub problem: Text,
    /// The device, unit or program it is about; empty when none is named.
    pub subject: String,
    /// Of a crash: what tells this one from others of the same program; see
    /// [`ksd_olcum::crashes::Sign::key`].
    pub sign: String,
    /// The program behind it, as far as the log tells.
    pub origin: Option<Text>,
    pub meaning: Text,
    /// Codes found in the records, in plain words.
    pub codes: Vec<(String, Text)>,
    /// Why it counts as ongoing, repeating or past.
    pub basis: Text,
    /// Seconds since 1970; `None` when the period holds no record of it.
    pub first: Option<f64>,
    pub last: Option<f64>,
    /// Events apart from each other.
    pub times: usize,
    /// Records of them, each counted once.
    pub records: usize,
    /// Lines of the log they were read from, with the copies of a record.
    pub lines: usize,
    /// There may be records, but this user may not read them.
    pub hidden: bool,
    /// What a record states itself, never more than it says.
    pub proven: Vec<Text>,
    /// What records point to without stating it.
    pub likely: Vec<Text>,
    /// What can lie behind such an event in general. No record supports it
    /// here, so it must never be read as a finding.
    pub causes: Vec<Text>,
    /// The safest first; the program carries none of them out.
    pub remedies: Vec<Remedy>,
    /// Of a warning of a driver: whether it did any harm, by what was looked at.
    pub harm: Vec<Text>,
    /// The last error the program or unit wrote itself.
    pub said: Option<Text>,
    pub open: Vec<Text>,
    /// What else happened at the same time.
    pub together: Vec<Text>,
    /// With several graphics cards: which gave the picture, which had trouble.
    pub cards: Vec<Text>,
    /// Steps of an event of the graphics or of a crash of the desktop, with
    /// what ties them together.
    pub chain: Vec<Text>,
    /// The last recovery failed and the same start still runs.
    pub unrecovered: bool,
    pub places: Vec<Place>,
    /// Of a device or driver: the same events in the model all pages share.
    pub faults: Vec<Fault>,
    /// Newest first: time, source and text as the log has them.
    pub raw: Vec<(f64, String)>,
}

/// Records of one topic about one device, unit or program.
struct Group<'a> {
    topic: Topic,
    subject: String,
    user: bool,
    /// A unit listed as failed without a record.
    unit: Option<(String, bool)>,
    hits: Vec<&'a Record>,
    /// Records of services that a crash of the desktop took along.
    with: Vec<&'a Record>,
    /// Lines that hold one of the records a second time.
    copies: usize,
}

/// The state of things now and names that the records themselves lack.
struct Context<'a> {
    log: &'a Log,
    faults: &'a Faults,
    present: &'a Present,
    commands: &'a sort::Commands,
    units: HashMap<(&'a str, bool), &'a ServiceInfo>,
    /// Boots that ended in order, with their last moment.
    ended: HashMap<&'a str, f64>,
    now: f64,
}

pub fn find(
    log: &Log,
    faults: &Faults,
    units: &[ServiceInfo],
    present: &Present,
    now: f64,
) -> Vec<Incident> {
    let is_user = |s: &ServiceInfo| s.scope == ServiceScope::User;
    // The description still has the command when the log does not.
    let mut commands = log.commands.clone();
    commands.extend(units.iter().filter_map(|s| {
        let (_, command) = s.description.split_once("[systemd-run] ")?;
        Some((s.name.clone(), command.to_string()))
    }));
    let c = Context {
        log,
        faults,
        present,
        commands: &commands,
        units: (units.iter())
            .map(|s| ((s.name.as_str(), is_user(s)), s))
            .collect(),
        ended: ended(&log.records),
        now,
    };
    let mut groups = group(&c);
    let known: HashSet<(String, bool)> = groups
        .iter()
        .filter(|g| matches!(g.topic, Topic::Unit | Topic::Dependent | Topic::Temporary))
        .flat_map(|g| {
            g.hits
                .iter()
                .filter_map(|r| Some((r.unit.clone()?, r.user)))
        })
        .collect();
    // Failed before the period, and still in that state.
    for s in units.iter().filter(|s| s.active == "failed") {
        if known.contains(&(s.name.clone(), is_user(s))) {
            continue;
        }
        let (topic, subject, user) = if sort::temporary(&s.name, &commands) {
            let subject = sort::purpose(&s.name, &commands);
            (Topic::Temporary, subject, false)
        } else {
            (Topic::Unit, s.name.clone(), is_user(s))
        };
        if !(groups.iter()).any(|g| (&g.topic, &g.subject, g.user) == (&topic, &subject, user)) {
            groups.push(Group {
                topic,
                subject,
                user,
                unit: Some((s.name.clone(), is_user(s))),
                hits: vec![],
                with: vec![],
                copies: 0,
            });
        }
    }
    let mut out: Vec<Incident> = groups.iter().map(|g| incident(g, &c)).collect();
    let together: Vec<Vec<Text>> = (0..out.len())
        .map(|i| at_once(i, &groups, &out, &c))
        .collect();
    for (i, t) in out.iter_mut().zip(together) {
        i.together = t;
    }
    // Services fail often and for small reasons; devices come before them, and
    // a grave event of one stays in sight after it is over.
    let own = |i: &Incident| i.area < Area::Service;
    out.sort_by(|a, b| {
        let key = |i: &Incident| {
            let rank = match i.state {
                State::Ongoing => 0,
                _ if i.unrecovered => 1,
                _ if i.grave() => 2,
                State::Repeating => 3,
                State::Past => 4,
            };
            (i.minor, rank, !own(i), std::cmp::Reverse(i.weight))
        };
        key(a)
            .cmp(&key(b))
            .then(b.last.unwrap_or(0.0).total_cmp(&a.last.unwrap_or(0.0)))
    });
    out
}

/// Other incidents that wrote at the moment of this one. During shutdown
/// everything ends at once, which says nothing.
fn at_once(i: usize, groups: &[Group], all: &[Incident], c: &Context) -> Vec<Text> {
    let moments = |g: &Group| -> Vec<f64> {
        let closing =
            |r: &Record| (c.ended.get(r.boot.as_str())).is_some_and(|end| end - r.at < SHUTDOWN);
        (g.hits.iter())
            .filter(|r| !closing(r))
            .map(|r| r.at)
            .collect()
    };
    let own = moments(&groups[i]);
    if all[i].minor || own.is_empty() {
        return vec![];
    }
    let near = |at: &f64| {
        let next = own.partition_point(|x| x < at);
        let close = |k: usize| own.get(k).is_some_and(|x| (x - at).abs() <= BESIDE);
        close(next) || next > 0 && close(next - 1)
    };
    (0..all.len())
        .filter(|j| *j != i && !all[*j].minor && moments(&groups[*j]).iter().any(near))
        .map(|j| match (all[j].area, all[j].subject.as_str()) {
            (Area::Service | Area::Program, _) | (_, "") => all[j].problem.clone(),
            (_, s) => {
                let p = &all[j].problem;
                text!(l => format!("{}: {s}", p.get(l)), format!("{}: {s}", p.get(l)))
            }
        })
        .take(MOST_TOGETHER)
        .collect()
}

/// Last moment of every boot that was shut down in order.
fn ended(records: &[Record]) -> HashMap<&str, f64> {
    let mut last = HashMap::new();
    let mut orderly = HashSet::new();
    for r in records {
        last.insert(r.boot.as_str(), r.at);
        if faults::shutdown(r) {
            orderly.insert(r.boot.as_str());
        }
    }
    last.retain(|b, _| orderly.contains(b));
    last
}

fn group<'a>(c: &Context<'a>) -> Vec<Group<'a>> {
    let (log, faults, commands) = (c.log, c.faults, c.commands);
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<(Topic, String, bool), usize> = HashMap::new();
    let failing: HashSet<&str> = log
        .records
        .iter()
        .filter(|r| matches!(r.note, Some(Note::Failed(_) | Note::NotStarted(_))))
        .filter_map(|r| r.unit.as_deref())
        .collect();
    let dependent = sort::dependent(log);
    let twice = faults::repeats(log);
    let crashes: Vec<Record> = (log.records.iter())
        .filter(|r| r.process.as_ref().is_some_and(|p| p.desktop.is_some()))
        .cloned()
        .collect();
    let mut along: Vec<(&Record, String, String)> = Vec::new();
    let mut copies: Vec<(Topic, String, bool)> = Vec::new();
    for (copy, r, (topic, subject)) in log
        .records
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let topic = sort::topic(r, faults, commands, &failing, &dependent)?;
            Some((twice.contains(&i), r, topic))
        })
        .chain(unclean(log, faults).map(|r| (false, r, (Topic::UncleanEnd, String::new()))))
    {
        if let Some(k) = desktop::taken(&crashes, r, c).filter(|_| r.process.is_none()) {
            let (program, sign) = crash::identity(k).unwrap_or_default();
            along.push((r, program, sign));
            continue;
        }
        let user = r.user && matches!(topic, Topic::Unit | Topic::Dependent);
        if copy {
            copies.push((topic, subject, user));
            continue;
        }
        let i = *index
            .entry((topic.clone(), subject.clone(), user))
            .or_insert_with(|| {
                groups.push(Group {
                    topic,
                    subject,
                    user,
                    unit: None,
                    hits: vec![],
                    with: vec![],
                    copies: 0,
                });
                groups.len() - 1
            });
        groups[i].hits.push(r);
    }
    for key in copies {
        if let Some(i) = index.get(&key) {
            groups[*i].copies += 1;
        }
    }
    for (r, program, sign) in along {
        if let Some(i) = index.get(&(Topic::Crash(sign), program, false)) {
            groups[*i].with.push(r);
        }
    }
    groups
}

/// Starts of the kernel that no orderly shutdown preceded.
fn unclean<'a>(log: &'a Log, faults: &Faults) -> impl Iterator<Item = &'a Record> {
    let after: HashSet<String> = (faults.boots.windows(2))
        .filter(|w| w[0].ended == End::Unclean)
        .map(|w| w[1].id.clone())
        .collect();
    (log.records.iter()).filter(move |r| {
        r.kernel && r.text.starts_with("Linux version ") && after.contains(&r.boot)
    })
}

/// Crashes in the group: each process once, however often the kernel wrote
/// about it. `None` when nothing tells the processes.
fn crashes(hits: &[&Record]) -> Option<usize> {
    let mut all: Vec<(&str, u32, f64)> = Vec::new();
    for r in hits {
        let pid = r.process.as_ref()?.pid;
        let same = |(b, p, at): &(&str, u32, f64)| {
            *b == r.boot && *p == pid && (r.at - at).abs() <= limits::SAME_CRASH
        };
        if !all.iter().any(same) {
            all.push((&r.boot, pid, r.at));
        }
    }
    (!all.is_empty()).then_some(all.len())
}

/// How often it happened: failures as systemd counts them, otherwise records
/// that lie apart.
fn times(topic: &Topic, hits: &[&Record]) -> usize {
    if let Some(n) = matches!(topic, Topic::Crash(_))
        .then(|| crashes(hits))
        .flatten()
    {
        return n;
    }
    let count = |f: fn(&Note) -> bool| {
        (hits.iter())
            .filter(|r| r.note.as_ref().is_some_and(f))
            .count()
    };
    let failed = count(|n| matches!(n, Note::Failed(_) | Note::Crashed(_)))
        .max(count(|n| matches!(n, Note::NotStarted(_))));
    if failed > 0 {
        // Several units that miss the same one count once each time.
        if *topic != Topic::Dependent {
            return failed;
        }
    }
    let gaps = hits.windows(2).filter(|w| w[1].at - w[0].at > TOGETHER);
    gaps.count() + usize::from(!hits.is_empty())
}

fn goes_on(g: &Group, c: &Context) -> Option<Text> {
    let unit = c.units.get(&(g.subject.as_str(), g.user));
    match (&g.topic, unit) {
        (Topic::Unit, Some(u)) if u.active == "failed" => {
            return Some(text!(
                "Hizmet şu anda başarısız durumda; systemd'den az önce okundu.",
                "The service is in the failed state now; just read from systemd."
            ));
        }
        (Topic::Unit, Some(u)) if u.sub == "auto-restart" => {
            return Some(text!(
                "systemd hizmeti şu anda yeniden başlatmayı deniyor.",
                "systemd is trying to start the service again right now."
            ));
        }
        (
            Topic::Unit | Topic::Dependent | Topic::Temporary | Topic::Crash(_) | Topic::UncleanEnd,
            _,
        ) => return None,
        (Topic::Kernel(Kind::FilesystemError), _) if c.present.read_only.contains(&g.subject) => {
            return Some(text!(
                "Dosya sistemi şu anda salt okunur bağlı; az önce okundu.",
                "The file system is mounted read-only now; just read."
            ));
        }
        _ => {}
    }
    // What an earlier start wrote ended with it.
    let last = g.hits.last()?;
    let later = (c.faults.boots.last()).is_some_and(|b| b.id != last.boot);
    if later || c.ended.contains_key(last.boot.as_str()) {
        return None;
    }
    // One hang writes many records; the hangs themselves are counted.
    let own: Vec<&Fault> = of_group(g, c).filter(|f| texts::hung(f)).collect();
    let acts = own
        .iter()
        .filter_map(|f| f.gpu.as_ref())
        .flat_map(|x| &x.acts);
    let hangs: Vec<f64> = acts.filter(|a| a.deed.hangs()).map(|a| a.at).collect();
    let times = if hangs.is_empty() {
        g.hits.iter().map(|r| r.at).collect()
    } else {
        hangs
    };
    let recovered = own.last().is_some_and(|f| f.outcome == Outcome::Recovered);
    if limits::burst(&times, c.now) {
        return Some(if recovered {
            text!(
                "Art arda en az üç kez oldu, sonuncusu bir dakikadan yakın. Son kurtarma başarılı, ama dizinin bittiği henüz söylenemez.",
                "It happened at least three times in a row, the last time less than a minute ago. The last recovery worked, but it is too early to say that the run is over."
            )
        } else {
            text!(
                "Art arda en az üç kez oldu, sonuncusu bir dakikadan yakın.",
                "It happened at least three times in a row, the last time less than a minute ago."
            )
        });
    }
    // Recovered, and quiet since: no fault that goes on.
    (!recovered && limits::run(&times, c.now)).then(|| {
            text!(
                "Son 5 dakikada yine yazıldı ve son yarım saatte en az üç kaydı var.",
                "It was written again within the last 5 minutes, with at least three records in the last half hour."
            )
        })
}

/// See [`texts::unrecovered`]; what the log says ended by a crash is over.
fn unrecovered(g: &Group, c: &Context) -> bool {
    let boot = c.faults.boots.last().map(|b| b.id.as_str());
    texts::unrecovered(of_group(g, c), &c.faults.boots)
        && boot.is_some_and(|b| !c.ended.contains_key(b))
}

/// Of a device or driver: in how many of the starts that were read it came.
fn starts(g: &Group, c: &Context) -> Text {
    let own: HashSet<&str> = of_group(g, c).map(|f| f.boot.as_str()).collect();
    let (n, all) = (own.len(), c.faults.boots.len());
    if n < 2 {
        return Text::default();
    }
    text!(l =>
        format!(" Okunan {all} açılıştan {n} tanesinde görüldü."),
        format!(" It was seen in {n} of the {all} starts that were read."))
}

fn state(g: &Group, times: usize, c: &Context) -> (State, Text) {
    if let Some(why) = goes_on(g, c) {
        return (State::Ongoing, why);
    }
    let unit = (c.units.get(&(g.subject.as_str(), g.user))).filter(|_| g.topic == Topic::Unit);
    let now = match (&g.topic, unit) {
        (_, Some(u)) if u.active == "active" => {
            text!(" Hizmet şu anda çalışıyor.", " The service is running now.")
        }
        (_, Some(_)) => text!(
            " Hizmet şu anda çalışmıyor, ama başarısız durumda da değil.",
            " The service is not running now, but is not in the failed state either."
        ),
        (Topic::Kernel(Kind::UsbError) | Topic::Fault(Class::UsbSetup), _)
            if c.present.usb.contains(&g.subject) =>
        {
            text!(
                " Bu yuvada şu anda tanınmış bir aygıt var.",
                " A device is set up at this port now."
            )
        }
        (Topic::Kernel(Kind::UsbError) | Topic::Fault(Class::UsbSetup), _) => text!(
            " Bu yuvada şu anda tanınmış aygıt yok; takılı mı, bilinmiyor.",
            " No device is set up at this port now; whether one is plugged in is unknown."
        ),
        (Topic::Temporary, _) => text!(
            " Tek seferlik bir komuttu ve bitti.",
            " It was a one-time command and is over."
        ),
        _ if unrecovered(g, c) => text!(
            " Son kurtarma başarısız oldu ve bu açılışta sonradan düzeldiğini gösteren kayıt yok. Aygıtın şu anda çalışıp çalışmadığı ölçülmedi.",
            " The last recovery failed, and no record of this start shows that it worked later. Whether the device works now was not measured."
        ),
        _ => text!(
            " Şu anda sürdüğünü gösteren bir ölçüm yok.",
            " No measurement shows that it goes on now."
        ),
    };
    if times == 0 {
        let none = if c.log.kernel.is_some() {
            text!("Kayıtları okunamadı.", "Its records could not be read.")
        } else {
            text!(
                "Seçilen sürede kaydı yok; systemd başarısız olduğunu hâlâ gösteriyor.",
                "No record in this period; systemd still lists it as failed."
            )
        };
        let why = text!(l => format!("{}{}", none.get(l), now.get(l)), format!("{}{}", none.get(l), now.get(l)));
        return (State::Past, why);
    }
    if times > 1 {
        let starts = starts(g, c);
        let why = text!(l =>
            format!("Bu sürede {times} ayrı kez oldu.{}{}", starts.get(l), now.get(l)),
            format!("It happened {times} separate times in this period.{}{}", starts.get(l), now.get(l)));
        (State::Repeating, why)
    } else {
        let why = text!(l =>
            format!("Bu sürede bir kez oldu.{}", now.get(l)),
            format!("It happened once in this period.{}", now.get(l)));
        (State::Past, why)
    }
}

/// The events behind a group. A device keeps its group when its address
/// changes from one start to the next.
fn of_group<'a>(g: &'a Group, c: &Context<'a>) -> impl Iterator<Item = &'a Fault> {
    let class = match g.topic {
        Topic::Fault(class) => Some(class),
        Topic::UncleanEnd => Some(Class::UncleanEnd),
        _ => None,
    };
    let wanted = move |f: &&Fault| {
        Some(f.class) == class && (f.class == Class::UncleanEnd || f.subject() == g.subject)
    };
    c.faults.all.iter().filter(wanted)
}

fn incident(g: &Group, c: &Context) -> Incident {
    let own: Vec<Fault> = of_group(g, c).cloned().collect();
    // One count for every page; records far apart are a guess beside it.
    let hangs = own.iter().filter_map(|f| f.gpu.as_ref()).map(|x| x.events);
    let times = match hangs.sum() {
        0 => times(&g.topic, &g.hits),
        n => n,
    };
    let (state, basis) = state(g, times, c);
    let e = explain::explain(g, c);
    let lost = unrecovered(g, c);
    let (weight, gravity) = level::of(g, c, e.weight, &own, lost);
    let links = &c.faults.links;
    let chain = match own.iter().rev().find(|f| f.gpu.is_some()) {
        Some(f) => chain::of(f, texts::events(&own.iter().collect::<Vec<_>>()), links),
        None if matches!(g.topic, Topic::Crash(_)) => {
            let mine: Vec<&Link> = (links.iter())
                .filter(|k| {
                    (g.hits.iter()).any(|r| {
                        let pid = r.process.as_ref().map(|p| p.pid);
                        r.boot == k.boot && r.up == k.up && pid == Some(k.pid)
                    })
                })
                .collect();
            let mut all = desktop::tell(g, c).chain;
            all.extend(chain::of_program(&mine));
            all
        }
        None => vec![],
    };
    let hung = own.iter().rev().find(|f| f.class.graphics());
    let cards = match hung.and_then(|f| Some((f, f.hardware.as_ref()?))) {
        Some((f, h)) => (c.faults.boots.iter())
            .find(|b| b.id == f.boot)
            .map_or_else(Vec::new, |b| desktop::cards(b, &[h.address.as_str()])),
        None => desktop::cards_of(g, c),
    };
    let mut raw: Vec<&Record> = g.hits.iter().chain(&g.with).copied().collect();
    raw.sort_by(|a, b| b.at.total_cmp(&a.at));
    let source = |r: &Record| match r.program.as_str() {
        "" => r.text.clone(),
        p => format!("{p}: {}", r.text),
    };
    Incident {
        area: sort::area(&g.topic),
        state,
        weight,
        gravity,
        minor: e.minor
            && weight < level::SERIOUS
            && !(g.topic == Topic::Program && state == State::Ongoing),
        problem: e.problem,
        subject: e.subject,
        sign: match &g.topic {
            Topic::Crash(sign) => sign.clone(),
            _ => String::new(),
        },
        origin: e.origin,
        meaning: e.meaning,
        codes: codes::of(&g.hits),
        basis,
        first: g.hits.first().map(|r| r.at),
        last: g.hits.last().map(|r| r.at),
        times,
        records: g.hits.len() + g.with.len(),
        lines: g.hits.len() + g.with.len() + g.copies,
        hidden: g.hits.is_empty() && c.log.kernel.is_some(),
        proven: e.proven,
        likely: e.likely,
        causes: e.causes,
        remedies: remedy::ordered(e.remedies),
        harm: e.harm,
        said: e.said,
        open: e.open,
        together: vec![],
        chain,
        cards,
        unrecovered: lost,
        places: e.places,
        faults: own,
        raw: (raw.into_iter().take(RAW))
            .map(|r| (r.at, source(r)))
            .collect(),
    }
}

/// "25.12.2026 14:03:09" in local time.
pub fn moment(at: f64) -> String {
    local_time(at).map_or(String::new(), |(y, mo, d, h, m, s)| {
        format!("{d:02}.{mo:02}.{y} {h:02}:{m:02}:{s:02}")
    })
}

impl Incident {
    /// An event of a device that was grave by itself, however it ended, or a
    /// crash that took the session along.
    pub fn grave(&self) -> bool {
        let program = self.area == Area::Program && self.weight >= level::SERIOUS;
        program || self.area < Area::Service && self.faults.iter().any(|f| f.peak >= Level::Serious)
    }

    /// How often a card that hung did so; `None` for everything else.
    pub fn hangs(&self) -> Option<Text> {
        let own: Vec<&Fault> = self.faults.iter().filter(|f| texts::hung(f)).collect();
        (!own.is_empty()).then(|| texts::counted(&own))
    }

    /// How many lines the log has, where that is not the number of records.
    pub fn lines(&self, l: Lang) -> Option<String> {
        let copies = self.lines.saturating_sub(self.records);
        let all = self.lines;
        (copies > 0).then(|| match l {
            Lang::Tr => format!("günlükte {all} satır, {copies} kopya sayılmadı"),
            Lang::En => format!(
                "{all} lines in the log, {copies} {} not counted",
                if copies == 1 { "copy" } else { "copies" }
            ),
        })
    }

    /// Whom it struck is not where it came from.
    pub fn origin_label(&self, l: Lang) -> &'static str {
        match (self.faults.iter().any(texts::hung), l) {
            (true, Lang::Tr) => "Etkilenen program",
            (true, Lang::En) => "Affected program",
            (false, Lang::Tr) => "Kaynağı",
            (false, Lang::En) => "Origin",
        }
    }

    /// `(label, lines)` in reading order.
    pub fn parts(&self, l: Lang) -> Vec<(&'static str, Vec<String>)> {
        let t = |tr, en| if l == Lang::Tr { tr } else { en };
        let all = |v: &[Text]| v.iter().map(|x| x.get(l).to_string()).collect::<Vec<_>>();
        let none = if self.hidden {
            t("kayıtları okunamadı", "its records could not be read")
        } else {
            t("seçilen sürede kaydı yok", "no record in this period")
        }
        .to_string();
        let at = |v: Option<f64>| v.map_or(none.clone(), moment);
        let hangs: Vec<&Fault> = self.faults.iter().filter(|f| texts::hung(f)).collect();
        let count = match self.times {
            0 => none.clone(),
            n => {
                let events = match hangs.is_empty() {
                    true => texts::number(n, "kez", "time"),
                    false => texts::counted(&hangs),
                };
                let records = texts::number(self.records, "kayıt", "record");
                let lines = self.lines(l).map_or(String::new(), |x| format!("; {x}"));
                format!("{}, {}{lines}", events.get(l), records.get(l))
            }
        };
        let codes = self.codes.iter();
        // The newest event speaks for the group; all are in the reports.
        let newest = self.faults.last();
        let device = (newest.and_then(|f| f.hardware.as_ref()))
            .map(|h| texts::device(h).get(l).to_string())
            .into_iter()
            .collect();
        let ended = (newest.filter(|f| f.class != Class::UncleanEnd))
            .map(|f| {
                let (p, o) = (texts::pattern(f.pattern), texts::ended(f));
                let first = format!("{} · {}", p.get(l), o.get(l));
                let first = match texts::events(&hangs) {
                    // Once in its own start, but not in this group.
                    0 | 1 if f.pattern == Pattern::Once && self.faults.len() > 1 => {
                        o.get(l).to_string()
                    }
                    0 | 1 => first,
                    _ => format!("{}: {first}", t("Son olay", "The last event")),
                };
                let tried = texts::resets(&hangs).map(|r| r.get(l).to_string());
                std::iter::once(first).chain(tried).collect()
            })
            .unwrap_or_default();
        let ids = (self.faults.iter().rev().take(MOST_TOGETHER))
            .map(|f| f.id.clone())
            .collect();
        let level = match self.weight {
            level::NOTE => Severity::Note,
            level::WARNING => Severity::Warning,
            _ => Severity::Serious,
        };
        let level = std::iter::once(level.text(l).to_string())
            .chain(all(&self.gravity))
            .collect();
        let [proven, likely, guessed] = CLAIMS.map(|c| c.text(l));
        let origin = self.origin.iter().map(|o| o.get(l).to_string());
        [
            (
                t("Anlamı", "Meaning"),
                vec![self.meaning.get(l).to_string()],
            ),
            (
                t("Kodlar", "Codes"),
                codes.map(|(c, m)| format!("{c}: {}", m.get(l))).collect(),
            ),
            (
                t("İlgili", "About"),
                (!self.subject.is_empty())
                    .then(|| self.subject.clone())
                    .into_iter()
                    .collect(),
            ),
            (self.origin_label(l), origin.collect()),
            (t("Donanım", "Hardware"), device),
            (t("Ekran kartları", "Graphics cards"), all(&self.cards)),
            (t("Önem ve gerekçesi", "Level and why"), level),
            (t("Zarar ölçütleri", "Signs of harm"), all(&self.harm)),
            (
                match newest.is_some_and(texts::recovering) {
                    true => t("Kurtarma", "Recovery"),
                    false => t("Sonuç", "Outcome"),
                },
                ended,
            ),
            (t("Olay zinciri", "Chain of events"), all(&self.chain)),
            (t("Olay kimliği", "Event id"), ids),
            (
                t("Durum", "State"),
                vec![format!("{}. {}", self.state.text(l), self.basis.get(l))],
            ),
            (t("İlk", "First"), vec![at(self.first)]),
            (t("Son", "Last"), vec![at(self.last)]),
            (t("Tekrar", "Times"), vec![count]),
            (
                t("Kendi kaydı", "Its record"),
                self.said.iter().map(|s| s.get(l).to_string()).collect(),
            ),
            (t("Aynı anda", "Same time"), all(&self.together)),
            (proven, all(&self.proven)),
            (likely, all(&self.likely)),
            (guessed, all(&self.causes)),
            (
                t("Öneri", "What to do"),
                all(&remedy::texts(&self.remedies)),
            ),
            (t("Bilinmeyen", "Unknown"), all(&self.open)),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect()
    }
}

#[cfg(test)]
#[path = "incidents_tests.rs"]
mod tests;
