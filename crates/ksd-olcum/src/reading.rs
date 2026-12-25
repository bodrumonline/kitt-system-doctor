use std::time::Instant;

/// Why a quantity has no value. Shown to the user instead of a number, so an
/// unmeasured quantity can never be mistaken for a measured zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Why {
    /// A rate needs two samples; only one exists so far.
    #[default]
    NoBaseline,
    PermissionDenied,
    /// The device is runtime-suspended and reading it would wake it.
    Asleep,
    /// The idle device is left alone so that it can fall asleep.
    Resting,
    /// The driver or kernel exposes no such counter.
    NotReported,
    ReadFailed,
    TimedOut,
    /// Nothing to measure it against, e.g. no open internet connection.
    NoTarget,
    /// Left out on purpose, because only a quick look was wanted.
    NotAsked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Tr,
}

impl Lang {
    /// From the usual environment variables; English for everything that is
    /// not Turkish.
    pub fn from_env() -> Self {
        let set = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()));
        match set {
            Some(v) if v.starts_with("tr") => Lang::Tr,
            _ => Lang::En,
        }
    }
}

impl Why {
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Why::NoBaseline, Lang::En) => "waiting for a second sample",
            (Why::NoBaseline, Lang::Tr) => "ikinci örnek bekleniyor",
            (Why::PermissionDenied, Lang::En) => "not permitted",
            (Why::PermissionDenied, Lang::Tr) => "okuma izni yok",
            (Why::Asleep, Lang::En) => "device asleep",
            (Why::Asleep, Lang::Tr) => "aygıt uykuda",
            (Why::Resting, Lang::En) => "idle, left alone so it can sleep",
            (Why::Resting, Lang::Tr) => "boşta, uyuyabilsin diye okunmuyor",
            (Why::NotReported, Lang::En) => "not reported by the system",
            (Why::NotReported, Lang::Tr) => "sistem bildirmiyor",
            (Why::ReadFailed, Lang::En) => "read failed",
            (Why::ReadFailed, Lang::Tr) => "okunamadı",
            (Why::TimedOut, Lang::En) => "no answer in time",
            (Why::TimedOut, Lang::Tr) => "zamanında yanıt yok",
            (Why::NoTarget, Lang::En) => "nothing to measure against",
            (Why::NoTarget, Lang::Tr) => "ölçülecek hedef yok",
            (Why::NotAsked, Lang::En) => "only measured by the detailed diagnosis",
            (Why::NotAsked, Lang::Tr) => "yalnız ayrıntılı teşhiste ölçülür",
        }
    }
}

impl From<&std::io::Error> for Why {
    fn from(e: &std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Why::PermissionDenied,
            std::io::ErrorKind::NotFound => Why::NotReported,
            _ => Why::ReadFailed,
        }
    }
}

/// A measured value with its origin, or the reason there is none.
#[derive(Clone, Copy, Debug)]
pub enum Reading<T> {
    Value {
        value: T,
        source: &'static str,
        at: Instant,
    },
    Unmeasured(Why),
}

impl<T> Default for Reading<T> {
    fn default() -> Self {
        Reading::Unmeasured(Why::default())
    }
}

impl<T> Reading<T> {
    pub fn new(value: T, source: &'static str) -> Self {
        Reading::Value {
            value,
            source,
            at: Instant::now(),
        }
    }

    pub fn from_result(r: std::io::Result<T>, source: &'static str) -> Self {
        match r {
            Ok(v) => Self::new(v, source),
            Err(e) => Reading::Unmeasured(Why::from(&e)),
        }
    }

    pub fn from_option(v: Option<T>, source: &'static str) -> Self {
        v.map_or(Reading::Unmeasured(Why::NotReported), |v| {
            Self::new(v, source)
        })
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Reading<U> {
        match self {
            Reading::Value { value, source, at } => Reading::Value {
                value: f(value),
                source,
                at,
            },
            Reading::Unmeasured(w) => Reading::Unmeasured(w),
        }
    }

    pub fn why(&self) -> Option<Why> {
        match self {
            Reading::Value { .. } => None,
            Reading::Unmeasured(w) => Some(*w),
        }
    }

    pub fn source(&self) -> Option<&'static str> {
        match self {
            Reading::Value { source, .. } => Some(source),
            Reading::Unmeasured(_) => None,
        }
    }
}

impl<T: Copy> Reading<T> {
    pub fn get(&self) -> Option<T> {
        match self {
            Reading::Value { value, .. } => Some(*value),
            Reading::Unmeasured(_) => None,
        }
    }
}

/// Sum of readings that remembers whether some parts could not be measured.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Total {
    /// `None` when not a single part was measured.
    pub sum: Option<f64>,
    pub partial: bool,
}

impl Total {
    pub fn of(parts: impl IntoIterator<Item = Option<f64>>) -> Self {
        parts.into_iter().fold(Self::default(), |t, p| t.plus(p))
    }

    fn plus(self, part: Option<f64>) -> Self {
        match part {
            Some(v) => Self {
                sum: Some(self.sum.unwrap_or(0.0) + v),
                ..self
            },
            None => Self {
                partial: true,
                ..self
            },
        }
    }

    /// Ordering key only; never display it.
    pub fn sort_key(&self) -> f64 {
        self.sum.unwrap_or(-1.0)
    }
}

impl std::iter::Sum for Total {
    fn sum<I: Iterator<Item = Total>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            sum: match (a.sum, b.sum) {
                (Some(x), Some(y)) => Some(x + y),
                (x, y) => x.or(y),
            },
            partial: a.partial || b.partial,
        })
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
