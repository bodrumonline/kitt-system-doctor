use super::*;

const A: &str = "0123456789abcdef0123456789abcdef";
const B: &str = "fedcba9876543210fedcba9876543210";

#[test]
fn reads_the_list_of_starts() {
    let text = format!(
        "[{{\"index\":-1,\"boot_id\":\"{A}\",\"first_entry\":1797057689645592,\"last_entry\":1797203999913522}},\
         {{\"index\":0,\"boot_id\":\"{B}\",\"first_entry\":1797244004651474,\"last_entry\":1797383176101793}}]"
    );
    let all = parse(&text);
    assert_eq!((all.len(), all[1].boot.as_str()), (2, B));
    let (first, last) = all[0].span.unwrap();
    assert!((first - 1_797_057_689.645_592).abs() < 1e-3 && last > first);
}

#[test]
fn reads_the_table_of_older_versions_without_its_times() {
    let text = format!(
        " -1 {A} Fri 2026-12-25 01:49:50 CET—Fri 2026-12-25 02:38:41 CET\n  0 {B} Sat 2026-12-26 02:49:02 CET—Sat 2026-12-26 03:52:51 CET\n"
    );
    let all = parse(&text);
    assert_eq!((all.len(), all[0].boot.as_str(), all[0].span), (2, A, None));
    assert!(parse("No journal files were found.").is_empty());
}

#[test]
fn a_place_that_may_not_be_read_is_not_an_empty_one() {
    let root = std::env::temp_dir().join(format!("ksd-pstore-{}", std::process::id()));
    fs::create_dir_all(root.join("kept/179000")).unwrap();
    let d = dumps_in(&root.join("kept"), &root.join("none"));
    assert_eq!(d.kept.unwrap().len(), 1);
    assert_eq!(d.waiting, Err(Why::NotReported));
    fs::remove_dir_all(&root).unwrap();
}
