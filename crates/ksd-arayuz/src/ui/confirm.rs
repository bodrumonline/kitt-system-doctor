//! Every change to the system passes through here: what will happen is shown
//! first, and only the user's click runs it.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ksd_cozum_linux::{Entry, Run};
use ksd_eylem::counter::{self, Failure};
use ksd_eylem::process::{Signal, signal, still_running};
use ksd_eylem::service::{self, Action, Request};
use ksd_eylem::speed::{self, Plan};
use ksd_olcum::processes::{ProcId, ProcInfo};
use ksd_olcum::service_detail::{self, Detail};
use ksd_olcum::services::ServiceScope;
use ksd_olcum::startup::StartupEntry;
use slint::{ModelRc, VecModel};

use crate::lang::{self, t};
use crate::ui::repair::{self, Order};
use crate::ui::task::Task;
use crate::ui::widgets::format_bytes;
use crate::{EffectRow, MainWindow};

/// Seconds the optional counter runs.
pub const COUNT_SECS: u32 = 10;

#[derive(Clone)]
pub enum Job {
    Unit(Request),
    Signal {
        name: String,
        targets: Vec<ProcId>,
        what: Signal,
    },
    Startup(Box<StartupEntry>, bool),
    CountUdp,
    SpeedTest(Plan),
    Repair(Order),
    PutBack {
        entry: Box<Entry>,
        steps: Vec<String>,
        commands: Vec<String>,
    },
}

/// level: 0 information, 1 caution, 2 danger, which needs an extra tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub level: i32,
    pub text: String,
}

fn effect(level: i32, text: impl Into<String>) -> Effect {
    Effect {
        level,
        text: text.into(),
    }
}

/// What will happen, and whether systemd allows it at all.
struct Outlook {
    effects: Vec<Effect>,
    allowed: bool,
}

struct Asked {
    job: Job,
    outlook: Option<Outlook>,
    reading: Option<Task<Outlook>>,
    agreed: bool,
}

pub enum Done {
    /// Something in the lists may have changed.
    Changed,
    /// The request to end was delivered, but these processes still run.
    StillRunning(Vec<ProcId>),
    Counted(HashMap<u32, (u64, u64)>),
    Speed(Box<speed::Outcome>),
    Repaired(Box<Run>),
    /// And what could not be put back.
    PutBack(Box<Entry>, Vec<String>),
}

type Outcome = Result<Done, String>;

/// How long a process may take to end before the window says it still runs.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct State {
    asked: Option<Asked>,
    running: Option<(Job, Task<Outcome>)>,
    cancel: Arc<AtomicBool>,
    notice: Option<(bool, String)>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if self.running.is_some() {
            // Long enough for the counter's thread to withdraw the question.
            std::thread::sleep(Duration::from_millis(120));
        }
    }
}

impl State {
    pub fn ask_unit(&mut self, request: Request) {
        let r = request.clone();
        let reading = Task::run(move || {
            let Ok(d) = service_detail::read(&r.name, &r.scope) else {
                return Outlook {
                    effects: vec![effect(
                        1,
                        t(
                            "Etkileri okunamadı: systemd yanıt vermedi.",
                            "The effects could not be read: systemd did not answer.",
                        ),
                    )],
                    allowed: false,
                };
            };
            let near: Vec<String> = d.needed_by.iter().chain(&d.triggered_by).cloned().collect();
            let active = service_detail::active(&near, &r.scope);
            unit_outlook(&r, &d, &active)
        });
        self.asked = Some(Asked {
            job: Job::Unit(request),
            outlook: None,
            reading: Some(reading),
            agreed: false,
        });
    }

    pub fn ask_signal(&mut self, targets: Vec<ProcId>, what: Signal, procs: &[ProcInfo]) {
        let Some(first) = targets
            .iter()
            .find_map(|id| procs.iter().find(|p| p.id() == *id))
        else {
            return;
        };
        let name = first.name.clone();
        let effects = signal_effects(&targets, what, procs, |pid| {
            let (unit, user) = ksd_olcum::lineage::unit_of(pid)?;
            unit.ends_with(".service").then_some((unit, user))
        });
        self.ask_ready(
            Job::Signal {
                name,
                targets,
                what,
            },
            effects,
        );
    }

