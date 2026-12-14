use super::*;
use super::paint::PAINTS_BY_WINDOW;

const INTERVAL_MINUTES_WHEN_UNSET: u16 = 30;

pub(super) type SlideshowKey = (String, usize);

pub(super) struct Slideshow {
    pub(super) source: Source,
    pub(super) current: Option<String>,
    pub(super) next: Option<String>,
    pub(super) shuffle_rest_of_round: Vec<String>,
    seconds_shown: u32,
}

impl Slideshow {
    fn new(source: Source) -> Slideshow {
        Slideshow { source, current: None, next: None, shuffle_rest_of_round: Vec::new(), seconds_shown: 0 }
    }
}

fn set_edit_keeps_its_picture(show: &Slideshow, source: &Source) -> bool {
    matches!((&show.source, source), (Source::Set(_), Source::Set(_))) && show.current.as_ref().is_some_and(|current| source.holds(current))
}

fn pick_next(show: &mut Slideshow, pictures: Result<Vec<String>, Problem>, shuffle: bool, shuffle_state: &mut u64) {
    show.next = pictures.ok().and_then(|pictures| upcoming_picture(&pictures, show.current.as_deref(), shuffle, &mut show.shuffle_rest_of_round, shuffle_state));
}

impl Backdrop {
    pub(super) fn sync_slideshows(&mut self) {
        let (mut kept, mut fresh, mut pick_next_for) = (HashSet::new(), Vec::new(), Vec::new());
        for want in &self.wants {
            for (ws, wallpaper) in want.wallpapers.iter().enumerate() {
                let Some(source @ (Source::Folder(_) | Source::Set(_))) = wallpaper else { continue };
                let key = (want.screen_id.clone(), ws);
                kept.insert(key.clone());
                match self.slideshows.get_mut(&key) {
                    Some(show) if show.source == *source => {}
                    Some(show) if set_edit_keeps_its_picture(show, source) => {
                        show.source = source.clone();
                        if !show.next.as_ref().is_some_and(|next| source.holds(next)) {
                            pick_next_for.push(key);
                        }
                    }
                    _ => {
                        self.slideshows.insert(key.clone(), Slideshow::new(source.clone()));
                        fresh.push(key);
                    }
                }
            }
        }
        self.drop_slideshows_not_kept(&kept);
        for key in &fresh {
            self.start_over(key);
        }
        for key in &pick_next_for {
            self.pick_next_again(key);
        }
    }

    fn drop_slideshows_not_kept(&mut self, kept: &HashSet<SlideshowKey>) {
        let present: HashSet<&str> = self.wants.iter().map(|want| want.screen_id.as_str()).collect();
        let dropped: Vec<SlideshowKey> = self.slideshows.keys().filter(|key| present.contains(key.0.as_str()) && !kept.contains(*key)).cloned().collect();
        for key in &dropped {
            self.drop_slideshow(key);
        }
    }

    pub(super) fn drop_slideshow(&mut self, key: &SlideshowKey) {
        self.slideshows.remove(key);
        publish_current(key, None);
    }

    pub(super) fn empty_shuffle_rounds(&mut self) {
        self.slideshows.values_mut().for_each(|show| show.shuffle_rest_of_round.clear());
    }

    fn forget_screens_gone_too_long(&mut self) {
        let present: HashSet<&str> = self.wants.iter().map(|want| want.screen_id.as_str()).collect();
        let away: HashSet<String> = self.slideshows.keys().filter(|key| !present.contains(key.0.as_str())).map(|key| key.0.clone()).collect();
        self.missing_checks.retain(|screen_id, _| away.contains(screen_id));
        for screen_id in away {
            let checks = self.missing_checks.entry(screen_id.clone()).or_insert(0);
            *checks += 1;
            if *checks < CHECKS_MISSING_BEFORE_SLIDESHOWS_RESTART {
                continue;
            }
            self.missing_checks.remove(&screen_id);
            let keys: Vec<SlideshowKey> = self.slideshows.keys().filter(|key| key.0 == screen_id).cloned().collect();
            for key in &keys {
                self.drop_slideshow(key);
            }
        }
    }

