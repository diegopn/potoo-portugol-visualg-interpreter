use potoo_visualg_interpreter::{SourceRegionKind, editor_regions};

#[test]
fn reports_unicode_ranges_and_unfinished_regions_after_invalid_text() {
    let source = "🦀 \"ação\" // comentário\r\n\"aberto";
    let chars = source.chars().collect::<Vec<_>>();
    let regions = editor_regions(source, &|| false).expect("not cancelled");
    let found = regions
        .iter()
        .map(|region| {
            (
                chars[region.range.clone()].iter().collect::<String>(),
                region.kind,
                region.closed,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 3);
    assert_eq!(
        found[0],
        ("\"ação\"".to_owned(), SourceRegionKind::Literal, true)
    );
    assert_eq!(found[1].1, SourceRegionKind::Comment);
    assert!(!found[1].2);
    assert!(found[1].0.starts_with("// comentário"));
    assert_eq!(
        found[2],
        ("\"aberto".to_owned(), SourceRegionKind::Literal, false)
    );
}

#[test]
fn cancellation_interrupts_long_regions() {
    let count = std::cell::Cell::new(0);
    let source = format!("\"{}", "a".repeat(100_000));
    let cancelled = || {
        count.set(count.get() + 1);
        count.get() > 30
    };
    assert!(editor_regions(&source, &cancelled).is_none());
    assert!(editor_regions("", &|| true).is_none());
}
