use super::*;

#[test]
fn attributes_round_trip_with_padding() {
    let mut b = Vec::new();
    put_attr(&mut b, 7, &[1, 2, 3]);
    put_attr(&mut b, 9, &5u32.to_ne_bytes());
    assert_eq!(b.len(), 16);
    let v: Vec<_> = attrs(&b).collect();
    assert_eq!(v, vec![(7, &[1u8, 2, 3][..]), (9, &5u32.to_ne_bytes()[..])]);
}

#[test]
fn truncated_or_corrupt_input_ends_the_walk() {
    assert_eq!(attrs(&[200, 0, 1, 0, 9]).count(), 0);
    assert_eq!(attrs(&[0, 0, 0, 0]).count(), 0);
    assert_eq!(messages(&[1, 0, 0]).count(), 0);
    assert_eq!(u64_at(&[1, 2], 0), 0);
}
