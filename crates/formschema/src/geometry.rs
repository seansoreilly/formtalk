//! Converts between displayed positions (inches from the top left) and PDF points.

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageBox {
    pub rect: Rect,
    /// Clockwise rotation when displayed: 0, 90, 180 or 270.
    pub rotate: i64,
}

impl PageBox {
    pub fn of(doc: &Document, page: ObjectId) -> Self {
        let rect = inherited(doc, page, b"CropBox")
            .or_else(|| inherited(doc, page, b"MediaBox"))
            .and_then(|o| rect(doc, o))
            .unwrap_or([0.0, 0.0, 595.0, 842.0]);
        let rotate = inherited(doc, page, b"Rotate")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        Self {
            rect,
            rotate: rotate.rem_euclid(360) / 90 * 90,
        }
    }

    /// Bounding box of a displayed polygon, in unrotated page points.
    pub fn from_display(&self, polygon: &[f32]) -> Option<Rect> {
        let [left, top, right, bottom] = bounds(polygon)?.map(|v| v * 72.0);
        let [x0, y0, x1, y1] = self.rect;
        Some(match self.rotate {
            90 => [x0 + top, y0 + left, x0 + bottom, y0 + right],
            180 => [x1 - right, y0 + top, x1 - left, y0 + bottom],
            270 => [x1 - bottom, y1 - right, x1 - top, y1 - left],
            _ => [x0 + left, y1 - bottom, x0 + right, y1 - top],
        })
    }
}

/// `[left, top, right, bottom]` of a flat `[x1, y1, x2, y2, ...]` polygon.
pub fn bounds(polygon: &[f32]) -> Option<[f32; 4]> {
    if polygon.len() < 4 || polygon.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in polygon.as_chunks::<2>().0 {
        out = [
            out[0].min(p[0]),
            out[1].min(p[1]),
            out[2].max(p[0]),
            out[3].max(p[1]),
        ];
    }
    Some(out)
}

pub fn rect(doc: &Document, object: &Object) -> Option<Rect> {
    let values: Vec<f32> = doc
        .dereference(object)
        .ok()?
        .1
        .as_array()
        .ok()?
        .iter()
        .filter_map(|v| doc.dereference(v).ok()?.1.as_float().ok())
        .collect();
    let [a, b, c, d] = values[..] else {
        return None;
    };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

/// Looks up a page attribute, following `Parent` links.
pub fn inherited<'a>(doc: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut dict: &Dictionary = doc.get_dictionary(page).ok()?;
    for _ in 0..32 {
        if let Ok(value) = dict.get_deref(key, doc) {
            return Some(value);
        }
        dict = dict.get_deref(b"Parent", doc).ok()?.as_dict().ok()?;
    }
    None
}
