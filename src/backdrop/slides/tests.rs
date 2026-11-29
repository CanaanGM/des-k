use super::*;

struct EmptyFilesFolder(PathBuf);

impl EmptyFilesFolder {
    fn new(test: &str, files: &[&str]) -> EmptyFilesFolder {
        let root = std::env::temp_dir().join(format!("des-k-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().expect("inside root")).expect("temp folder");
            if !file.ends_with('\\') {
                std::fs::write(&path, b"x").expect("temp file");
            }
        }
        std::fs::create_dir_all(&root).expect("temp folder");
        EmptyFilesFolder(root)
    }
}

impl Drop for EmptyFilesFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(listed: &[(String, ModifiedOrMissing)]) -> Vec<&str> {
    listed.iter().map(|(file, _)| file.as_str()).collect()
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn want(screen_id: &str, shown_ws: usize, wallpapers: Vec<Option<Source>>) -> Want {
    let count = wallpapers.len();
    Want { screen_rect_px: RECT::default(), screen_id: screen_id.into(), shown_ws, wallpapers, interval_minutes: vec![1; count] }
}

#[test]
fn a_folder_plays_only_its_own_top_level_pictures_by_name_and_a_set_only_the_files_still_there() {
    let dir = EmptyFilesFolder::new("list", &["beach\\b.jpg", "beach\\A.png", "beach\\c.JPG", "beach\\notes.txt", "beach\\deep\\d.jpg", "empty\\read me.txt", "x.jpg", "y.png"]);
    let beach = list_pictures(&dir.0, &Source::Folder("beach".into())).expect("pictures");
    assert_eq!(names(&beach), ["beach\\A.png", "beach\\b.jpg", "beach\\c.JPG"]);
    assert_eq!(list_pictures(&dir.0, &Source::Folder("trips".into())).err(), Some(Problem::Missing));
    assert_eq!(list_pictures(&dir.0, &Source::Folder("empty".into())).err(), Some(Problem::Empty));
    let set = list_pictures(&dir.0, &Source::Set(strings(&["gone.jpg", "x.jpg", "y.png"]))).expect("two there");
    assert_eq!(names(&set), ["x.jpg", "y.png"]);
    assert_eq!(list_pictures(&dir.0, &Source::Set(strings(&["gone.jpg", "lost.png"]))).err(), Some(Problem::Missing));
    let named_like_the_folder_but_outside_it = !Source::Folder("bea".into()).holds("beach\\b.jpg");
    assert!(Source::Folder("beach".into()).holds("beach\\b.jpg") && named_like_the_folder_but_outside_it);
}

#[test]
fn name_order_wraps_and_a_picture_removed_while_it_showed_keeps_its_place() {
    let pictures = strings(&["a.jpg", "C.jpg", "d.jpg"]);
    let (mut rest_of_round, mut shuffle_state) = (Vec::new(), 1u64);
    assert_eq!(upcoming_picture(&pictures, Some("a.jpg"), false, &mut rest_of_round, &mut shuffle_state).as_deref(), Some("C.jpg"));
    assert_eq!(upcoming_picture(&pictures, Some("d.jpg"), false, &mut rest_of_round, &mut shuffle_state).as_deref(), Some("a.jpg"));
    assert_eq!(upcoming_picture(&pictures, Some("b.jpg"), false, &mut rest_of_round, &mut shuffle_state).as_deref(), Some("C.jpg"), "b.jpg was removed");
    assert_eq!(upcoming_picture(&strings(&["a.jpg"]), Some("a.jpg"), false, &mut rest_of_round, &mut shuffle_state), None);
}

#[test]
fn shuffle_shows_each_picture_once_a_round_and_never_twice_in_a_row() {
    let pictures = strings(&["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]);
    for seed in [1u64, 7, 12345, 0xDEAD_BEEF] {
        let (mut rest_of_round, mut shuffle_state) = (Vec::new(), seed);
        let mut shown = vec![draw_from_shuffle(&mut rest_of_round, &pictures, None, &mut shuffle_state).expect("a first picture")];
        for _ in 0..(5 * 20 - 1) {
            let next = upcoming_picture(&pictures, shown.last().map(String::as_str), true, &mut rest_of_round, &mut shuffle_state).expect("five pictures");
            assert_ne!(Some(&next), shown.last(), "seed {seed}");
            shown.push(next);
        }
        for round in shown.chunks(5) {
            let mut round = round.to_vec();
            round.sort();
            assert_eq!(round, pictures, "seed {seed}");
        }
    }
}

#[test]
fn a_new_wish_keeps_a_slideshow_whose_value_stayed_and_restarts_one_whose_value_changed() {
    let dir = EmptyFilesFolder::new("wish", &["beach\\a.jpg", "beach\\b.jpg", "trips\\t.jpg", "x.jpg", "y.jpg", "z.jpg"]);
    let mut backdrop = Backdrop::new(dir.0.clone());
    let beach = || Some(Source::Folder("beach".into()));
    backdrop.wants = vec![want("T-wish-1", 0, vec![None, beach()]), want("T-wish-2", 1, vec![None, beach()])];
    backdrop.sync_slideshows();
    let key = |screen_id: &str, ws| (screen_id.to_string(), ws);
    assert_eq!(backdrop.slideshows[&key("T-wish-1", 1)].current.as_deref(), Some("beach\\a.jpg"));
    assert_eq!(backdrop.slideshows[&key("T-wish-1", 1)].next.as_deref(), Some("beach\\b.jpg"));
    assert_eq!(current("T-wish-2", 1).as_deref(), Some("beach\\a.jpg"), "the overview reads it");
    backdrop.slideshows.get_mut(&key("T-wish-2", 1)).expect("screen 2").seconds_shown = 40;
    backdrop.sync_slideshows();
    assert_eq!(backdrop.slideshows[&key("T-wish-2", 1)].seconds_shown, 40, "the same value keeps its count");
    assert_eq!(backdrop.slideshows[&key("T-wish-1", 1)].seconds_shown, 0, "screens count on their own");

    backdrop.wants[1].wallpapers[1] = Some(Source::Folder("trips".into()));
    backdrop.sync_slideshows();
    assert_eq!((backdrop.slideshows[&key("T-wish-2", 1)].current.as_deref(), backdrop.slideshows[&key("T-wish-2", 1)].seconds_shown), (Some("trips\\t.jpg"), 0));
    assert_eq!(backdrop.slideshows[&key("T-wish-2", 1)].next, None, "one picture never changes");

    backdrop.wants[0].wallpapers[1] = Some(Source::Set(strings(&["x.jpg", "y.jpg"])));
    backdrop.sync_slideshows();
    let set = |backdrop: &Backdrop| (backdrop.slideshows[&key("T-wish-1", 1)].current.clone(), backdrop.slideshows[&key("T-wish-1", 1)].seconds_shown);
    assert_eq!(set(&backdrop), (Some("x.jpg".into()), 0));
    backdrop.slideshows.get_mut(&key("T-wish-1", 1)).expect("set").seconds_shown = 30;
    backdrop.wants[0].wallpapers[1] = Some(Source::Set(strings(&["x.jpg", "y.jpg", "z.jpg"])));
    backdrop.sync_slideshows();
    assert_eq!(set(&backdrop), (Some("x.jpg".into()), 30), "ticking another keeps the picture and its count");
    backdrop.wants[0].wallpapers[1] = Some(Source::Set(strings(&["y.jpg", "z.jpg"])));
    backdrop.sync_slideshows();
    assert_eq!(set(&backdrop), (Some("y.jpg".into()), 0), "unticking the one showing starts over");

    backdrop.wants[0].wallpapers[1] = Some(Source::Picture("x.jpg".into()));
    backdrop.sync_slideshows();
    assert!(!backdrop.slideshows.contains_key(&key("T-wish-1", 1)) && current("T-wish-1", 1).is_none());
}

#[test]
fn a_screen_asleep_keeps_its_slideshows_and_one_missing_30_checks_in_a_row_starts_over() {
    let dir = EmptyFilesFolder::new("gone", &["beach\\a.jpg", "beach\\b.jpg"]);
    let mut backdrop = Backdrop::new(dir.0.clone());
    backdrop.wants = vec![want("T-gone", 0, vec![Some(Source::Folder("beach".into()))])];
    backdrop.sync_slideshows();
    backdrop.wants.clear();
    backdrop.sync_slideshows();
    for _ in 0..CHECKS_MISSING_BEFORE_SLIDESHOWS_RESTART - 1 {
        backdrop.forget_screens_gone_too_long();
    }
    assert!(backdrop.slideshows.contains_key(&("T-gone".to_string(), 0)));
    backdrop.wants = vec![want("T-gone", 0, vec![Some(Source::Folder("beach".into()))])];
    backdrop.forget_screens_gone_too_long();
    backdrop.wants.clear();
    for _ in 0..CHECKS_MISSING_BEFORE_SLIDESHOWS_RESTART - 1 {
        backdrop.forget_screens_gone_too_long();
    }
    assert!(backdrop.slideshows.contains_key(&("T-gone".to_string(), 0)), "coming back resets the count");
    backdrop.forget_screens_gone_too_long();
    assert!(backdrop.slideshows.is_empty() && current("T-gone", 0).is_none());
}

#[test]
fn an_unreadable_picture_is_skipped_for_the_next_and_none_readable_shows_your_wallpaper_with_a_note() {
    let dir = EmptyFilesFolder::new("bad", &["bad\\a.jpg", "bad\\b.jpg", "bad\\c.jpg"]);
    let mut backdrop = Backdrop::new(dir.0.clone());
    backdrop.wants = vec![want("T-bad", 0, vec![Some(Source::Folder("bad".into()))])];
    backdrop.sync_slideshows();
    let key = ("T-bad".to_string(), 0);
    let fail = |backdrop: &mut Backdrop, file: &str| {
        let stamp = std::fs::metadata(dir.0.join(file)).and_then(|meta| meta.modified()).ok();
        backdrop.failed_at.insert(file.to_string(), stamp);
        backdrop.picture_failed(file);
    };
    fail(&mut backdrop, "bad\\a.jpg");
    assert_eq!((backdrop.slideshows[&key].current.as_deref(), backdrop.slideshows[&key].next.as_deref()), (Some("bad\\b.jpg"), Some("bad\\c.jpg")));
    fail(&mut backdrop, "bad\\c.jpg");
    assert_eq!((backdrop.slideshows[&key].current.as_deref(), backdrop.slideshows[&key].next.as_deref()), (Some("bad\\b.jpg"), None), "the next is picked again");
    fail(&mut backdrop, "bad\\b.jpg");
    assert_eq!(backdrop.slideshows[&key].current, None);
    assert_eq!(crate::wallpaper::problem("bad"), Some(Problem::Unreadable));
    assert_eq!(backdrop.unreadable_as_logged["bad"].len(), 3, "counted, for one log line per change");
}
