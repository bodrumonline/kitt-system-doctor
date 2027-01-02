use super::*;
use crate::faults::about;
use crate::text::Lang;
use ksd_olcum::faults::Class;

#[test]
fn the_safest_step_comes_first_and_only_once() {
    let all = ordered(vec![bios(), update(), backup(), update()]);
    assert_eq!(
        all.iter().map(|r| r.risk).collect::<Vec<_>>(),
        [Risk::Free, Risk::Undoable, Risk::Lasting]
    );
}

#[test]
fn every_step_that_changes_something_says_what_and_how_to_undo_it() {
    for c in Class::ALL {
        let all = about(c).remedies;
        assert!(all.is_sorted_by_key(|r| r.risk), "{c:?}");
        for r in all {
            assert_eq!(r.changes.is_none(), r.risk == Risk::Free, "{c:?}");
            for l in [Lang::Tr, Lang::En] {
                let line = r.text();
                assert!(line.get(l).contains(r.step.get(l)));
                if let Some((changes, undo)) = &r.changes {
                    assert!(
                        line.get(l).contains(changes.get(l)) && line.get(l).contains(undo.get(l))
                    );
                }
            }
        }
    }
}
