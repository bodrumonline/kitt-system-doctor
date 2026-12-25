use super::*;

fn info(client: u32, card: &str, gfx: u64, vram: u64) -> String {
    format!(
        "drm-driver:\tamdgpu\ndrm-client-id:\t{client}\ndrm-pdev:\t{card}\n\
         drm-memory-vram:\t{vram} KiB\ndrm-engine-gfx:\t{gfx} ns\ndrm-engine-dec:\t10 ns\n"
    )
}

#[test]
fn a_process_on_two_cards_counts_on_each() {
    let (a, b) = ("0000:03:00.0", "0000:73:00.0");
    let texts = vec![
        (7, info(1, a, 500, 1024)),
        // The same client through a second descriptor.
        (7, info(1, a, 500, 1024)),
        (7, info(2, b, 100, 8)),
    ];
    let (busy, memory) = collect(&texts);
    assert_eq!(busy[&(7, a.to_string())]["gfx"].busy, 500);
    assert_eq!(memory[&(7, a.to_string())], 1024 * 1024);
    assert_eq!(memory[&(7, b.to_string())], 8 * 1024);
}

#[test]
fn the_busiest_engine_is_the_load() {
    let ns = |busy| Engine { busy, passed: None };
    let engines =
        |gfx, dec| HashMap::from([("gfx".to_string(), ns(gfx)), ("dec".to_string(), ns(dec))]);
    let old = engines(0, 0);
    let now = engines(500_000_000, 100_000_000);
    assert_eq!(load(Some(&old), &now, Some(1.0)).get(), Some(50.0));
    assert_eq!(load(None, &now, Some(1.0)).why(), Some(Why::NoBaseline));
    // A driver that counts nothing must not look idle.
    let none = HashMap::new();
    assert_eq!(
        load(Some(&none), &none, Some(1.0)).why(),
        Some(Why::NotReported)
    );
}