    fn readable_pictures(&mut self, key: &SlideshowKey) -> Result<Vec<String>, Problem> {
        let Some(source) = self.slideshows.get(key).map(|show| show.source.clone()) else { return Err(Problem::Missing) };
        let listed = list_pictures(&self.folder, &source)?;
        let (readable, unreadable): (Vec<_>, Vec<_>) = listed.into_iter().partition(|(file, stamp)| self.failed_at.get(file) != Some(stamp));
        let unreadable: Vec<String> = unreadable.into_iter().map(|(file, _)| file).collect();
        self.log_unreadable_if_changed(key.1, &source, unreadable);
        match readable.is_empty() {
            true => Err(Problem::Unreadable),
            false => Ok(readable.into_iter().map(|(file, _)| file).collect()),
        }
    }

    fn log_unreadable_if_changed(&mut self, ws: usize, source: &Source, unreadable: Vec<String>) {
        let name = source.problem_key();
        if self.unreadable_as_logged.get(&name) == Some(&unreadable) {
            return;
        }
        let count = unreadable.len();
        if count > 0 {
            let what = match (source, count) {
                (Source::Set(_), _) => "of its pictures",
                (_, 1) => "picture in its folder",
                _ => "pictures in its folder",
            };
            warn!("backdrop: wallpaper.ws{}: {count} {what} can't be read, skipped", ws + 1);
        }
        self.unreadable_as_logged.insert(name, unreadable);
    }

    fn slideshow_and_shuffle(&mut self, key: &SlideshowKey) -> Option<(&mut Slideshow, bool, &mut u64)> {
        let show = self.slideshows.get_mut(key)?;
        Some((show, self.look.shuffle, &mut self.shuffle_state))
    }

    fn start_over(&mut self, key: &SlideshowKey) {
        let pictures = self.readable_pictures(key);
        let Some((show, shuffle, shuffle_state)) = self.slideshow_and_shuffle(key) else { return };
        (show.current, show.next, show.seconds_shown) = (None, None, 0);
        show.shuffle_rest_of_round.clear();
        let problem = match pictures {
            Ok(pictures) => {
                show.current = if shuffle { draw_from_shuffle(&mut show.shuffle_rest_of_round, &pictures, None, shuffle_state) } else { pictures.first().cloned() };
                show.next = upcoming_picture(&pictures, show.current.as_deref(), shuffle, &mut show.shuffle_rest_of_round, shuffle_state);
                None
            }
            Err(problem) => Some(problem),
        };
        publish_current(key, show.current.as_ref());
        note_why_it_cant_show(key.1, &show.source, problem);
    }

    fn pick_next_again(&mut self, key: &SlideshowKey) {
        let pictures = self.readable_pictures(key);
        let Some((show, shuffle, shuffle_state)) = self.slideshow_and_shuffle(key) else { return };
        pick_next(show, pictures, shuffle, shuffle_state);
    }

    pub(super) fn tick_slideshows(&mut self) {
        if self.slideshows.is_empty() {
            return;
        }
        self.forget_screens_gone_too_long();
        let idle: Vec<SlideshowKey> = self.slideshows.iter().filter(|(_, show)| show.current.is_none()).map(|(key, _)| key.clone()).collect();
        let mut moved = !idle.is_empty();
        for key in &idle {
            self.start_over(key);
        }
        for index in 0..self.wants.len().min(self.screens.len()) {
            moved |= self.count_a_second_on(index);
        }
        if moved {
            self.drop_unwanted_and_stamp_new();
            self.queue_decode();
            self.show_pictures();
        }
    }

    fn shows_its_picture(&self, hwnd: isize, decoded: Option<Rc<Dib>>) -> bool {
        let painted = PAINTS_BY_WINDOW.with_borrow(|paints| paints.get(&hwnd).map(|paint| paint.picture.clone()));
        self.status == Status::Shown && painted.zip(decoded).is_some_and(|(painted, decoded)| Rc::ptr_eq(&painted, &decoded))
    }

