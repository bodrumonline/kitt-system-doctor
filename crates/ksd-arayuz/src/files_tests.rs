use super::*;

#[test]
fn the_first_local_file_of_a_list_is_taken() {
    let list = "# comment\r\nhttps://example.com/x\r\nfile:///home/me/%C3%87%C3%B6z%20plan.ksdrepair\r\nfile:///b\r\n";
    assert_eq!(first_file(list), Some("/home/me/Çöz plan.ksdrepair".into()));
    assert_eq!(first_file("file://localhost/a"), Some("/a".into()));
}

#[test]
fn addresses_that_are_no_plain_path_are_left_out() {
    for bad in [
        "",
        "file://server/share",
        "file:///a%00b",
        "file:///a%2",
        "/a",
    ] {
        assert_eq!(first_file(bad), None, "{bad}");
    }
}
