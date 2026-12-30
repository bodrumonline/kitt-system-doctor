//! Codes of the kernel, systemd and drivers in plain words. Each meaning is
//! what the code is defined as, not what caused it.

use ksd_olcum::journal::{self, Kind};
use ksd_olcum::records::{Note, Record};

use crate::rules::local_network;
use crate::text::{Text, text};

/// More would hide the ones that matter.
const MOST: usize = 5;

/// Codes in the records, most frequent first.
pub(super) fn of(hits: &[&Record]) -> Vec<(String, Text)> {
    let mut found: Vec<(String, Text, usize)> = Vec::new();
    for (code, meaning) in hits.iter().flat_map(|r| one(r)) {
        match found.iter_mut().find(|(c, ..)| *c == code) {
            Some((.., n)) => *n += 1,
            None => found.push((code, meaning, 1)),
        }
    }
    found.sort_by_key(|(.., n)| std::cmp::Reverse(*n));
    (found.into_iter().take(MOST))
        .map(|(c, m, _)| (c, m))
        .collect()
}

fn one(r: &Record) -> Vec<(String, Text)> {
    let mut out: Vec<Option<(String, Text)>> = Vec::new();
    match &r.note {
        Some(Note::Failed(x) | Note::NotStarted(x)) => {
            out.push(result(x).map(|m| (x.clone(), m)));
        }
        Some(Note::Exited(how, status)) if how == "exited" => {
            out.push(
                status
                    .parse()
                    .ok()
                    .and_then(exit)
                    .map(|m| (status.clone(), m)),
            );
        }
        Some(Note::Exited(_, s) | Note::Crashed(s)) => out.push(signal(s)),
        None => {}
    }
    if r.kernel {
        out.push(errno(&r.text));
        out.push(xid(&r.text));
        if let Some((Kind::WifiDropped(c), ..)) = journal::kernel(&r.text) {
            out.push(Some((c.to_string(), local_network::reason(c))));
        }
        out.extend(marks(&r.text));
    }
    out.into_iter().flatten().collect()
}

/// `error -110` and the like: the kernel's error numbers.
fn errno(m: &str) -> Option<(String, Text)> {
    let low = m.to_ascii_lowercase();
    if !["error", "err", "fail"].iter().any(|w| low.contains(w)) {
        return None;
    }
    let number = m
        .split([' ', '(', ')', ',', '=', ':'])
        .filter_map(|w| w.strip_prefix('-'))
        .find_map(|w| w.trim_end_matches('.').parse::<u16>().ok())?;
    let meaning = match number {
        2 => text!(
            "istenen dosya ya da aygıt yok",
            "no such file or device entry"
        ),
        5 => text!(
            "okuma ya da yazma tamamlanamadı",
            "reading or writing did not finish"
        ),
        12 => text!("bellek ayrılamadı", "no memory could be reserved"),
        16 => text!("aygıt meşgul", "the device is busy"),
        19 => text!("aygıt artık yok", "the device is no longer there"),
        22 => text!("geçersiz değer", "invalid value"),
        28 => text!("yer kalmadı", "no space left"),
        32 => text!(
            "aygıt isteği reddetti ya da desteklemiyor",
            "the device refused the request or does not support it"
        ),
        62 => text!(
            "süre doldu, yanıt gelmedi",
            "time ran out without an answer"
        ),
        71 => text!(
            "iletişim bozuldu; gelen yanıt anlaşılamadı",
            "communication failed; the answer made no sense"
        ),
        84 => text!("veri bozuk geldi", "the data arrived damaged"),
        95 => text!("desteklenmiyor", "not supported"),
        125 => text!("iş iptal edildi", "the work was cancelled"),
        110 => text!(
            "süre doldu, yanıt gelmedi",
            "time ran out without an answer"
        ),
        _ => return None,
    };
    Some((format!("-{number}"), meaning))
}

/// Error numbers of NVIDIA's driver, as NVIDIA documents them.
fn xid(m: &str) -> Option<(String, Text)> {
    let (_, rest) = m.split_once("Xid ")?;
    let (_, rest) = rest.split_once("): ")?;
    let number: u16 = rest
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    let meaning = match number {
        8 | 109 => text!(
            "kartın işi zamanında bitmedi",
            "work on the card did not finish in time"
        ),
        13 => text!("grafik işleminde hata", "error in a graphics operation"),
        31 => text!(
            "kart izin verilmeyen bellek adresine erişti",
            "the card used a memory address it may not"
        ),
        43 => text!("kart işlemeyi durdurdu", "the card stopped processing"),
        45 => text!(
            "önceki bir hatadan sonra işler temizlendi",
            "work was cleaned up after an earlier error"
        ),
        48 => text!(
            "kart belleğinde düzeltilemeyen hata",
            "uncorrectable error in the card's memory"
        ),
        79 => text!(
            "kart veri yolundan düştü, artık erişilemiyor",
            "the card fell off the bus and cannot be reached"
        ),
        154 => text!(
            "kart için gereken kurtarma adımı değişti",
            "the step needed to recover the card changed"
        ),
        119 | 120 => text!(
            "kartın denetleyicisi zamanında yanıt vermedi",
            "the card's controller did not answer in time"
        ),
        _ => text!(
            "anlamı bu programda kayıtlı değil; NVIDIA'nın Xid listesine bakın",
            "not listed in this program; see NVIDIA's list of Xid errors"
        ),
    };
    Some((format!("Xid {number}"), meaning))
}

