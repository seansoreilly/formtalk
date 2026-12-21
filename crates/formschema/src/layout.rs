//! Combines the PDF's own fields with what Document Intelligence saw on the page.

use docintel::{Analysis, Element, Paragraph, Region};
use lopdf::Document;

use crate::{
    Field, FieldType, Form, Rect, Section, Source, Status, TickBox, clean_label, fits,
    geometry::{PageBox, bounds},
    infer, question, slug, unique_id,
};

/// `[left, top, right, bottom]` in inches, as displayed.
type Display = [f32; 4];

const MARGIN: f32 = 0.5;

pub fn merge(form: &mut Form, doc: &Document, seen: &Analysis) {
    // Anything not measured in inches cannot be placed on the page.
    if seen.pages.iter().any(|p| p.unit != "inch") {
        tracing::warn!("layout result is not in inches; ignoring it");
        return;
    }
    if let Some(title) = seen
        .paragraphs
        .iter()
        .find(|p| p.role.as_deref() == Some("title"))
    {
        form.title = title.content.clone();
    }
    if form.fields.is_empty() {
        add_flat_fields(form, doc, seen);
    } else {
        relabel(form, doc, seen);
    }
    assign_sections(form, doc, seen);
}

fn page_box(doc: &Document, page: u32) -> Option<PageBox> {
    doc.get_pages().get(&page).map(|id| PageBox::of(doc, *id))
}

fn region(e: &Element) -> Option<(u32, Display)> {
    e.bounding_regions.first().and_then(place)
}

fn place(r: &Region) -> Option<(u32, Display)> {
    Some((r.page_number, bounds(&r.polygon)?))
}

/// Uses printed labels for fillable fields whose own name says little, such as "Text12".
/// The label is only an internal name such as "f1_01[0]".
fn vague(field: &Field) -> bool {
    let own = field.acroform_name.as_deref().unwrap_or_default();
    let leaf = own.rsplit('.').next().unwrap_or(own);
    let (from_name, _) = clean_label(leaf);
    !leaf.is_empty()
        && field.label == from_name
        && (leaf.chars().any(|c| c.is_ascii_digit()) || leaf.len() < 3)
}

/// Whether most questions have no wording a person would understand.
pub fn unlabelled(form: &Form) -> bool {
    form.fields.iter().filter(|f| vague(f)).count() * 2 > form.fields.len()
}

fn relabel(form: &mut Form, doc: &Document, seen: &Analysis) {
    for field in &mut form.fields {
        if !vague(field) {
            continue;
        }
        let Some(space) = page_box(doc, field.page) else {
            continue;
        };
        let nearest = seen
            .pages
            .iter()
            .filter(|p| p.page_number == field.page)
            .flat_map(|p| &p.lines)
            .filter_map(|l| {
                Some((
                    gap(&space.from_display(&l.polygon)?, &field.bbox)?,
                    &l.content,
                ))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, printed)) = nearest {
            let (label, marked) = clean_label(printed);
            field.required |= marked;
            if field.kind == FieldType::Text {
                let max_length = field.validation.max_length;
                let (kind, rules) = infer(&label);
                if max_length.is_none_or(|room| fits(kind, room)) {
                    (field.kind, field.validation) = (kind, rules);
                }
                field.validation.max_length = max_length;
            }
            field.question = question(&label, field.kind);
            field.label = label;
        }
    }
}

/// Distance from a printed label to a field, if the label is just left of it or just above it.
fn gap(label: &Rect, field: &Rect) -> Option<f32> {
    let middle = f32::midpoint(label[1], label[3]);
    let same_row = middle > field[1] - 4.0 && middle < field[3] + 4.0;
    let left = field[0] - label[2];
    if same_row && (-4.0..220.0).contains(&left) {
        return Some(left.max(0.0));
    }
    let above = label[1] - field[3];
    let overlaps = label[0] < field[2] && label[2] > field[0];
    // Prefer labels to the left when both exist.
    (overlaps && (-4.0..24.0).contains(&above)).then(|| above.max(0.0) + 10.0)
}

