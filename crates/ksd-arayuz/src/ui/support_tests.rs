use std::time::{Duration, Instant};

use super::*;

const URL: &str = "https://www.paypal.com/ncp/payment/EXAMPLETYPED0";

fn ready(opener: &'static str) -> State {
    State {
        pages: Pages {
            fixed: [None; 4],
            typed: Some(URL),
        },
        opener,
        ..State::default()
    }
}

fn wait(st: &mut State) {
    let since = Instant::now();
    while !st.poll() {
        assert!(since.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn one_dollar_is_chosen_at_the_start_and_the_others_can_be() {
    let mut st = State::default();
    assert_eq!(st.amount(), 1);
    for (i, sum) in [(1, 3), (2, 5), (3, 10), (0, 1)] {
        st.choose(i);
        assert_eq!(st.amount(), sum);
    }
    st.choose(4);
    assert_eq!(st.amount(), 1);
}

/// An opener that would leave a file behind if anything called it.
#[test]
fn nothing_opens_before_the_button_is_pressed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("ksd-test-support-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (script, seen) = (dir.join("opener"), dir.join("seen"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\nprintf %s \"$*\" > '{}'\n", seen.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut st = ready(Box::leak(script.display().to_string().into_boxed_str()));
    st.choose(2);
    for _ in 0..20 {
        assert!(!st.poll());
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(st.opening.is_none() && !seen.exists());

    st.press();
    wait(&mut st);
    let asked = std::fs::read_to_string(&seen).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(asked, URL);
    assert_eq!(st.note, Note::Opened);
    assert!(st.told().contains(" 5 USD "), "{}", st.told());
}

#[test]
fn without_a_page_for_payments_the_button_opens_nothing() {
    let mut st = State {
        pages: Pages {
            fixed: [None; 4],
            typed: None,
        },
        opener: "true",
        ..State::default()
    };
    st.press();
    assert!(st.opening.is_none() && st.page().is_none());
    assert_eq!(st.note, Note::Tried);
    st.choose(1);
    assert_eq!(st.note, Note::None);
}

#[test]
fn a_missing_browser_leaves_a_message_and_the_address() {
    let mut st = ready("/nonexistent/ksd-test-opener");
    st.press();
    wait(&mut st);
    assert_eq!(st.note, Note::NoBrowser);
    assert!(!st.told().is_empty() && st.page().is_some());
}

/// No reminder, no window of its own: only the button reaches `press`, and
/// only the sidebar leads to the page.
#[test]
fn only_the_user_leads_here() {
    let app = include_str!("../app.rs");
    assert_eq!(app.matches("support.press()").count(), 1);
    assert_eq!(app.matches("on_support_open").count(), 1);
    assert_eq!(app.matches("invoke_support").count(), 0);
    assert!(!app.contains("set_tab(tab::SUPPORT)"));
    let markup = include_str!("../../ui/app.slint");
    assert_eq!(markup.matches("root.support-open()").count(), 1);
    assert!(!markup.contains("select-tab(19)"));
}

#[test]
fn neither_the_choice_nor_a_support_is_kept() {
    let kept = include_str!("../settings.rs");
    assert!(!kept.contains("support") && !kept.contains("paypal"));
}

/// The page takes no amount from the address, so the window has to say what to
/// write there and must not promise that the choice arrives.
#[test]
fn the_window_says_who_enters_the_amount() {
    let markup = include_str!("../../ui/support.slint");
    let typed = markup.split("if root.typed:").nth(1).unwrap();
    assert!(typed.contains("PayPal sayfasındaki tutar alanına"));
    assert!(typed.contains("into the amount field on PayPal's page"));
}