    pub fn ask_startup(&mut self, entry: StartupEntry, enabled: bool) {
        let effects = vec![
            effect(
                0,
                if enabled {
                    t(
                        "Sonraki oturum açılışında kendiliğinden başlar.",
                        "It starts by itself at the next login.",
                    )
                } else {
                    t(
                        "Sonraki oturum açılışında kendiliğinden başlamaz; elle açılabilir.",
                        "It no longer starts by itself at the next login; you can still open it.",
                    )
                },
            ),
            effect(
                0,
                t(
                    "Şu an çalışan uygulama etkilenmez.",
                    "An application that is running now is not affected.",
                ),
            ),
        ];
        self.ask_ready(Job::Startup(Box::new(entry), enabled), effects);
    }

    pub fn ask_count(&mut self) {
        let effects = vec![
            effect(
                0,
                format!(
                    "{} {COUNT_SECS} {}",
                    t("Çekirdeğe", "A counter is attached to the kernel for"),
                    t(
                        "saniyeliğine bir sayaç takılır; UDP baytlarını süreç bazında sayar, içeriğini okumaz.",
                        "seconds; it counts UDP bytes per process and does not read their content."
                    )
                ),
            ),
            effect(
                1,
                t(
                    "Yönetici parolasını masaüstü sorar. Yalnız aşağıdaki komut yönetici olarak çalışır; bu pencere hiçbir zaman yönetici olmaz.",
                    "The desktop asks for the administrator's password. Only the command below runs as administrator; this window never does.",
                ),
            ),
            effect(
                0,
                t(
                    "Süre dolunca ya da pencere kapanınca kendiliğinden biter; geriye hizmet ya da ayar kalmaz.",
                    "It ends by itself when the time is up or this window closes; no service or setting stays behind.",
                ),
            ),
        ];
        self.ask_ready(Job::CountUdp, effects);
    }

    pub fn ask_speed(&mut self, plan: Plan) {
        let effects = speed_effects(&plan);
        let allowed = plan.is_valid();
        self.ask_ready(Job::SpeedTest(plan), effects);
        if let Some(o) = self.asked.as_mut().and_then(|a| a.outlook.as_mut()) {
            o.allowed = allowed;
        }
    }

    pub fn ask_repair(&mut self, order: Order, effects: Vec<Effect>) {
        self.ask_ready(Job::Repair(order), effects);
    }

    pub fn ask_put_back(&mut self, entry: Entry, steps: Vec<String>) {
        let (effects, commands) = repair::undo_effects(&entry, &steps);
        let job = Job::PutBack {
            entry: Box::new(entry),
            steps,
            commands,
        };
        self.ask_ready(job, effects);
    }

    pub fn repairs(&self) -> bool {
        matches!(self.running, Some((Job::Repair(_), _)))
    }