fn assign_sections(form: &mut Form, doc: &Document, seen: &Analysis) {
    let mut headings: Vec<(u32, f32, &Paragraph)> = seen
        .paragraphs
        .iter()
        .filter(|p| p.role.as_deref() == Some("sectionHeading"))
        .filter_map(|p| {
            let (page, _) = p.bounding_regions.first().and_then(place)?;
            let space = page_box(doc, page).filter(|s| s.rotate == 0)?;
            Some((
                page,
                space.from_display(&p.bounding_regions[0].polygon)?[1],
                p,
            ))
        })
        .collect();
    if headings.is_empty() {
        return;
    }
    headings.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    for field in &mut form.fields {
        let above = headings.iter().rfind(|(page, y, _)| {
            *page < field.page || (*page == field.page && *y >= field.bbox[3] - 6.0)
        });
        if let Some((_, _, heading)) = above {
            field.section = slug(&heading.content);
            if form.sections.iter().all(|s| s.id != field.section) {
                form.sections.push(Section {
                    id: field.section.clone(),
                    title: heading.content.clone(),
                });
            }
        }
    }
    form.sections
        .retain(|s| form.fields.iter().any(|f| f.section == s.id));
}

fn add_flat_fields(form: &mut Form, doc: &Document, seen: &Analysis) {
    let mut ticks: Vec<(u32, Display, String)> = Vec::new();
    let mut found: Vec<(u32, Display, Field)> = Vec::new();
    for pair in &seen.key_value_pairs {
        let Some((page, key)) = region(&pair.key) else {
            continue;
        };
        let Some(space) = page_box(doc, page) else {
            continue;
        };
        let (label, required) = clean_label(&pair.key.content);
        if label.is_empty() {
            continue;
        }
        let value = pair.value.as_ref();
        if value
            .is_some_and(|v| v.content.contains(":selected:") || v.content.contains(":unselected:"))
        {
            if let Some((_, mark)) = value.and_then(region) {
                ticks.push((page, mark, label));
            }
            continue;
        }
        // A key whose value is printed text is content, not a blank to fill in.
        if value.is_some_and(|v| v.content.chars().any(char::is_alphanumeric)) {
            continue;
        }
        let area = value.and_then(region).map_or_else(
            || blank_after(seen, page, &key, answer_column(seen, page, &key)),
            |(_, v)| v,
        );
        let Some(bbox) = to_points(&space, &area) else {
            continue;
        };
        let (kind, validation) = infer(&label);
        found.push((
            page,
            key,
            new_field(label, kind, required, validation, page, bbox),
        ));
    }
    for group in rows(ticks) {
        if let Some(entry) = tick_field(doc, seen, group) {
            found.push(entry);
        }
    }
    found.sort_by(|a, b| {
        let key = |e: &(u32, Display, Field)| {
            (e.0, (e.1[1] * 8.0).round() as i64, (e.1[0] * 72.0) as i64)
        };
        key(a).cmp(&key(b))
    });
    for (_, _, mut field) in found {
        field.id = unique_id(&field.label, &form.fields);
        form.fields.push(field);
    }
    if form.sections.is_empty() && !form.fields.is_empty() {
        form.sections.push(Section {
            id: "general".into(),
            title: "General".into(),
        });
    }
}

fn new_field(
    label: String,
    kind: FieldType,
    required: bool,
    validation: crate::Rules,
    page: u32,
    bbox: Rect,
) -> Field {
    Field {
        id: String::new(),
        question: question(&label, kind),
        label,
        section: "general".into(),
        kind,
        required,
        options: None,
        validation,
        source: Source::Layout,
        acroform_name: None,
        page,
        bbox,
        boxes: Vec::new(),
        value: None,
        status: Status::Empty,
    }
}

fn to_points(space: &PageBox, d: &Display) -> Option<Rect> {
    space.from_display(&[d[0], d[1], d[2], d[3]])
}

fn same_row(a: &Display, b: &Display) -> bool {
    let middle = f32::midpoint(b[1], b[3]);
    middle > a[1] - 0.05 && middle < a[3] + 0.05
}

