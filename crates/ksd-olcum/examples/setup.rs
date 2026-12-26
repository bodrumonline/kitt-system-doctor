//! Prints how this computer is set up and what the log tells of earlier starts.
fn main() {
    let s = ksd_olcum::setup::read();
    for i in &s.items {
        let part = i.part.as_ref().map_or("", |p| p.bdf.as_str());
        println!("{:<18}{part:<14}{:?}  ({})", i.key.id(), i.value, i.source);
    }
    for b in ksd_olcum::sessions::list().unwrap_or_default() {
        let p = ksd_olcum::setup::past(&b.boot);
        let v: Vec<_> = p.iter().filter_map(|i| i.value.as_deref().ok()).collect();
        println!("{} {}", &b.boot[..8], v.join(" | "));
    }
}
