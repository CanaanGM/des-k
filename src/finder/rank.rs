use super::*;

pub(super) fn recency_order(rows: &mut [Row]) {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        let (row_a, row_b) = (&rows[a], &rows[b]);
        row_b
            .used
            .cmp(&row_a.used)
            .then(row_b.on_screen.cmp(&row_a.on_screen))
            .then_with(|| if row_a.on_screen { std::cmp::Ordering::Equal } else { (row_a.screen_number, row_a.workspace_number).cmp(&(row_b.screen_number, row_b.workspace_number)) })
            .then(a.cmp(&b))
    });
    for (place, i) in order.into_iter().enumerate() {
        rows[i].recency_order = place;
    }
}

pub(super) fn rank(rows: &[Row], scores: &[Option<u32>], matches_workspace_name: &[bool]) -> Vec<(usize, u32)> {
    let mut shown: Vec<(usize, u32)> = scores.iter().enumerate().filter_map(|(i, score)| Some((i, (*score)?))).collect();
    shown.sort_by(|a, b| b.1.cmp(&a.1).then(rows[a.0].recency_order.cmp(&rows[b.0].recency_order)));
    let mut by_workspace_name_only: Vec<(usize, u32)> = (0..rows.len()).filter(|&i| matches_workspace_name.get(i) == Some(&true) && scores[i].is_none()).map(|i| (i, 0)).collect();
    by_workspace_name_only.sort_by_key(|&(i, _)| rows[i].recency_order);
    shown.extend(by_workspace_name_only);
    shown
}

pub(super) fn first_pick(query: &str, shown: usize) -> usize {
    if query.trim().is_empty() && shown >= 2 { 1 } else { 0 }
}

pub(super) fn split_matched_letters(row: &Row) -> (Vec<usize>, Vec<usize>) {
    let mut buf = Vec::new();
    let program_len = Utf32Str::new(&row.program, &mut buf).len();
    let title_len = Utf32Str::new(&row.title, &mut buf).len();
    let program_counts_match = program_len == row.program.chars().count();
    let title_counts_match = title_len == row.title.chars().count();
    let (mut program, mut title) = (vec![], vec![]);
    for &letter in &row.matched_letters {
        let letter = letter as usize;
        if letter < program_len {
            if program_counts_match {
                program.push(letter);
            }
        } else if letter > program_len && letter - program_len - 1 < title_len && title_counts_match {
            title.push(letter - program_len - 1);
        }
    }
    (program, title)
}

#[cfg(test)]
mod tests;
