use super::*;
use crate::finder::tests::{filter, named, row, session};
use std::time::Duration;

fn ranks(rows: &[Row]) -> Vec<usize> {
    rows.iter().map(|r| r.recency_order).collect()
}

#[test]
fn what_you_used_last_comes_first_so_win_f_enter_flips_back_then_shown_then_hidden_by_screen_and_workspace() {
    let t = Instant::now();
    let mut rows = vec![
        row(true, 1, 1, None),
        row(false, 2, 3, None),
        row(false, 1, 2, Some(t)),
        row(false, 2, 1, None),
        row(true, 3, 1, Some(t + Duration::from_secs(1))),
        row(false, 1, 4, None),
    ];
    recency_order(&mut rows);
    assert_eq!(ranks(&rows), [2, 5, 1, 4, 0, 3]);
}

#[test]
fn a_better_match_beats_recency_so_typing_finds_the_window_you_mean() {
    let mut rows = vec![row(true, 1, 1, None), row(true, 1, 1, None), row(true, 1, 1, None)];
    rows[0].recency_order = 2;
    rows[1].recency_order = 0;
    rows[2].recency_order = 1;
    assert_eq!(rank(&rows, &[Some(50), Some(20), Some(50)], &[]), [(2, 50), (0, 50), (1, 20)]);
    assert_eq!(rank(&rows, &[None, Some(1), None], &[]), [(1, 1)]);
}

#[test]
fn with_nothing_typed_the_second_row_is_chosen_so_enter_lands_on_the_window_you_were_in_before() {
    assert_eq!(first_pick("", 5), 1);
    assert_eq!(first_pick("  ", 2), 1);
    assert_eq!(first_pick("", 1), 0);
    assert_eq!(first_pick("code", 5), 0);
}

#[test]
fn bold_letters_are_the_matched_ones_each_in_its_own_column() {
    let mut s = session(vec![named("Google Chrome", "des-k issues", 0), named("Code", "notes", 1)]);
    filter(&mut s, "chrome");
    let (p, t) = split_matched_letters(&s.rows[0]);
    assert_eq!((p, t), (vec![7, 8, 9, 10, 11, 12], vec![]));
    filter(&mut s, "code des");
    let (p, t) = split_matched_letters(&s.rows[0]);
    let pick = |text: &str, at: &[usize]| at.iter().map(|&i| text.chars().nth(i).unwrap()).collect::<String>();
    assert_eq!(pick("Google Chrome", &p).to_lowercase().chars().filter(|c| "code".contains(*c)).count(), p.len());
    assert_eq!(pick("des-k issues", &t), "des");
    filter(&mut s, "");
    assert!(s.rows.iter().all(|r| r.matched_letters.is_empty()));
}