    fn count_a_second_on(&mut self, index: usize) -> bool {
        let want = &self.wants[index];
        let (key, size) = ((want.screen_id.clone(), want.shown_ws), size_px(&want.screen_rect_px));
        let limit_seconds = u32::from(want.interval_minutes.get(want.shown_ws).copied().unwrap_or(INTERVAL_MINUTES_WHEN_UNSET)) * 60;
        let (hwnd, fading) = (self.screens[index].hwnd.0 as isize, self.screens[index].fade.is_some());
        let Some(show) = self.slideshows.get(&key) else { return false };
        let Some(current) = &show.current else { return false };
        let decoded = |file: &String| self.pictures.get(&(file.clone(), size)).map(|(_, dib)| dib.clone());
        if !self.shows_its_picture(hwnd, decoded(current)) {
            return false;
        }
        let next_ready = show.next.as_ref().map(|next| decoded(next).is_some());
        let show = self.slideshows.get_mut(&key).expect("read above");
        show.seconds_shown += 1;
        let due = show.seconds_shown >= limit_seconds && !fading;
        if !due {
            return false;
        }
        match next_ready {
            Some(true) => {
                (show.current, show.seconds_shown) = (show.next.take(), 0);
                publish_current(&key, show.current.as_ref());
                self.next_change_is_a_slide.insert(hwnd);
                self.pick_next_again(&key);
                true
            }
            Some(false) => false,
            None => {
                self.look_for_more_pictures(&key);
                true
            }
        }
    }

    fn look_for_more_pictures(&mut self, key: &SlideshowKey) {
        self.pick_next_again(key);
        if let Some(show) = self.slideshows.get_mut(key).filter(|show| show.next.is_none()) {
            show.seconds_shown = 0;
        }
    }

    pub(super) fn picture_failed(&mut self, file: &str) {
        let keys: Vec<SlideshowKey> = self.slideshows.iter().filter(|(_, show)| show.current.as_deref() == Some(file) || show.next.as_deref() == Some(file)).map(|(key, _)| key.clone()).collect();
        for key in &keys {
            let pictures = self.readable_pictures(key);
            let Some((show, shuffle, shuffle_state)) = self.slideshow_and_shuffle(key) else { continue };
            if show.current.as_deref() != Some(file) {
                pick_next(show, pictures, shuffle, shuffle_state);
                continue;
            }
            show.seconds_shown = 0;
            let problem = match pictures {
                Ok(pictures) => {
                    show.current = if shuffle { draw_from_shuffle(&mut show.shuffle_rest_of_round, &pictures, Some(file), shuffle_state) } else { after_by_name(&pictures, file) };
                    show.next = upcoming_picture(&pictures, show.current.as_deref(), shuffle, &mut show.shuffle_rest_of_round, shuffle_state);
                    None
                }
                Err(problem) => {
                    (show.current, show.next) = (None, None);
                    Some(problem)
                }
            };
            publish_current(key, show.current.as_ref());
            note_why_it_cant_show(key.1, &show.source, problem);
        }
        if !keys.is_empty() {
            self.drop_unwanted_and_stamp_new();
        }
    }
}

fn publish_current(key: &SlideshowKey, current: Option<&String>) {
    let mut all = SLIDESHOW_PICTURE_NOW.lock().unwrap_or_else(|e| e.into_inner());
    let changed = match current {
        Some(current) => all.insert(key.clone(), current.clone()).as_ref() != Some(current),
        None => all.remove(key).is_some(),
    };
    if changed {
        SLIDESHOW_PICTURES_MOVED.fetch_add(1, Ordering::Relaxed);
    }
}

