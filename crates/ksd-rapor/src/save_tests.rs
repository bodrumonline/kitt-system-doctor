use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::doc::Kind;
use crate::fixture::doc;
use crate::write::write;
use ksd_teshis::text::Lang;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("ksd-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn never_replaces_a_file_and_keeps_it_private() {
    let f = Folder::new("save");
    let one = save(&f.0, "ksd-full-1.md", b"one").unwrap();
    let two = save(&f.0, "ksd-full-1.md", b"two").unwrap();
    assert_ne!(one, two);
    assert_eq!(fs::read(&one).unwrap(), b"one");
    assert!(two.ends_with("ksd-full-1-2.md"));
    assert_eq!(
        fs::metadata(&one).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        create(&one, b"x").unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(save(&f.0.join("missing"), "a.md", b"x").is_err());
}

#[test]
fn finds_the_folder_of_the_user() {
    let home = Path::new("/home/me");
    let c = "# comment\nXDG_DOCUMENTS_DIR=\"$HOME/Belgeler\"\n";
    assert_eq!(
        directory(c, home, "XDG_DOCUMENTS_DIR"),
        Some("/home/me/Belgeler".into())
    );
    assert_eq!(
        directory(
            "XDG_DOCUMENTS_DIR=\"/data/docs\"",
            home,
            "XDG_DOCUMENTS_DIR"
        ),
        Some("/data/docs".into())
    );
    assert_eq!(
        directory("XDG_DOCUMENTS_DIR=\"relative\"", home, "XDG_DOCUMENTS_DIR"),
        None
    );
    assert_eq!(directory("", home, "XDG_DOCUMENTS_DIR"), None);
}

#[test]
fn saved_reports_are_found_and_read() {
    let f = Folder::new("found");
    let d = doc(Kind::Full, Lang::En, true);
    let path = save(&f.0, &name(&d, Format::Json), &write(&d, Format::Json)).unwrap();
    save(&f.0, "other.json", b"{}").unwrap();
    save(&f.0, "ksd-comparison-1.json", b"{}").unwrap();
    assert_eq!(found(&f.0), std::slice::from_ref(&path));
    assert_eq!(load(&path).unwrap().kind, "full");
    assert_eq!(load(&f.0.join("other.json")), Err(Wrong::NotReport));
    assert_eq!(load(&f.0), Err(Wrong::Unreadable));
    assert_eq!(load(&f.0.join("none")), Err(Wrong::Unreadable));
}

#[test]
fn names_say_kind_and_time() {
    let n = name(&doc(Kind::Errors, Lang::Tr, true), Format::Xlsx);
    assert!(
        n.starts_with("ksd-errors-20") && n.ends_with(".xlsx"),
        "{n}"
    );
    assert!(
        n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    );
}
