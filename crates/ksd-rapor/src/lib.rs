//! Reports about this computer: collected here, made anonymous here and
//! written here. Nothing is sent anywhere, and nothing keeps running once a
//! report is made.
//!
//! [`gather::gather`] measures and reads, [`build::build`] turns that into a
//! [`doc::Doc`] in one language, and [`write`] knows the file formats.

pub mod build;
pub mod compare;
pub mod doc;
#[cfg(test)]
mod fixture;
pub mod gather;
pub mod history;
mod meter;
pub mod privacy;
pub mod read;
pub mod save;
#[cfg(test)]
#[path = "../../ksd-cozum/src/schema_check.rs"]
mod schema_check;
pub mod targets;
pub mod words;
pub mod write;

/// Put before the report when it is copied for an assistant.
pub fn request(l: ksd_teshis::text::Lang) -> &'static str {
    words::t(
        l,
        "Bu sistem teşhis raporunu incele. Tespit edilen sorunları önem sırasına göre açıkla, olası kök nedenleri değerlendir ve güvenli çözüm önerileri sun. Kesin kanıt ile tahmini birbirinden ayır.",
        "Examine this system diagnosis report. Explain the problems found in order of importance, assess their possible root causes and suggest safe solutions. Keep proof and assumption apart.",
    )
}
