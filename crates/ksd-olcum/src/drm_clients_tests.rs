use super::*;

const XE: &str = "drm-driver:\txe\ndrm-client-id:\t3\ndrm-pdev:\t0000:03:00.0\n\
drm-cycles-rcs:\t250\ndrm-total-cycles-rcs:\t1000\ndrm-engine-capacity-vcs:\t2\n";

#[test]
fn cycles_are_measured_against_the_cycles_that_passed() {
    let now = engines(XE)["rcs"];
    assert_eq!(
        now,
        Engine {
            busy: 250,
            passed: Some(1000)
        }
    );
    let before = Engine {
        busy: 50,
        passed: Some(600),
    };
    assert_eq!(now.share(before, 1.0), Some(0.5));
    // Nothing passed: no share, not zero.
    assert_eq!(now.share(now, 1.0), None);
}

#[test]
fn nanoseconds_are_measured_against_the_clock() {
    let e = engines("drm-engine-gfx:\t500000000 ns\ndrm-engine-capacity-video:\t2\n");
    assert_eq!(e.len(), 1);
    assert_eq!(e["gfx"].share(Engine::default(), 2.0), Some(0.25));
}
