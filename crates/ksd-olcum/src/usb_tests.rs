use super::*;

#[test]
fn devices_get_their_functions_and_controller() {
    let root = std::env::temp_dir().join(format!("ksd-usb-{}", std::process::id()));
    let put = |p: &str, v: &str| {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, v).unwrap();
    };
    put("usb1/serial", "0000:0d:00.0\n");
    put("usb1/speed", "480\n");
    put("1-10/product", "Second\n");
    put("1-2.4/product", "Receiver\n");
    put("1-2.4/speed", "1.5\n");
    put("1-2.4/bMaxPower", "98mA\n");
    for (i, (class, sub, protocol)) in [("03", "01", "01"), ("03", "01", "02"), ("ff", "00", "00")]
        .iter()
        .enumerate()
    {
        put(&format!("1-2.4:1.{i}/bInterfaceClass"), class);
        put(&format!("1-2.4:1.{i}/bInterfaceSubClass"), sub);
        put(&format!("1-2.4:1.{i}/bInterfaceProtocol"), protocol);
    }
    let (controllers, devices) = read_in(&root).unwrap();
    assert_eq!(controllers.len(), 1);
    // Ports in their natural order: 2.4 before 10.
    assert_eq!(devices[0].port, "1-2.4");
    assert_eq!(devices[0].classes, [Class::Keyboard, Class::Mouse]);
    assert_eq!(devices[0].mbps, Some(1.5));
    assert_eq!(devices[0].max_ma, Some(98));
    assert_eq!(devices[0].controller, "0000:0d:00.0");
    assert_eq!(devices[1].max_ma, None);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_battery_level_is_not_turned_into_a_number() {
    let mouse = "b false\nb true\nd 55\nu 1\nu 2\ns \"Mouse\"\n";
    let b = parse_upower(mouse).unwrap();
    assert_eq!((b.percent, b.name.as_str()), (Some(55.0), "Mouse"));
    let steps = "b false\nb true\nd 50\nu 6\nu 1\ns \"Headset\"\n";
    let b = parse_upower(steps).unwrap();
    assert_eq!((b.percent, b.level.as_str()), (None, "normal"));
    assert!(b.charging);
    let laptop = "b true\nb true\nd 80\nu 1\nu 2\ns \"\"\n";
    assert_eq!(parse_upower(laptop), None);
}

#[test]
fn a_device_that_hangs_holds_nobody_up() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let short = Duration::from_millis(50);
    let (free, wait) = channel::<()>();
    let hang = move || {
        let _ = wait.recv();
        Ok(1)
    };
    assert_eq!(within(short, &BUSY, hang), Err(Why::TimedOut));
    // No second reader joins the one that still waits.
    assert_eq!(within(short, &BUSY, || Ok(2)), Err(Why::TimedOut));
    free.send(()).unwrap();
    while BUSY.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(within(LIMIT, &BUSY, || Ok(3)), Ok(3));
}