fn note_why_it_cant_show(ws_index: usize, source: &Source, problem: Option<Problem>) {
    let name = source.problem_key();
    if crate::wallpaper::problem(&name) == problem {
        return;
    }
    let ws_number = ws_index + 1;
    let is_set = matches!(source, Source::Set(_));
    match (problem, is_set) {
        (None, _) => {}
        (Some(Problem::Missing), false) => warn!("backdrop: the folder for wallpaper.ws{ws_number} is not in the wallpapers folder, that workspace shows your Windows wallpaper"),
        (Some(Problem::Missing), true) => warn!("backdrop: none of the pictures for wallpaper.ws{ws_number} are in the wallpapers folder, that workspace shows your Windows wallpaper"),
        (Some(Problem::Unreadable), true) => warn!("backdrop: none of the pictures for wallpaper.ws{ws_number} can be read, that workspace shows your Windows wallpaper"),
        (Some(other), _) => warn!("backdrop: the folder for wallpaper.ws{ws_number} has {}, that workspace shows your Windows wallpaper", match other {
            Problem::Empty => "no pictures in it",
            _ => "no picture that can be read",
        }),
    }
    crate::wallpaper::set_problem(&name, problem);
}

fn list_pictures(folder: &std::path::Path, source: &Source) -> Result<Vec<(String, ModifiedOrMissing)>, Problem> {
    let mut listed: Vec<(String, ModifiedOrMissing)> = match source {
        Source::Picture(_) => Vec::new(),
        Source::Folder(subfolder) => {
            let entries = std::fs::read_dir(folder.join(subfolder)).map_err(|_| Problem::Missing)?;
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().into_string().ok().filter(|name| crate::settings::parse::is_picture_name(name))?;
                    let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
                    Some((format!("{subfolder}\\{name}"), meta.modified().ok()))
                })
                .collect()
        }
        Source::Set(files) => files
            .iter()
            .filter_map(|file| {
                let meta = std::fs::metadata(folder.join(file)).ok().filter(std::fs::Metadata::is_file)?;
                Some((file.clone(), meta.modified().ok()))
            })
            .collect(),
    };
    if listed.is_empty() {
        return Err(if matches!(source, Source::Folder(_)) { Problem::Empty } else { Problem::Missing });
    }
    listed.sort_by(|a, b| name_order(&a.0, &b.0));
    Ok(listed)
}

fn after_by_name(pictures: &[String], current: &str) -> Option<String> {
    pictures.iter().find(|picture| name_order(picture, current).is_gt()).or(pictures.first()).cloned()
}

fn upcoming_picture(pictures: &[String], current: Option<&str>, shuffle: bool, shuffle_rest_of_round: &mut Vec<String>, shuffle_state: &mut u64) -> Option<String> {
    let current = current?;
    if !pictures.iter().any(|picture| picture != current) {
        return None;
    }
    if !shuffle {
        return after_by_name(pictures, current);
    }
    match draw_from_shuffle(shuffle_rest_of_round, pictures, Some(current), shuffle_state)? {
        drawn if drawn == current => draw_from_shuffle(shuffle_rest_of_round, pictures, Some(current), shuffle_state),
        drawn => Some(drawn),
    }
}

fn draw_from_shuffle(rest_of_round: &mut Vec<String>, pictures: &[String], current: Option<&str>, shuffle_state: &mut u64) -> Option<String> {
    rest_of_round.retain(|picture| pictures.contains(picture));
    if rest_of_round.is_empty() {
        *rest_of_round = pictures.to_vec();
        for index in (1..rest_of_round.len()).rev() {
            rest_of_round.swap(index, (xorshift(shuffle_state) % (index as u64 + 1)) as usize);
        }
        if rest_of_round.len() >= 2 && current.is_some_and(|current| rest_of_round[0] == current) {
            let other = 1 + (xorshift(shuffle_state) % (rest_of_round.len() as u64 - 1)) as usize;
            rest_of_round.swap(0, other);
        }
    }
    (!rest_of_round.is_empty()).then(|| rest_of_round.remove(0))
}

fn xorshift(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[cfg(test)]
mod tests;
