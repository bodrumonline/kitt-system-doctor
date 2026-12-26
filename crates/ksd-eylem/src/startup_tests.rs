use super::*;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ksd-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_application_is_switched_off_and_the_file_put_back() {
    let dir = Dir::new("startup");
    let path = dir.0.join("demo.desktop");
    let old = "[Desktop Entry]\nName=Demo\nX-GNOME-Autostart-enabled=true\n\n[Other]\nHidden=x\n";
    fs::write(&path, old).unwrap();
    let entry = StartupEntry {
        path: path.clone(),
        enabled: true,
        ..StartupEntry::default()
    };
    let c = desktop_change(&entry, false).unwrap();
    assert_eq!((c.before.as_deref(), &c.path), (Some(old), &path));
    assert!(c.after.contains("X-GNOME-Autostart-enabled=false"));
    assert!(c.after.contains("Hidden=true") && c.after.ends_with("Hidden=x\n"));
    swap(&path, Some(old), Some(&c.after)).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), c.after);
    swap(&path, Some(&c.after), Some(old)).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
}

#[test]
fn a_file_somebody_changed_or_linked_stays() {
    let dir = Dir::new("swap");
    let path = dir.0.join("demo.desktop");
    swap(&path, None, Some("new")).unwrap();
    fs::write(&path, "by hand").unwrap();
    assert!(swap(&path, Some("new"), None).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "by hand");
    let link = dir.0.join("link.desktop");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(swap(&link, Some("by hand"), Some("x")).is_err());
    swap(&path, Some("by hand"), None).unwrap();
    assert!(!path.exists());
}

#[test]
fn a_key_with_spaces_around_the_sign_is_the_same_key() {
    let dir = Dir::new("spaces");
    let path = dir.0.join("demo.desktop");
    let old = "[Desktop Entry]\nHidden = true\nX-GNOME-Autostart-enabled = false\n";
    fs::write(&path, old).unwrap();
    let entry = StartupEntry {
        path,
        ..StartupEntry::default()
    };
    let c = desktop_change(&entry, true).unwrap();
    let new = "[Desktop Entry]\nHidden=false\nX-GNOME-Autostart-enabled=true\n";
    assert_eq!(c.after, new);
}
