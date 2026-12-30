use clifexp_core::state::{ShortcutRow, ShortcutSection, row_matches};

pub const SINGLE_COLUMN_BELOW: f32 = 720.0;

pub type Page = Vec<Vec<usize>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRows {
    pub section: ShortcutSection,
    pub rows: Vec<usize>,
}

pub fn sections(rows: &[ShortcutRow], query: Option<&str>) -> Vec<SectionRows> {
    ShortcutSection::ALL
        .into_iter()
        .filter_map(|section| {
            let picked: Vec<usize> = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.section == section && query.is_none_or(|q| row_matches(row, q)))
                .map(|(idx, _)| idx)
                .collect();
            (!picked.is_empty()).then_some(SectionRows {
                section,
                rows: picked,
            })
        })
        .collect()
}

pub const fn columns_for(width: f32) -> usize {
    if width < SINGLE_COLUMN_BELOW { 1 } else { 2 }
}

pub fn paginate(heights: &[f32], columns: usize, column_height: f32) -> Vec<Page> {
    let columns = columns.max(1);
    let mut pages: Vec<Page> = Vec::new();
    let mut page: Page = vec![Vec::new()];
    let mut used = 0.0;
    for (idx, height) in heights.iter().copied().enumerate() {
        let column_empty = page.last().is_some_and(Vec::is_empty);
        if !column_empty && used + height > column_height {
            if page.len() == columns {
                pages.push(std::mem::replace(&mut page, vec![Vec::new()]));
            } else {
                page.push(Vec::new());
            }
            used = 0.0;
        }
        if let Some(column) = page.last_mut() {
            column.push(idx);
        }
        used += height;
    }
    if page.iter().any(|column| !column.is_empty()) {
        pages.push(page);
    }
    pages
}

pub fn page_rows(page: &Page, sections: &[SectionRows]) -> Vec<usize> {
    page.iter()
        .flatten()
        .filter_map(|idx| sections.get(*idx))
        .flat_map(|section| section.rows.iter().copied())
        .collect()
}

pub fn move_focus(focus: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match focus {
        None if forward => 0,
        None => len - 1,
        Some(idx) if forward => (idx + 1) % len,
        Some(idx) => (idx + len - 1) % len,
    })
}

pub fn step_page(page: usize, pages: usize, forward: bool) -> usize {
    if pages == 0 {
        return 0;
    }
    if forward {
        (page + 1).min(pages - 1)
    } else {
        page.saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clifexp_core::state::shortcut_catalogue;

    #[test]
    fn sections_follow_the_catalogue_order_and_filter_by_query() {
        let rows = shortcut_catalogue();
        let all = sections(&rows, None);
        assert_eq!(all.len(), ShortcutSection::ALL.len());
        assert_eq!(all[0].section, ShortcutSection::Navigation);
        assert_eq!(all.iter().map(|s| s.rows.len()).sum::<usize>(), rows.len());
        let found = sections(&rows, Some("zoom"));
        let titles: Vec<ShortcutSection> = found.iter().map(|s| s.section).collect();
        assert_eq!(
            titles,
            [
                ShortcutSection::View,
                ShortcutSection::ImageViewer,
                ShortcutSection::Document,
            ]
        );
        assert!(sections(&rows, Some("nothing like this")).is_empty());
    }

    #[test]
    fn pages_fill_two_columns_without_splitting_sections() {
        let pages = paginate(&[100.0, 250.0, 120.0, 300.0, 50.0], 2, 380.0);
        assert_eq!(pages, vec![vec![vec![0, 1], vec![2]], vec![vec![3, 4]]]);
        let single = paginate(&[100.0, 250.0, 120.0], 1, 380.0);
        assert_eq!(single, vec![vec![vec![0, 1]], vec![vec![2]]]);
        let tall = paginate(&[900.0, 50.0], 2, 380.0);
        assert_eq!(tall, vec![vec![vec![0], vec![1]]]);
        assert!(paginate(&[], 2, 380.0).is_empty());
    }

    #[test]
    fn narrow_windows_use_one_column() {
        assert_eq!(columns_for(700.0), 1);
        assert_eq!(columns_for(720.0), 2);
    }

    #[test]
    fn page_rows_list_rows_in_column_order() {
        let rows = shortcut_catalogue();
        let all = sections(&rows, None);
        let page = vec![vec![0], vec![1]];
        let listed = page_rows(&page, &all);
        assert_eq!(listed.len(), all[0].rows.len() + all[1].rows.len());
        assert_eq!(listed[0], all[0].rows[0]);
    }

    #[test]
    fn focus_and_pages_wrap_or_clamp() {
        assert_eq!(move_focus(None, 3, true), Some(0));
        assert_eq!(move_focus(None, 3, false), Some(2));
        assert_eq!(move_focus(Some(2), 3, true), Some(0));
        assert_eq!(move_focus(Some(0), 3, false), Some(2));
        assert_eq!(move_focus(Some(0), 0, true), None);
        assert_eq!(step_page(0, 3, true), 1);
        assert_eq!(step_page(2, 3, true), 2);
        assert_eq!(step_page(0, 3, false), 0);
        assert_eq!(step_page(0, 0, true), 0);
    }
}