/// Where answers start for labels stacked in the same column as `key`.
///
/// Document Intelligence does not report empty boxes, so this uses what it does report: the
/// longest label in the column, and any tick boxes that line up to the right of it.
fn answer_column(seen: &Analysis, page: u32, key: &Display) -> f32 {
    let widest = seen
        .key_value_pairs
        .iter()
        .filter_map(|p| region(&p.key))
        .filter(|(n, k)| *n == page && (k[0] - key[0]).abs() < 0.1)
        .map(|(_, k)| k[2])
        .fold(key[2], f32::max);
    let first_tick = seen
        .pages
        .iter()
        .filter(|p| p.page_number == page)
        .flat_map(|p| &p.selection_marks)
        .filter_map(|m| bounds(&m.polygon))
        .map(|m| m[0])
        .filter(|x| *x > widest)
        .fold(f32::MAX, f32::min);
    if first_tick - widest < 2.0 {
        first_tick
    } else {
        widest + 0.1
    }
}

/// The empty space to the right of a label, up to the next printed text or the margin.
fn blank_after(seen: &Analysis, page: u32, key: &Display, column: f32) -> Display {
    let sheet = seen.pages.iter().find(|p| p.page_number == page);
    let edge = sheet.map_or(key[2] + 3.0, |p| p.width - MARGIN);
    let next = sheet
        .into_iter()
        .flat_map(|p| &p.lines)
        .filter_map(|l| bounds(&l.polygon))
        .filter(|l| same_row(key, l) && l[0] > key[2] + 0.05)
        .map(|l| l[0] - 0.1)
        .fold(edge, f32::min);
    // Another label sits before the shared column, so stay beside this one.
    let start = if column + 0.5 < next {
        column
    } else {
        key[2] + 0.1
    };
    [start, key[1] - 0.04, next.max(start + 0.5), key[3] + 0.04]
}

/// Groups tick boxes that sit on the same line.
fn rows(mut ticks: Vec<(u32, Display, String)>) -> Vec<Vec<(u32, Display, String)>> {
    ticks.sort_by(|a, b| a.0.cmp(&b.0).then(a.1[1].total_cmp(&b.1[1])));
    let mut out: Vec<Vec<(u32, Display, String)>> = Vec::new();
    for tick in ticks {
        match out.last_mut() {
            Some(row) if row[0].0 == tick.0 && same_row(&row[0].1, &tick.1) => row.push(tick),
            _ => out.push(vec![tick]),
        }
    }
    for row in &mut out {
        row.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    }
    out
}

fn tick_field(
    doc: &Document,
    seen: &Analysis,
    row: Vec<(u32, Display, String)>,
) -> Option<(u32, Display, Field)> {
    let (page, first, _) = row[0].clone();
    let space = page_box(doc, page)?;
    let bbox = to_points(&space, &first)?;
    if let [(_, _, label)] = &row[..] {
        let mut field = new_field(
            label.clone(),
            FieldType::YesNo,
            false,
            crate::Rules::default(),
            page,
            bbox,
        );
        field.boxes = vec![TickBox {
            option: "Yes".into(),
            bbox,
        }];
        return Some((page, first, field));
    }
    // The question is the printed text left of the first box.
    let heading = seen
        .pages
        .iter()
        .filter(|p| p.page_number == page)
        .flat_map(|p| &p.lines)
        .filter_map(|l| Some((bounds(&l.polygon)?, &l.content)))
        .filter(|(b, _)| same_row(&first, b) && b[2] <= first[0] + 0.05)
        .max_by(|a, b| a.0[2].total_cmp(&b.0[2]));
    let (label, required) = heading.map_or_else(
        || ("Choose one".to_owned(), false),
        |(_, text)| clean_label(text),
    );
    let options: Vec<String> = row.iter().map(|(_, _, o)| o.clone()).collect();
    let mut field = new_field(
        label,
        FieldType::Choice,
        required,
        crate::Rules::default(),
        page,
        bbox,
    );
    field.boxes = row
        .iter()
        .filter_map(|(_, mark, option)| {
            Some(TickBox {
                option: option.clone(),
                bbox: to_points(&space, mark)?,
            })
        })
        .collect();
    field.options = Some(options);
    Some((page, first, field))
}