    /// Withdraws a password question; what already runs is waited for, and no
    /// further step begins.
    pub fn stop_repair(&mut self) {
        if self.repairs() {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn tests_speed(&self) -> bool {
        matches!(self.running, Some((Job::SpeedTest(_), _)))
    }

    /// Ends the running speed test; its commands stop at once.
    pub fn cancel_speed(&mut self) {
        if self.tests_speed() {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn ask_ready(&mut self, job: Job, effects: Vec<Effect>) {
        let outlook = Some(Outlook {
            effects,
            allowed: true,
        });
        self.asked = Some(Asked {
            job,
            outlook,
            reading: None,
            agreed: false,
        });
    }

    pub fn toggle_agreed(&mut self) {
        if let Some(a) = &mut self.asked {
            a.agreed = !a.agreed;
        }
    }

    pub fn asking(&self) -> bool {
        self.asked.is_some()
    }

    pub fn dismiss(&mut self) {
        self.asked = None;
    }

    pub fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub fn note(&mut self, ok: bool, text: String) {
        self.notice = Some((ok, text));
    }

    pub fn confirm(&mut self) {
        if self.running.is_some() || !self.asked.as_ref().is_some_and(Asked::ready) {
            return;
        }
        let Some(a) = self.asked.take() else { return };
        // An earlier job may have been cancelled.
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        self.notice = None;
        let job = a.job.clone();
        self.running = Some((job, Task::run(move || run(&a.job, &cancel))));
    }

    /// Whether something changed that is shown, and what was done.
    pub fn poll(&mut self) -> (bool, Option<Done>) {
        let mut changed = false;
        if let Some(a) = &mut self.asked
            && let Some(o) = Task::take(&mut a.reading)
        {
            a.outlook = Some(o);
            changed = true;
        }
        let Some((job, task)) = self.running.take() else {
            return (changed, None);
        };
        let mut slot = Some(task);
        let result = Task::take(&mut slot);
        if let Some(task) = slot {
            self.running = Some((job, task));
            return (changed, None);
        }
        let title = title(&job);
        match result {
            Some(Ok(done)) => {
                self.notice = Some(match &done {
                    Done::StillRunning(ids) => (false, format!("{title} · {}", waiting(ids))),
                    Done::Repaired(_) => (
                        true,
                        format!(
                            "{title} · {}",
                            t(
                                "bitti; sonuç Çözüm Merkezi'nde",
                                "finished; the result is in the Repair Center"
                            )
                        ),
                    ),
                    Done::PutBack(_, failed) if !failed.is_empty() => (
                        false,
                        format!(
                            "{title} · {}: {}",
                            t("geri alınamayan", "not undone"),
                            failed.join("; ")
                        ),
                    ),
                    _ => (true, format!("{title} · {}", t("yapıldı", "done"))),
                });
                (true, Some(done))
            }
            Some(Err(e)) => {
                self.notice = Some((
                    false,
                    format!("{title} · {}: {e}", t("yapılamadı", "failed")),
                ));
                (true, None)
            }
            None => (true, None),
        }
    }
}

impl Asked {
    fn dangerous(&self) -> bool {
        self.outlook
            .as_ref()
            .is_some_and(|o| o.effects.iter().any(|e| e.level == 2))
    }

    fn ready(&self) -> bool {
        self.outlook.as_ref().is_some_and(|o| o.allowed) && (self.agreed || !self.dangerous())
    }
}

fn waiting(ids: &[ProcId]) -> String {
    let pids: Vec<String> = ids.iter().map(|id| id.pid.to_string()).collect();
    format!(
        "{} (PID {})",
        t(
            "istek iletildi, süreç hâlâ çalışıyor",
            "request delivered, the process still runs"
        ),
        pids.join(", ")
    )
}

fn run(job: &Job, cancel: &AtomicBool) -> Outcome {
    match job {
        Job::Unit(r) => r.run().map(|()| Done::Changed),
        Job::Signal { targets, what, .. } => {
            let failed: Vec<String> = targets
                .iter()
                .filter_map(|id| {
                    signal(*id, *what)
                        .err()
                        .map(|e| format!("PID {}: {e}", id.pid))
                })
                .collect();
            if !failed.is_empty() {
                return Err(failed.join("; "));
            }
            if !matches!(what, Signal::Terminate | Signal::Kill) {
                return Ok(Done::Changed);
            }
            let left = still_running(targets, PATIENCE).map_err(|e| e.to_string())?;
            Ok(if left.is_empty() {
                Done::Changed
            } else {
                Done::StillRunning(left)
            })
        }
        Job::Startup(entry, on) => {
            ksd_eylem::startup::set_enabled(entry, *on).map(|()| Done::Changed)
        }
        Job::Repair(order) => {
            (order.run(cancel).map(|r| Done::Repaired(Box::new(r)))).ok_or_else(|| {
                t(
                    "plan yeniden denetlenmeli",
                    "the plan has to be checked again",
                )
                .into()
            })
        }
        Job::PutBack { entry, steps, .. } => Ok(repair::put_back((**entry).clone(), steps, cancel)),
        Job::CountUdp => counter::count(COUNT_SECS, cancel)
            .map(Done::Counted)
            .map_err(|e| match e {
                Failure::Declined => t(
                    "yönetici izni verilmedi",
                    "administrator permission was not given",
                )
                .into(),
                Failure::Late | Failure::Cancelled => t("vazgeçildi", "cancelled").into(),
                Failure::Missing => t(
                    "pkexec ya da bpftrace kurulu değil",
                    "pkexec or bpftrace is not installed",
                )
                .into(),
                Failure::Other(s) => s,
            }),
        Job::SpeedTest(plan) => speed::run(plan, cancel)
            .map(|o| Done::Speed(Box::new(o)))
            .map_err(|e| {
                match e {
                    speed::Failure::Cancelled => t("vazgeçildi", "cancelled"),
                    speed::Failure::Missing => t("curl kurulu değil", "curl is not installed"),
                    speed::Failure::NoAnswer => {
                        t("sunucudan veri gelmedi", "no data came from the server")
                    }
                }
                .into()
            }),
    }
}

pub fn title(job: &Job) -> String {
    match job {
        Job::Unit(r) => {
            let what = match r.action {
                Action::Start => t("Başlat", "Start"),
                Action::Stop => t("Durdur", "Stop"),
                Action::Restart => t("Yeniden başlat", "Restart"),
                Action::Enable => t("Otomatik başlatmayı aç", "Turn on automatic start"),
                Action::Disable => t("Otomatik başlatmayı kapat", "Turn off automatic start"),
                Action::Limit { .. } => t("Kaynak sınırı koy", "Limit resources"),
                Action::Unlimit => t("Kaynak sınırını kaldır", "Remove the limit"),
            };
            format!("{what}: {}", r.name)
        }
        Job::Signal {
            name,
            targets,
            what,
        } => {
            let act = match what {
                Signal::Terminate => t("Görevi bitir", "End task"),
                Signal::Kill => t("Zorla kapat", "Force kill"),
                Signal::Suspend => t("Askıya al", "Suspend"),
                Signal::Resume => t("Sürdür", "Resume"),
            };
            match targets[..] {
                [id] => format!("{act}: {name} (PID {})", id.pid),
                _ => format!(
                    "{act}: {name} ({} {})",
                    targets.len(),
                    t("süreç", "processes")
                ),
            }
        }
        Job::Startup(e, on) => {
            let act = if *on {
                t("Otomatik başlatmayı aç", "Turn on automatic start")
            } else {
                t("Otomatik başlatmayı kapat", "Turn off automatic start")
            };
            format!("{act}: {}", crate::ui::startup::entry_name(e))
        }
        Job::CountUdp => t(
            "UDP/QUIC trafiğini süreç bazında say",
            "Count UDP/QUIC traffic per process",
        )
        .into(),
        Job::SpeedTest(_) => t("Hız testi", "Speed test").into(),
        Job::Repair(order) => order.title().into(),
        Job::PutBack { entry, steps, .. } => repair::undo_title(entry, steps),
    }
}

fn command(job: &Job) -> String {
    match job {
        Job::Unit(r) => r.command_line(),
        Job::CountUdp => counter::command_line(COUNT_SECS),
        Job::SpeedTest(plan) => plan.command_line(),
        Job::Repair(order) => order.command(),
        Job::PutBack { commands, .. } => commands.join("\n"),
        _ => String::new(),
    }
}

/// In the units of the choice on the page and of data allowances.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes / 1_000_000)
}

fn speed_effects(plan: &Plan) -> Vec<Effect> {
    if !plan.is_valid() {
        return vec![effect(
            1,
            t(
                "Ayar dosyasındaki sunucu adresi (speed_server) geçerli değil.",
                "The server address in the configuration file (speed_server) is not valid.",
            ),
        )];
    }
    vec![
        effect(
            1,
            format!(
                "{} {}: {} {}, {} {}.",
                t(
                    "Bağlantınızın veri kotasından en çok",
                    "Uses at most this much data:"
                ),
                megabytes(plan.bytes),
                t("indirme", "download"),
                megabytes(plan.down()),
                t("yükleme", "upload"),
                megabytes(plan.up()),
            ),
        ),
        effect(
            1,
            format!(
                "{} {}. {}",
                t("Bağlanılan sunucu:", "Server:"),
                plan.host(),
                t(
                    "Bu sunucu IP adresinizi görür; başka bilgi gönderilmez.",
                    "It sees your IP address; nothing else is sent.",
                )
            ),
        ),
        effect(
            1,
            t(
                "Hat en çok 20 saniye bilerek doldurulur; o sırada görüşme, oyun ve indirmeler yavaşlar.",
                "The line is filled on purpose for up to 20 seconds; calls, games and downloads slow down meanwhile.",
            ),
        ),
        effect(
            0,
            t(
                "Yönlendiriciye ve sunucuya yanıt süresi için küçük paketler gönderilir. Test hiçbir zaman kendiliğinden başlamaz.",
                "Small packets to the router and the server measure the answer time. The test never starts by itself.",
            ),
        ),
    ]
}

/// Pure, so that every explanation can be tested without touching a unit.
/// `active` are those neighbours that run now.
fn unit_outlook(r: &Request, d: &Detail, active: &[String]) -> Outlook {
    let running = |names: &[String]| -> String {
        names
            .iter()
            .filter(|n| active.contains(n))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = Vec::new();
    let mut allowed = true;
    let refused = effect(
        1,
        t(
            "systemd bu birim için bu işleme izin vermiyor.",
            "systemd does not allow this for the unit.",
        ),
    );
    match r.action {
        Action::Start => {
            out.push(effect(0, t("Birim şimdi başlar ve kaynak kullanır; gerek duyduğu birimler de başlatılır.", "The unit starts now and uses resources; units it needs are started too.")));
            allowed = d.may_start;
        }
        Action::Stop | Action::Restart => {
            let stop = r.action == Action::Stop;
            out.push(effect(1, if stop {
                t("Birim şimdi durur; o an yaptığı iş yarım kalır ve bağlantıları kapanır.", "The unit stops now; work in progress is cut short and its connections close.")
            } else {
                t("Birim durdurulup yeniden başlatılır; o an yaptığı iş yarım kalır ve bağlantıları kopar.", "The unit is stopped and started again; work in progress is cut short and its connections drop.")
            }));
            let also = running(&d.needed_by);
            if !also.is_empty() {
                out.push(effect(1, format!("{} {also}", if stop { t("Ona gerek duyan şu birimler de durur:", "These units need it and stop too:") } else { t("Şu birimler de yeniden başlar:", "These units restart too:") })));
            }
            let back = running(&d.triggered_by);
            if stop && !back.is_empty() {
                out.push(effect(1, format!("{} {back}", t("Şunlar onu yeniden başlatabilir:", "These can start it again:"))));
            }
            if stop {
                out.push(effect(0, t("Otomatik başlatma ayarı değişmez.", "Whether it starts by itself does not change.")));
            }
            if service::critical(&r.name) {
                out.push(effect(2, t("Masaüstü, oturum ya da ağ bu birime dayanıyor: oturumunuz kapanabilir, kaydedilmemiş işler kaybolabilir.", "The desktop, the session or the network depends on this unit: your session may end and unsaved work may be lost.")));
            }
            allowed = d.may_stop && (stop || d.may_start);
        }
        Action::Enable => {
            out.push(effect(0, t("Bundan sonra kendiliğinden başlar.", "From now on it starts by itself.")));
            out.push(effect(0, t("Şu an başlatılmaz.", "It is not started now.")));
        }
        Action::Disable => {
            out.push(effect(0, t("Bundan sonra kendiliğinden başlamaz. Şu an çalışıyorsa çalışmayı sürdürür.", "It no longer starts by itself. If it runs now, it keeps running.")));
            let others = d.triggered_by.join(", ");
            if !others.is_empty() {
                out.push(effect(1, format!("{} {others}", t("Şunlar onu yine de başlatabilir:", "These can still start it:"))));
            }
            if service::critical(&r.name) {
                out.push(effect(2, t("Sistemin temel bir parçası: sonraki açılışta masaüstü ya da ağ gelmeyebilir.", "This is a basic part of the system: after the next boot the desktop or the network may be missing.")));
            }
        }
        Action::Limit { cpu_pct, memory_high } => {
            if let Some(p) = cpu_pct {
                out.push(effect(1, format!("{} {}", t("İşlemci en çok tek çekirdeğin şu kadarını kullanır; işi uzar:", "It may use at most this much of one core and takes longer:"), lang::pct(p.into(), 0))));
            }
            if let Some(m) = memory_high {
                out.push(effect(1, format!("{} {}. {}", t("Bellek sınırı", "Memory limit"), format_bytes(m), t("Sınıra gelince kapatılmaz; yavaşlatılır ve verisi takasa taşınabilir.", "At the limit it is not ended but slowed down, and its data may move to swap."))));
            }
            out.push(effect(0, t("Bilgisayar yeniden başlayınca sınır kalkar.", "The limit is gone after the next restart of the computer.")));
        }
        Action::Unlimit => out.push(effect(0, t("İşlemci ve bellek sınırı bu açılış boyunca kalkar; hizmetin kendi dosyasındaki sınır da bu süre için geçersiz olur.", "The processor and memory limits are lifted until the next boot, including those from the unit's own file."))),
    }
    if !allowed {
        out.insert(0, refused);
    }
    if r.scope == ServiceScope::System {
        out.push(effect(
            0,
            t(
                "Sistem birimi: masaüstü yönetici parolasını sorar.",
                "A unit of the system: the desktop asks for the administrator's password.",
            ),
        ));
    }
    Outlook {
        effects: out,
        allowed,
    }
}

fn signal_effects(
    targets: &[ProcId],
    what: Signal,
    procs: &[ProcInfo],
    unit: impl Fn(u32) -> Option<(String, bool)>,
) -> Vec<Effect> {
    let mut out = vec![match what {
        Signal::Terminate => effect(
            0,
            t(
                "Süreçten kendini kapatması istenir; kaydedilmemiş iş kaybolabilir.",
                "The process is asked to close; unsaved work may be lost.",
            ),
        ),
        Signal::Kill => effect(
            1,
            t(
                "Süreç o anda sonlandırılır; hiçbir şeyi kaydedemez.",
                "The process is ended at once and cannot save anything.",
            ),
        ),
        Signal::Suspend => effect(
            1,
            t(
                "Süreç siz sürdürene kadar donar; penceresi yanıt vermez, bağlantıları kopabilir. Belleği boşalmaz.",
                "The process is frozen until you resume it; its window does not respond and connections may drop. Its memory is not freed.",
            ),
        ),
        Signal::Resume => effect(
            0,
            t(
                "Süreç kaldığı yerden sürer.",
                "The process continues where it stopped.",
            ),
        ),
    }];
    let pids: Vec<u32> = targets.iter().map(|id| id.pid).collect();
    let children: Vec<String> = procs
        .iter()
        .filter(|p| p.parent.is_some_and(|q| pids.contains(&q)) && !pids.contains(&p.pid))
        .map(|p| format!("{} ({})", p.name, p.pid))
        .collect();
    if !children.is_empty() && matches!(what, Signal::Terminate | Signal::Kill) {
        let more = if children.len() > 6 { " …" } else { "" };
        let shown: Vec<_> = children.into_iter().take(6).collect();
        out.push(effect(
            1,
            format!(
                "{} {}{more}",
                t(
                    "Başlattığı süreçler açık kalabilir:",
                    "Processes it started may stay open:"
                ),
                shown.join(", ")
            ),
        ));
    }
    let mut units: Vec<(String, bool)> = pids.iter().filter_map(|p| unit(*p)).collect();
    units.sort();
    units.dedup();
    for (name, _) in units {
        if service::critical(&name) {
            out.push(effect(2, format!("{name}: {}", t("masaüstü, oturum ya da ağ buna dayanıyor; oturumunuz kapanabilir.", "the desktop, the session or the network depends on it; your session may end."))));
        } else {
            out.push(effect(1, format!("{name}: {}", t("bu hizmete ait; systemd onu yeniden başlatabilir. Kalıcı olması için hizmeti durdurun.", "it belongs to this service, and systemd may start it again. To make it last, stop the service."))));
        }
    }
    out
}

pub fn apply(window: &MainWindow, state: &State) {
    match &state.asked {
        Some(a) => {
            window.set_ask_title(title(&a.job).into());
            window.set_ask_command(command(&a.job).into());
            let rows: Vec<EffectRow> = match &a.outlook {
                Some(o) => o
                    .effects
                    .iter()
                    .map(|e| EffectRow {
                        level: e.level,
                        text: e.text.as_str().into(),
                    })
                    .collect(),
                None => vec![EffectRow {
                    level: 0,
                    text: t("Etkileri okunuyor…", "Reading the effects…").into(),
                }],
            };
            window.set_ask_effects(ModelRc::new(VecModel::from(rows)));
            window.set_ask_dangerous(a.dangerous());
            window.set_ask_agreed(a.agreed);
            window.set_ask_ready(a.ready() && state.running.is_none());
        }
        None => window.set_ask_effects(ModelRc::default()),
    }
    window.set_ask_open(state.asked.is_some());
    let (ok, text) = match (&state.running, &state.notice) {
        (Some((job, _)), _) => (
            true,
            format!("{} · {}", title(job), t("sürüyor…", "in progress…")),
        ),
        (None, Some((ok, text))) => (*ok, text.clone()),
        _ => (true, String::new()),
    };
    window.set_notice(text.into());
    window.set_notice_ok(ok);
}

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;
