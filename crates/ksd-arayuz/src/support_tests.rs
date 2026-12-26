use super::*;

const TYPED: &str = "https://www.paypal.com/ncp/payment/EXAMPLETYPED0";
const FIXED: [Option<&str>; 4] = [
    Some("https://www.paypal.com/ncp/payment/EXAMPLEFIXED1"),
    Some("https://www.paypal.com/ncp/payment/EXAMPLEFIXED3"),
    Some("https://www.paypal.com/ncp/payment/EXAMPLEFIXED5"),
    Some("https://www.paypal.com/ncp/payment/EXAMPLEFIXED10"),
];

#[test]
fn the_amounts_are_one_three_five_and_ten() {
    assert_eq!(AMOUNTS, [1, 3, 5, 10]);
}

#[test]
fn every_amount_of_this_build_has_a_page() {
    for i in 0..AMOUNTS.len() {
        assert!(PAGES.of(i).is_some());
    }
    assert_eq!(PAGES.of(AMOUNTS.len()), None);
}

/// The one page takes no amount, so nothing may be added to its address and the
/// window has to know that the payer writes it.
#[test]
fn the_page_with_a_free_amount_is_opened_as_it_is() {
    let pages = Pages {
        fixed: [None; 4],
        typed: Some(TYPED),
    };
    for i in 0..4 {
        let page = pages.of(i).unwrap();
        assert_eq!(page.link.as_str(), TYPED);
        assert!(!page.fixed);
    }
}

#[test]
fn a_page_with_a_fixed_price_serves_only_its_own_amount() {
    let mut pages = Pages {
        fixed: FIXED,
        typed: Some(TYPED),
    };
    for (i, url) in FIXED.iter().enumerate() {
        let page = pages.of(i).unwrap();
        assert_eq!(Some(page.link.as_str()), *url);
        assert!(page.fixed);
    }
    pages.fixed[1] = None;
    let page = pages.of(1).unwrap();
    assert_eq!(page.link.as_str(), TYPED);
    assert!(!page.fixed);
}

#[test]
fn a_page_named_twice_is_not_opened() {
    let mut pages = Pages {
        fixed: FIXED,
        typed: Some(TYPED),
    };
    pages.fixed[3] = pages.fixed[0];
    assert_eq!((pages.of(0), pages.of(3)), (None, None));
    assert!(pages.of(1).is_some());
    pages.fixed = [Some(TYPED), None, None, None];
    assert_eq!((pages.of(0), pages.of(1)), (None, None));
}

#[test]
fn a_bad_address_gives_no_page_and_no_replacement() {
    let mut pages = Pages {
        fixed: FIXED,
        typed: Some(TYPED),
    };
    pages.fixed[0] = Some("http://www.paypal.com/ncp/payment/EXAMPLEFIXED1");
    assert_eq!(pages.of(0), None);
    pages = Pages {
        fixed: [None; 4],
        typed: None,
    };
    assert_eq!(pages.of(0), None);
}

#[test]
fn anything_but_a_payment_page_of_paypal_is_refused() {
    assert!(Link::checked(TYPED).is_some());
    for url in [
        "",
        "http://www.paypal.com/ncp/payment/EXAMPLETYPED0",
        "HTTPS://www.paypal.com/ncp/payment/EXAMPLETYPED0",
        "https://paypal.com/ncp/payment/EXAMPLETYPED0",
        "https://www.paypal.com/ncp/payment/",
        "https://www.paypal.com/ncp/payment/SHORT",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0EXAMPLETYPED0",
        "https://www.paypal.com/ncp/payment/exampletyped0",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0/",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0/3USD",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0?amount=3",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0#x",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPED0 ",
        "https://www.paypal.com/ncp/payment/../../EXAMPLE",
        "https://www.paypal.com/ncp/payment/EXAMPLETYPEDİ",
        "https://www.paypal.com/signin?EXAMPLETYPED0",
        "https://www.paypal.com.evil.example/ncp/payment/EXAMPLETYPED0",
        concat!(
            "https://www.paypal.com",
            "@evil.example/ncp/payment/EXAMPLETYPED0"
        ),
        "https://www.paypaI.com/ncp/payment/EXAMPLETYPED0",
        "https://evil.example/www.paypal.com/ncp/payment/EXAMPLETYPED0",
        "https://paypal.me/example/1USD",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "--version",
    ] {
        assert_eq!(Link::checked(url), None, "{url:?}");
    }
}

#[test]
fn a_missing_or_failing_browser_is_told() {
    let link = Link::checked(TYPED).unwrap();
    assert!(link.open("true"));
    assert!(!link.open("false"));
    assert!(!link.open("/nonexistent/ksd-test-opener"));
}
