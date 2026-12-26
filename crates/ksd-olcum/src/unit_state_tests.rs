use super::*;

#[test]
fn limits_are_read_exactly_and_none_is_not_zero() {
    let s = parse(
        "LoadState=loaded\nActiveState=active\nCPUWeight=[not set]\nCPUQuotaPerSecUSec=infinity\n\
         MemoryHigh=infinity\nMemoryCurrent=1048576\nCanStop=yes\nRefuseManualStop=yes\n\
         RequiredBy=a.service b.target\nInvocationID=abc\n",
    );
    assert_eq!(
        (s.cpu_weight, s.cpu_quota, s.memory_high),
        (None, None, None)
    );
    assert_eq!(s.memory, Some(1 << 20));
    assert!(s.may_start && !s.may_stop);
    assert_eq!(s.needed_by, ["a.service", "b.target"]);
    let s = parse("CPUWeight=30\nCPUQuotaPerSecUSec=1.500s\nMemoryHigh=536870912\n");
    assert_eq!(
        (s.cpu_weight, s.cpu_quota, s.memory_high),
        (Some(30), Some(1_500_000), Some(512 << 20))
    );
    assert_eq!(micros("333.333ms"), Some(333_333));
    assert_eq!(micros("1min 40s"), Some(100_000_000));
}

fn made(name: &str, on: bool, key: &str, others: &[&str]) -> Near {
    Near {
        name: name.into(),
        on,
        lists: vec![(key.into(), others.iter().map(|o| o.to_string()).collect())],
    }
}

#[test]
fn what_depends_on_a_dependent_is_found_too() {
    let mut asked = Vec::new();
    let mut ask = |names: &[String]| {
        asked.push(names.to_vec());
        let one = |n: &String| match n.as_str() {
            "a.service" => made(n, true, "RequiredBy", &["b.service"]),
            // In a circle, and switched off in the middle.
            "b.service" => made(n, false, "RequiredBy", &["c.service", "a.service"]),
            _ => made(n, true, "WantedBy", &["d.service"]),
        };
        Ok(names.iter().map(one).collect())
    };
    let all = follow(&["a.service".into()], &mut ask, &["RequiredBy"]).unwrap();
    let names: Vec<_> = all.iter().map(|u| (u.name.as_str(), u.on)).collect();
    assert_eq!(
        names,
        [
            ("a.service", true),
            ("b.service", false),
            ("c.service", true)
        ]
    );
    assert_eq!(asked.len(), 3, "each is asked about once");
}

#[test]
fn a_list_that_could_not_be_read_is_not_an_empty_one() {
    let mut ask = |_: &[String]| Err(Why::TimedOut);
    assert!(follow(&["a.service".into()], &mut ask, &[]).is_err());
}

#[test]
fn a_unit_of_a_container_is_not_the_one_of_the_computer() {
    let s = parse("ControlGroup=/system.slice/nginx.service\n");
    assert!(s.holds("/system.slice/nginx.service"));
    assert!(s.holds("/system.slice/nginx.service/worker"));
    assert!(!s.holds("/lxc.payload.c1/system.slice/nginx.service"));
    assert!(!s.holds("/system.slice/nginx.service2"));
    assert!(!parse("ControlGroup=\n").holds("/system.slice/nginx.service"));
}

#[test]
fn a_service_that_crashes_over_and_over_does_not_run() {
    let s = |t: &str| parse(t).runs();
    assert!(s("ActiveState=active\nSubState=running"));
    assert!(s("ActiveState=activating\nSubState=start"));
    assert!(!s("ActiveState=activating\nSubState=auto-restart"));
    assert!(!s("ActiveState=deactivating"));
    assert_eq!(parse("Job=1234").job, "1234");
    assert_eq!(parse("Job=0").job, "");
}
