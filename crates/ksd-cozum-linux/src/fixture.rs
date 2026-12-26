//! Plans for this computer as an assistant would write them, and processes of
//! the tests' own to try them on.

use std::process::{Child, Command};

use ksd_cozum::json::{Value, map};
use ksd_cozum::plan::{Plan, from_bytes};
use ksd_cozum::schema::text;
use ksd_cozum::seal::Origin;
use ksd_olcum::processes::{ProcId, start_ticks};
use ksd_olcum::services::ServiceScope;
use ksd_rapor::targets::{Real, secrets};

pub fn now() -> u64 {
    ksd_olcum::journal::now() as u64
}

pub fn here(created: u64) -> Origin {
    Origin::new(&secrets(), [7; 16], created)
}

/// Action, target with the name it is given, parameters.
pub type Asked<'a> = (&'a str, Option<(&'a Real, &'a str)>, Value);

pub fn plan(origin: &Origin, steps: &[Asked]) -> Plan {
    let steps = steps
        .iter()
        .enumerate()
        .map(|(n, (action, target, params))| {
            let mut all = vec![
                ("id".to_string(), Value::from(format!("s{n}").as_str())),
                ("action".into(), (*action).into()),
                ("parameters".into(), params.clone()),
                ("purpose".into(), "A test.".into()),
                ("expected_benefit".into(), "None.".into()),
            ];
            if let Some((real, name)) = target {
                let id = real.id(origin, &secrets());
                all.push(("target".into(), id.as_str().into()));
                all.push(("target_name".into(), (*name).into()));
            }
            Value::Map(all)
        });
    let v = map([
        ("format", ksd_cozum::REPAIR.into()),
        ("format_version", 1.0.into()),
        ("origin", origin.value()),
        ("title", "Test".into()),
        ("summary", "A test.".into()),
        ("steps", Value::List(steps.collect())),
    ]);
    from_bytes(text(&v).as_bytes()).unwrap()
}

pub fn user_service(name: &str) -> Real {
    Real::Service {
        name: name.into(),
        scope: ServiceScope::User,
    }
}

pub struct Own(Child);

impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn sleeper() -> (Own, ProcId) {
    let own = Own(Command::new("sleep").arg("60").spawn().unwrap());
    let pid = own.0.id();
    let start_ticks = start_ticks(pid).unwrap();
    (own, ProcId { pid, start_ticks })
}
