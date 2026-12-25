use super::*;

#[test]
fn finds_the_programs_end_of_display_connections() {
    let ss = "\
u_str ESTAB  0      0       /run/user/1000/wayland-0 39188            * 38484
u_str ESTAB  0      0            /tmp/.X11-unix/X1 35193            * 25540
u_str ESTAB  0      0      /run/user/1000/bus 100 * 101
u_str ESTAB  0      0      * 38484 * 39188
";
    assert_eq!(client_sockets(ss), HashSet::from([38484, 25540]));
}

#[test]
fn a_process_without_the_socket_is_not_connected() {
    assert!(!holds(std::process::id(), &HashSet::from([1])));
    assert!(!holds(u32::MAX, &HashSet::from([1])));
}
