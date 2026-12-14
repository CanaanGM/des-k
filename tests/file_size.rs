mod lexer;

use std::path::{Path, PathBuf};

const LIMIT: usize = 1000;

const NOT_SPLIT_YET_WITH_THE_SIZE_EACH_MAY_NOT_PASS: &[(&str, usize)] = &[];

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn path_inside_src_and_line_count_of_each_file() -> Vec<(String, usize)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);
    files
        .iter()
        .map(|f| {
            let name = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            (name, std::fs::read_to_string(f).unwrap().lines().count())
        })
        .collect()
}

#[test]
fn no_source_file_passes_a_thousand_lines_counting_blank_lines_so_each_file_does_one_job() {
    let over: Vec<String> = path_inside_src_and_line_count_of_each_file()
        .into_iter()
        .filter_map(|(name, n)| {
            let cap = NOT_SPLIT_YET_WITH_THE_SIZE_EACH_MAY_NOT_PASS.iter().find(|(f, _)| *f == name).map_or(LIMIT, |&(_, cap)| cap);
            (n > cap).then(|| format!("{name}: {n} lines, more than {cap}"))
        })
        .collect();
    assert!(over.is_empty(), "split these files:\n{}", over.join("\n"));
}

#[test]
fn only_ws_win_holds_unsafe_so_the_rest_of_ws_decides_and_never_calls_windows_itself() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("ws.rs")];
    rs_files(&src.join("ws"), &mut files);
    let found: Vec<String> = files
        .iter()
        .filter(|f| **f != src.join("ws").join("win.rs"))
        .filter(|f| !lexer::lex(&std::fs::read_to_string(f).unwrap()).unwrap().unsafe_lines.is_empty())
        .map(|f| f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/"))
        .collect();
    assert!(found.is_empty(), "move these Windows calls into ws/win.rs:\n{}", found.join("\n"));
}

#[test]
fn a_split_file_leaves_the_waiting_list() {
    let sizes = path_inside_src_and_line_count_of_each_file();
    let stale: Vec<&str> = NOT_SPLIT_YET_WITH_THE_SIZE_EACH_MAY_NOT_PASS
        .iter()
        .filter(|(f, _)| sizes.iter().find(|(name, _)| name == f).is_none_or(|&(_, n)| n <= LIMIT))
        .map(|&(f, _)| f)
        .collect();
    assert!(stale.is_empty(), "take these off NOT_SPLIT_YET_WITH_THE_SIZE_EACH_MAY_NOT_PASS, they fit now:\n{}", stale.join("\n"));
}
