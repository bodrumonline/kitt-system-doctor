//! Links, traffic and connections.

use ksd_olcum::latency::Latency;
use ksd_olcum::links::Kind;
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::udp::Rates;
use ksd_teshis::text::{ms, num};

use super::{Area, Build};
use crate::doc::{Block, Cell, Fact, Section, Table, Unit};
use crate::words::{bytes, cell, percent, rate, unmeasured};

impl Build<'_> {
    pub(super) fn network(&self) -> Section {
        let mut blocks = vec![self.links()];
        blocks.extend(self.wifi());
        blocks.push(self.traffic());
        blocks.extend(self.consumers());
        blocks.extend(self.answers());
        blocks.push(self.connections());
        Section {
            id: "network",
            title: Area::Network.text(self.l).into(),
            intro: vec![],
            blocks,
        }
    }

    fn links(&self) -> Block {
        let l = self.l;
        let count = |v: u64| Cell::Number(v as f64, v.to_string());
        let mut links: Vec<_> = self.raw.links.iter().collect();
        links.sort_by_key(|x| (!x.connected, x.kind == Kind::Virtual));
        let rows = (links.iter())
            .map(|x| {
                let c = &x.counters;
                let kind = match x.kind {
                    Kind::Wifi => "Wi-Fi",
                    Kind::Ethernet => "Ethernet",
                    Kind::Mobile => self.t("mobil", "mobile"),
                    Kind::Tunnel => self.t("tünel (VPN)", "tunnel (VPN)"),
                    Kind::Virtual => self.t("sanal", "virtual"),
                };
                let addresses: Vec<String> = x.addresses.iter().map(|a| a.to_string()).collect();
                vec![
                    Cell::plain(&x.name),
                    Cell::plain(kind),
                    Cell::plain(if x.connected {
                        self.t("bağlı", "connected")
                    } else {
                        self.t("bağlı değil", "not connected")
                    }),
                    match x.speed_mbps {
                        Some(v) => Cell::Number(f64::from(v), format!("{v} Mbit/s")),
                        None => Cell::Missing(self.t("bildirilmiyor", "not reported").into()),
                    },
                    Cell::Number(c.rx_bytes as f64, bytes(l, c.rx_bytes as f64)),
                    Cell::Number(c.tx_bytes as f64, bytes(l, c.tx_bytes as f64)),
                    count(c.rx_errors + c.tx_errors),
                    count(c.rx_dropped + c.tx_dropped),
                    Cell::plain(&addresses.join(", ")),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "links",
            title: self.t("Ağ arayüzleri", "Network interfaces").into(),
            note: self
                .t(
                    "Toplamlar, hatalar ve atılan paketler arayüz kurulduğundan beri sayılır; ne zaman olduklarını göstermez.",
                    "Totals, errors and dropped packets are counted since the interface was set up; they do not tell when it happened.",
                )
                .into(),
            short: 12,
            columns: vec![
                self.column("interface", "Arayüz", "Interface"),
                self.column("type", "Tür", "Type"),
                self.column("state", "Durum", "State"),
                self.number("speed_mbit_per_second", "Hız", "Speed"),
                self.number("received_bytes", "Alınan", "Received"),
                self.number("sent_bytes", "Gönderilen", "Sent"),
                self.number("errors", "Hata", "Errors"),
                self.number("dropped", "Atılan", "Dropped"),
                crate::doc::Column {
                    below: true,
                    ..self.column("addresses", "Adresler", "Addresses")
                },
            ],
            rows,
        })
    }

    fn wifi(&self) -> Vec<Block> {
        let l = self.l;
        (self.raw.system.nets.iter())
            .filter_map(|n| Some((n, n.wifi.as_ref()?)))
            .map(|(n, w)| Block::Facts {
                id: "wifi",
                title: format!("Wi-Fi {}", n.name),
                facts: vec![
                    self.fact(
                        "signal",
                        "Sinyal",
                        "Signal",
                        cell(l, &w.signal_dbm, |l, v| format!("{} dBm", num(l, v, 0))),
                    ),
                    self.fact(
                        "frequency",
                        "Frekans",
                        "Frequency",
                        cell(l, &w.frequency_mhz, |_, v| format!("{v:.0} MHz")),
                    ),
                    self.fact(
                        "receive_rate",
                        "Anlaşılan alma hızı",
                        "Agreed receive rate",
                        cell(l, &w.rx_link_mbps, |l, v| {
                            format!("{} Mbit/s", num(l, v, 0))
                        }),
                    ),
                    self.fact(
                        "send_rate",
                        "Anlaşılan gönderme hızı",
                        "Agreed send rate",
                        cell(l, &w.tx_link_mbps, |l, v| {
                            format!("{} Mbit/s", num(l, v, 0))
                        }),
                    ),
                ],
            })
            .collect()
    }

    fn rates(&self, key: &str, tr: &'static str, en: &'static str, r: Rates) -> [Fact; 2] {
        let value = |v: f64| Cell::Number(v, rate(self.l, v));
        let named = |way: &str, word: &str, v| Fact {
            key: format!("{key}_{way}"),
            label: format!("{} · {word}", self.t(tr, en)),
            value: value(v),
        };
        [
            named("received", self.t("alınan", "received"), r.rx_bps),
            named("sent", self.t("gönderilen", "sent"), r.tx_bps),
        ]
    }

    fn traffic(&self) -> Block {
        let title = self
            .t("Trafiğin dağılımı", "What the traffic consists of")
            .to_string();
        let Some(split) = self.raw.split else {
            let why = self.raw.network.status.why().unwrap_or(Why::NoBaseline);
            return Block::Lines {
                id: "traffic",
                title,
                lines: vec![format!(
                    "{}: {}",
                    self.t("Ölçülemedi", "Not measured"),
                    why.text(self.l)
                )],
            };
        };
        let facts = [
            self.rates("tcp", "TCP (ölçüldü)", "TCP (measured)", split.tcp),
            self.rates("udp", "UDP/QUIC (tahmin)", "UDP/QUIC (estimate)", split.udp),
            self.rates("unexplained", "Açıklanamayan", "Not explained", split.other),
        ];
        Block::Facts {
            id: "traffic",
            title,
            facts: facts.into_iter().flatten().collect(),
        }
    }

    fn consumers(&self) -> Option<Block> {
        let l = self.l;
        let users = &self.raw.report.as_ref()?.consumers;
        if users.is_empty() {
            return None;
        }
        let rows = (users.iter())
            .map(|c| {
                vec![
                    Cell::plain(c.who.get(l)),
                    Cell::Number(c.rx_bps, rate(l, c.rx_bps)),
                    Cell::Number(c.tx_bps, rate(l, c.tx_bps)),
                    Cell::plain(if c.partial {
                        self.t(
                            "ayrıca sayılamayan UDP trafiği var",
                            "also has UDP traffic that cannot be counted",
                        )
                    } else {
                        ""
                    }),
                ]
            })
            .collect();
        Some(Block::Table(Table {
            id: "consumers",
            title: self.t("Ağı kullananlar", "Who uses the network").into(),
            note: self
                .t(
                    "Teşhis sırasında ölçülen TCP trafiği.",
                    "TCP traffic measured during the diagnosis.",
                )
                .into(),
            short: 15,
            columns: vec![
                self.column("who", "Süreç ya da hizmet", "Process or service"),
                self.number("received_bytes_per_second", "Alınan", "Received"),
                self.number("sent_bytes_per_second", "Gönderilen", "Sent"),
                self.column("note", "Not", "Note"),
            ],
            rows,
        }))
    }

    fn delay(&self, r: &Result<Latency, Why>) -> Cell {
        let l = self.l;
        match r {
            Ok(a) if a.received == 0 => Cell::Text(self.t("yanıt gelmedi", "no answer").into()),
            Ok(a) => {
                let lost = f64::from(a.sent.saturating_sub(a.received)) / f64::from(a.sent.max(1));
                Cell::Number(
                    a.median_ms,
                    format!(
                        "{} ({} {}, {} {})",
                        ms(l, a.median_ms),
                        self.t("değişkenlik", "jitter"),
                        ms(l, a.jitter_ms),
                        self.t("kayıp", "loss"),
                        percent(l, lost * 100.0)
                    ),
                )
            }
            Err(w) => unmeasured(l, *w),
        }
    }

    fn answers(&self) -> Option<Block> {
        let a = &self.raw.answers;
        let mut facts = Vec::new();
        for (key, tr, en, r) in [
            ("router", "Yönlendirici", "Router", &a.gateway),
            ("internet", "İnternet", "Internet", &a.internet),
        ] {
            facts.extend(r.as_ref().map(|r| self.fact(key, tr, en, self.delay(r))));
        }
        for (i, r) in a.dns.iter().enumerate() {
            let value = match r {
                Err(w) => unmeasured(self.l, *w),
                Ok(d) => {
                    let text = format!(
                        "{}: {} ({}/{} {})",
                        d.address,
                        d.median_ms
                            .map_or(self.t("yanıt gelmedi", "no answer").into(), |v| ms(
                                self.l, v
                            )),
                        d.answered,
                        d.sent,
                        self.t("yanıt", "answers")
                    );
                    d.median_ms
                        .map_or(Cell::Text(text.clone()), |v| Cell::Number(v, text))
                }
            };
            facts.push(Fact {
                key: format!("dns_{}", i + 1),
                label: format!("{} {}", self.t("Ad sunucusu", "Name server"), i + 1),
                value,
            });
        }
        (!facts.is_empty()).then(|| Block::Facts {
            id: "answers",
            title: self.t("Yanıt süreleri", "Response times").into(),
            facts,
        })
    }

    fn connections(&self) -> Block {
        let l = self.l;
        let sample = &self.raw.network;
        let mut open: Vec<_> = sample.connections.iter().filter(|c| !c.same_host).collect();
        open.sort_by(|a, b| {
            let sum = |c: &ksd_olcum::network::Connection| c.rx_bps + c.tx_bps;
            sum(b).total_cmp(&sum(a))
        });
        let name = |c: &ksd_olcum::network::Connection| match c.process {
            Reading::Value { value: id, .. } => {
                match self.raw.processes.iter().find(|p| p.id() == id) {
                    Some(p) => Cell::Text(format!("{} ({})", p.name, p.pid)),
                    None => Cell::Missing(self.t("sonlanmış süreç", "process that ended").into()),
                }
            }
            Reading::Unmeasured(w) => match &c.service {
                Some(s) => Cell::plain(s),
                None => Cell::Missing(w.text(l).into()),
            },
        };
        let rows = (open.iter())
            .map(|c| {
                let h = &c.health;
                vec![
                    name(c),
                    Cell::Text(c.remote.ip().to_canonical().to_string()),
                    Cell::Number(f64::from(c.remote.port()), c.remote.port().to_string()),
                    Cell::Number(c.rx_bps, rate(l, c.rx_bps)),
                    Cell::Number(c.tx_bps, rate(l, c.tx_bps)),
                    Cell::Number(h.rtt_ms, Unit::Ms.text(l, h.rtt_ms)),
                    Cell::Number(h.retransmit_bps, rate(l, h.retransmit_bps)),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "connections",
            title: self.t("Açık TCP bağlantıları", "Open TCP connections").into(),
            note: self
                .t(
                    "Rapor anındaki bağlantılar, en yoğunu önce. Bilgisayarın kendi içindekiler yazılmadı.",
                    "Connections at the time of the report, busiest first. Those within the computer are left out.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.column("process", "Süreç", "Process"),
                self.column("server", "Karşı taraf", "Other side"),
                self.number("port", "Kapı", "Port"),
                self.number("received_bytes_per_second", "Alınan", "Received"),
                self.number("sent_bytes_per_second", "Gönderilen", "Sent"),
                self.number("round_trip_ms", "Gidiş-dönüş", "Round trip"),
                self.number("resent_bytes_per_second", "Yeniden gönderilen", "Sent again"),
            ],
            rows,
        })
    }
}