fn marks(m: &str) -> Vec<Option<(String, Text)>> {
    let has = |mark: &str, name: &str, meaning: Text| {
        m.contains(mark).then(|| (name.to_string(), meaning))
    };
    vec![
        has(
            "ICRC",
            "ICRC",
            text!("veri kabloda bozuldu", "the data was damaged on the cable"),
        ),
        has(
            "{ UNC }",
            "UNC",
            text!(
                "disk bu bölümü okuyamadı",
                "the disk could not read this sector"
            ),
        ),
        has(
            "critical medium error",
            "medium error",
            text!(
                "disk bu bölümü okuyamadı",
                "the disk could not read this sector"
            ),
        ),
        has(
            "AER:",
            "AER",
            text!(
                "PCI Express bağlantısının hata bildirimi",
                "error report of the PCI Express connection"
            ),
        ),
        has(
            "Machine Check",
            "MCE",
            text!(
                "işlemcinin kendi hata bildirimi",
                "error report of the processor itself"
            ),
        ),
    ]
}

/// Results of a unit, as systemd names them.
fn result(s: &str) -> Option<Text> {
    Some(match s {
        "exit-code" => text!(
            "program hata bildirerek bitti",
            "the program ended with an error"
        ),
        "signal" => text!(
            "program dışarıdan sonlandırıldı",
            "the program was ended from outside"
        ),
        "core-dump" => text!("program çöktü", "the program crashed"),
        "timeout" => text!(
            "verilen sürede başlamadı ya da kapanmadı",
            "did not start or stop in the time allowed"
        ),
        "watchdog" => text!(
            "yaşadığını zamanında bildirmedi",
            "did not report in time that it is alive"
        ),
        "oom-kill" => text!(
            "bellek yetmediği için sonlandırıldı",
            "ended because memory ran out"
        ),
        "start-limit-hit" => text!(
            "çok sık yeniden başladı, systemd denemeyi bıraktı",
            "restarted too often, systemd gave up"
        ),
        "dependency" => text!(
            "gereken başka bir birim başlamadı",
            "another unit it needs did not start"
        ),
        "resources" => text!(
            "systemd gereken kaynağı hazırlayamadı",
            "systemd could not prepare a resource it needs"
        ),
        "protocol" => text!(
            "başladığını beklenen biçimde bildirmedi",
            "did not report its start as expected"
        ),
        "failed" => text!("başlatılamadı", "could not be started"),
        _ => return None,
    })
}

/// Exit statuses of a program; from 200 on they are systemd's own.
fn exit(status: u16) -> Option<Text> {
    Some(match status {
        1 => text!(
            "programın genel hatası; nedenini kendi kaydı söyler",
            "general error of the program; its own record tells why"
        ),
        2 => text!(
            "çoğu programda yanlış kullanım ya da ayar",
            "wrong use or setting in most programs"
        ),
        126 => text!(
            "dosya var ama çalıştırılamadı",
            "the file exists but could not be run"
        ),
        127 => text!("komut bulunamadı", "command not found"),
        137 => text!("zorla sonlandırıldı (SIGKILL)", "ended by force (SIGKILL)"),
        143 => text!("kapanması istendi (SIGTERM)", "asked to end (SIGTERM)"),
        200 => text!(
            "çalışma klasörüne geçilemedi",
            "could not enter the working folder"
        ),
        203 => text!(
            "program dosyası yok ya da çalıştırılamıyor",
            "the program file is missing or cannot be run"
        ),
        209 => text!(
            "çıktı dosyası açılamadı",
            "the output file could not be opened"
        ),
        216 => text!("kullanıcı grubu ayarlanamadı", "the group could not be set"),
        217 => text!(
            "kullanıcı bulunamadı ya da ayarlanamadı",
            "the user was not found or could not be set"
        ),
        218 => text!(
            "yetkiler ayarlanamadı; güvenlik kuralı engellemiş olabilir",
            "capabilities could not be set; a security rule may forbid it"
        ),
        226 => text!(
            "ayrılmış dosya sistemi görünümü kurulamadı",
            "the separate view of the file system could not be set up"
        ),
        _ => return None,
    })
}

fn signal(s: &str) -> Option<(String, Text)> {
    let (name, meaning) = match s.trim_start_matches("SIG") {
        "6" | "ABRT" => (
            "SIGABRT",
            text!(
                "program kendi hatasını görüp durdu",
                "the program noticed its own error and stopped"
            ),
        ),
        "9" | "KILL" => ("SIGKILL", text!("zorla sonlandırıldı", "ended by force")),
        "11" | "SEGV" => (
            "SIGSEGV",
            text!(
                "program kendine ait olmayan belleğe erişti",
                "the program used memory that is not its own"
            ),
        ),
        "4" | "ILL" => (
            "SIGILL",
            text!(
                "işlemcinin tanımadığı komut çalıştırıldı",
                "an instruction the processor does not know was run"
            ),
        ),
        "7" | "BUS" => (
            "SIGBUS",
            text!(
                "bellek erişimi tamamlanamadı",
                "a memory access did not finish"
            ),
        ),
        "15" | "TERM" => ("SIGTERM", text!("kapanması istendi", "asked to end")),
        "5" | "TRAP" => (
            "SIGTRAP",
            text!(
                "program denetim noktasında durdu",
                "the program stopped at a check of its own"
            ),
        ),
        _ => return None,
    };
    Some((name.to_string(), meaning))
}
