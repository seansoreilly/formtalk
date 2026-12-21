use formschema::geometry::PageBox;

/// A mark near the displayed top left must land in the matching corner of the unrotated page.
#[test]
fn rotated_pages() {
    let mark = [1.0, 0.5, 2.0, 1.0]; // left, top, right, bottom in inches
    let page = |rotate| {
        PageBox {
            rect: [0.0, 0.0, 600.0, 800.0],
            rotate,
        }
        .from_display(&mark)
    };
    assert_eq!(page(0), Some([72.0, 728.0, 144.0, 764.0]));
    assert_eq!(page(90), Some([36.0, 72.0, 72.0, 144.0]));
    assert_eq!(page(180), Some([456.0, 36.0, 528.0, 72.0]));
    assert_eq!(page(270), Some([528.0, 656.0, 564.0, 728.0]));
}
