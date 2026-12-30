use super::*;

pub(super) struct LivePreview(isize);

impl Drop for LivePreview {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        unsafe { let _ = DwmUnregisterThumbnail(self.0); }
    }
}

impl LivePreview {
    pub(super) fn set_opacity(&self, opacity: u8) {
        self.update(&DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_OPACITY, opacity, ..Default::default() });
    }

    pub(super) fn draw_whole_into(&self, rect: RECT) {
        self.update(&DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION, rcDestination: rect, ..Default::default() });
    }

    fn update(&self, properties: &DWM_THUMBNAIL_PROPERTIES) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { let _ = DwmUpdateThumbnailProperties(self.0, properties); }
    }
}

pub(super) struct Slot {
    pub(super) hwnd: HWND,
    pub(super) rect: RECT,
    pub(super) title: String,
    pub(super) icon: HICON,
    pub(super) pinned: bool,
    pub(super) shown_as_card: bool,
    pub(super) preview: Option<LivePreview>,
}

pub(super) struct Tile {
    pub(super) rect: RECT,
    pub(super) minis_back_to_front: Vec<Slot>,
    pub(super) name: String,
    pub(super) picture_file: Option<String>,
    pub(super) decoded_picture: Option<Arc<ui::canvas::Picture>>,
}

pub(super) struct Screen {
    pub(super) device: String,
    pub(super) popup: HWND,
    pub(super) monitor_rect: RECT,
    pub(super) scale: f32,
    pub(super) shown: usize,
    pub(super) tiles: Vec<Tile>,
    pub(super) slots: Vec<Slot>,
    pub(super) spread_cell_w: i32,
    pub(super) labels_laid_out_for: Labels,
    pub(super) tile_face: Face,
    pub(super) hover_close_button: HWND,
    pub(super) note: Option<Note>,
    pub(super) first_full_paint_done: bool,
    pub(super) tree: Tree,
    pub(super) marked_by_workspace: Vec<(usize, HWND)>,
}

pub(super) fn inside(rect: &RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

pub(super) fn grow(rect: RECT, by: i32) -> RECT {
    RECT { left: rect.left - by, top: rect.top - by, right: rect.right + by, bottom: rect.bottom + by }
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

pub(super) fn grow_bx((x, y, w, h): Bx, by: f32) -> Bx {
    (x - by, y - by, w + 2.0 * by, h + 2.0 * by)
}

impl Screen {
    pub(super) fn px(&self, dip: f32) -> i32 {
        (dip * self.scale).round() as i32
    }

    pub(super) fn size(&self) -> (i32, i32) {
        (self.monitor_rect.right - self.monitor_rect.left, self.monitor_rect.bottom - self.monitor_rect.top)
    }

    pub(super) fn band_h(&self) -> i32 {
        self.tiles.first().map_or(self.px(TILE_TOP), |tile| tile.rect.bottom) + self.px(TILE_TO_CHIP + CHIP_H + CHIPS_TO_BAND_RULE)
    }

    pub(super) fn spread_area(&self) -> RECT {
        let (w, h) = self.size();
        RECT { left: self.px(MARGIN), top: self.band_h() + self.px(BAND_TO_SPREAD), right: w - self.px(MARGIN), bottom: h - self.px(BAR_ROOM) }
    }

    pub(super) fn tile_size(&self) -> (i32, i32) {
        self.tiles.first().map_or((0, 0), |tile| (tile.rect.right - tile.rect.left, tile.rect.bottom - tile.rect.top))
    }

    pub(super) fn take_cached_faces(&mut self) {
        let size = self.tile_size();
        self.tile_face = wallpaper::cached_face(self.monitor_rect, size).unwrap_or(Face::Color(ui::system_color_rgb(COLOR_DESKTOP)));
        for tile in &mut self.tiles {
            tile.decoded_picture = tile.picture_file.as_deref().and_then(|file| wallpaper::cached_ws(self.monitor_rect, file, size));
        }
    }

    pub(super) fn picture_files(&self) -> Vec<String> {
        let mut files: Vec<String> = self.tiles.iter().filter_map(|tile| tile.picture_file.clone()).collect();
        files.sort();
        files.dedup();
        files
    }

    pub(super) fn lay_out(&mut self, places: &[ws::views::Place]) {
        self.shown = ws::views::active(&self.device);
        self.drop_previews();
        let mine: Vec<&ws::views::Place> = places.iter().filter(|place| place.device == self.device).collect();
        self.lay_out_tiles(&mine);
        self.lay_out_spread(&mine);
        self.take_cached_faces();
    }

    fn lay_out_tiles(&mut self, mine: &[&ws::views::Place]) {
        let (w, h) = self.size();
        let names = ws::views::names(&self.device);
        let id = ws::views::id(&self.device);
        let settings = settings::get();
        for (i, rect) in tile_strip(w, h, settings.count_for(&id), self.scale).into_iter().enumerate() {
            let in_this_tile = |place: &&&ws::views::Place| if place.pinned { i == self.shown } else { place.workspace == i };
            let minis_back_to_front = mine.iter().rev().filter(in_this_tile).filter_map(|place| self.mini_in_tile(rect, place)).collect();
            let picture_file = tile_picture_file(&settings, &id, i);
            self.tiles.push(Tile { rect, minis_back_to_front, name: names.get(i).cloned().unwrap_or_default(), picture_file, decoded_picture: None });
        }
    }

    fn lay_out_spread(&mut self, mine: &[&ws::views::Place]) {
        let labels = settings::get().overview_labels;
        self.labels_laid_out_for = labels;
        let label_band = if labels == Labels::None { 0 } else { self.px(LABEL_BAND) };
        let on_screen: Vec<&ws::views::Place> = mine.iter().filter(|place| place.on_screen).copied().collect();
        let real_rects: Vec<RECT> = on_screen.iter().map(|place| ws::screens::real_rect(place.hwnd)).collect();
        let (rects, cell_w) = spread(self.spread_area(), &real_rects, self.px(SLOT_GAP), label_band);
        self.spread_cell_w = cell_w;
        self.slots = on_screen
            .into_iter()
            .zip(rects)
            .map(|(place, rect)| {
                let preview = live_preview(self.popup, place.hwnd, rect, rect);
                let shown_as_card = preview.is_none();
                let icon = if shown_as_card || labels == Labels::Always { finder::names::icon(place.hwnd) } else { HICON::default() };
                Slot { hwnd: place.hwnd, rect, title: ws::views::title(place.hwnd), icon, pinned: place.pinned, shown_as_card, preview }
            })
            .collect();
    }

    fn mini_in_tile(&self, tile: RECT, place: &ws::views::Place) -> Option<Slot> {
        let window = place.hwnd;
        let full = place_in(ws::screens::real_rect(window), self.monitor_rect, tile);
        let rect = intersect(full, tile)?;
        let preview = live_preview(self.popup, window, full, rect);
        let shown_as_card = preview.is_none();
        let icon = if shown_as_card { finder::names::icon(window) } else { HICON::default() };
        Some(Slot { hwnd: window, rect, title: String::new(), icon, pinned: place.pinned, shown_as_card, preview })
    }

    pub(super) fn drop_previews(&mut self) {
        self.tiles.clear();
        self.slots.clear();
    }

    pub(super) fn hit(&self, point: POINT) -> Hit {
        if let Some(slot) = self.slots.iter().find(|slot| inside(&slot.rect, point)) {
            return Hit::SpreadWindow(slot.hwnd);
        }
        let Some(tile) = self.tile_at(point) else { return Hit::Background };
        match self.tiles[tile].minis_back_to_front.iter().rev().find(|mini| inside(&mini.rect, point)) {
            Some(mini) => Hit::Mini { tile, window: mini.hwnd },
            None => Hit::Tile(tile),
        }
    }

    pub(super) fn tile_at(&self, point: POINT) -> Option<usize> {
        let number_and_name_below = self.px(TILE_TO_CHIP + CHIP_H);
        self.tiles.iter().position(|tile| inside(&RECT { bottom: tile.rect.bottom + number_and_name_below, ..tile.rect }, point))
    }

    pub(super) fn gap_at(&self, point: POINT) -> Option<usize> {
        let over_band = point.y < self.band_h();
        over_band.then(|| self.tiles.iter().filter(|tile| center(&tile.rect).0 < point.x).count())
    }

    pub(super) fn gap_mark(&self, gap: usize) -> Option<RECT> {
        let (first, half_gap) = (self.tiles.first()?.rect, self.px(TILE_GAP) / 2);
        let middle = match gap.checked_sub(1) {
            Some(before) => self.tiles.get(before)?.rect.right + half_gap,
            None => first.left - half_gap,
        };
        let left = middle - self.px(GAP_MARK_W) / 2;
        Some(RECT { left, top: first.top - self.px(GAP_MARK_ABOVE_TILE), right: left + self.px(GAP_MARK_W), bottom: first.bottom + self.px(GAP_MARK_BELOW_TILE) })
    }

    pub(super) fn drop_target(&self, point: POINT) -> Option<usize> {
        self.tile_at(point).or_else(|| inside(&self.spread_area(), point).then_some(self.shown))
    }

    pub(super) fn top_left_window(&self) -> Option<HWND> {
        top_left(&self.slot_rects()).map(|i| self.slots[i].hwnd)
    }

    pub(super) fn slot_rects(&self) -> Vec<RECT> {
        self.slots.iter().map(|slot| slot.rect).collect()
    }

    pub(super) fn label_rect(&self, slot: &Slot, labels_always: bool) -> RECT {
        let (left, right) = if labels_always {
            (slot.rect.left, slot.rect.right)
        } else {
            let middle = (slot.rect.left + slot.rect.right) / 2;
            (middle - self.spread_cell_w / 2, middle + self.spread_cell_w / 2)
        };
        RECT { left, top: slot.rect.bottom, right, bottom: slot.rect.bottom + self.px(LABEL_BAND) }
    }

    pub(super) fn ring_and_label_rect(&self, window: HWND) -> Option<RECT> {
        let slot = self.slots.iter().find(|slot| slot.hwnd == window)?;
        Some(union(grow(slot.rect, self.px(RING_GAP + RING_WIDTH) + 1), self.label_rect(slot, false)))
    }

    pub(super) fn tile_ring(&self, i: usize) -> Option<RECT> {
        Some(grow(self.tiles.get(i)?.rect, self.px(TILE_RING_GAP + HIGH_CONTRAST_AIM_RING) + 1))
    }

    pub(super) fn bar_strip(&self) -> RECT {
        let (w, h) = self.size();
        RECT { left: 0, top: h - self.px(BAR_ROOM + SHADOW_BLUR), right: w, bottom: h }
    }

    pub(super) fn spread_aim_ring_sides(&self) -> [RECT; 4] {
        let outer = grow(self.spread_area(), self.px(SPREAD_AIM_RING_OUT + RING_WIDTH) + 1);
        let thickness = self.px(RING_WIDTH) + 2;
        [
            RECT { bottom: outer.top + thickness, ..outer },
            RECT { top: outer.bottom - thickness, ..outer },
            RECT { right: outer.left + thickness, ..outer },
            RECT { left: outer.right - thickness, ..outer },
        ]
    }

    pub(super) fn all_previews(&self) -> impl Iterator<Item = &Slot> {
        self.slots.iter().chain(self.tiles.iter().flat_map(|tile| &tile.minis_back_to_front))
    }

    pub(super) fn previews_by_workspace(&self) -> impl Iterator<Item = (usize, &Slot)> {
        let in_tiles = self.tiles.iter().enumerate().flat_map(|(workspace, tile)| tile.minis_back_to_front.iter().map(move |mini| (workspace, mini)));
        self.slots.iter().map(|slot| (self.shown, slot)).chain(in_tiles)
    }

    pub(super) fn close_button_spot(&self, window: HWND) -> Option<POINT> {
        let rect = self.slots.iter().find(|slot| slot.hwnd == window)?.rect;
        let (side, inset) = (self.px(CLOSE_BUTTON), self.px(CLOSE_INSET_FROM_CORNER));
        let room = rect.right - rect.left >= side + 2 * inset && rect.bottom - rect.top >= side + 2 * inset;
        room.then(|| POINT { x: self.monitor_rect.left + rect.right - inset - side, y: self.monitor_rect.top + rect.top + inset })
    }

    pub(super) fn narrator_summary(&self) -> String {
        format!("Workspace {} of {} shown, {}", self.shown + 1, self.tiles.len(), windows_count_words(self.slots.len()))
    }

    pub(super) fn narrator_tree(&self, chosen: Option<HWND>, bar: Option<Bar>) -> Node {
        let text = |name: String, rect: RECT| Node { role: UIA_TextControlTypeId, name, rect, ..Node::default() };
        let item = |name: String, rect: RECT, selected: bool| Node { role: UIA_ListItemControlTypeId, name, rect, selected: Some(selected), ..Node::default() };
        let tiles = (self.tiles.iter().enumerate())
            .map(|(i, tile)| {
                item(tile_words(i, tile, i == self.shown), tile.rect, i == self.shown)
            })
            .collect();
        let band = RECT { left: 0, top: 0, right: self.size().0, bottom: self.band_h() };
        let mut kids = vec![Node { role: UIA_ListControlTypeId, name: "Workspaces".into(), rect: band, selected: None, kids: tiles, ..Node::default() }];
        let windows = self.slots.iter().map(|slot| item(window_words(slot, &finder::names::program(slot.hwnd), chosen == Some(slot.hwnd)), slot.rect, chosen == Some(slot.hwnd))).collect();
        kids.push(Node { role: UIA_ListControlTypeId, name: "Windows".into(), rect: self.spread_area(), selected: None, kids: windows, ..Node::default() });
        if self.slots.is_empty() {
            kids.push(text("No windows".into(), self.spread_area()));
        }
        if let Some(bar) = bar {
            kids.push(text(bar_words(self, bar), self.bar_strip()));
        }
        let (w, h) = self.size();
        Node { role: UIA_PaneControlTypeId, name: "Overview".into(), rect: RECT { left: 0, top: 0, right: w, bottom: h }, selected: None, kids, ..Node::default() }
    }
}

fn tile_words(i: usize, tile: &Tile, shown: bool) -> String {
    let name = if tile.name.is_empty() { String::new() } else { format!(", {}", tile.name) };
    let how = if shown { "shown" } else { "not shown" };
    format!("Workspace {}{name}, {how}, {}", i + 1, windows_count_words(tile.minis_back_to_front.len()))
}

fn windows_count_words(n: usize) -> String {
    match n {
        0 => "no windows".into(),
        1 => "1 window".into(),
        n => format!("{n} windows"),
    }
}

pub(super) fn window_words(slot: &Slot, program: &str, chosen: bool) -> String {
    let mut words = slot.title.clone();
    if !program.is_empty() {
        words += &format!(", {program}");
    }
    if slot.pinned {
        words += ", pinned";
    }
    if chosen {
        words += ", chosen";
    }
    words
}

pub(super) fn bar_words(screen: &Screen, bar: Bar) -> String {
    match bar {
        Bar::Keys => format!("Enter, go to. Drag, move. 1 to {}, show workspace. Ctrl W, close window. Esc, cancel.", screen.tiles.len()),
        Bar::Drag => "Drop on a workspace. Esc, cancel.".into(),
        Bar::DragWorkspace => "Drop between workspaces, on any screen. Esc, cancel.".into(),
        Bar::Note(note) => {
            let NoteWords { line, under, .. } = note.words();
            format!("{line}. {under}")
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.slots.clear();
        self.tiles.clear();
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = DestroyWindow(self.hover_close_button); }
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = DestroyWindow(self.popup); }
    }
}

pub(super) enum Hit {
    SpreadWindow(HWND),
    Mini { tile: usize, window: HWND },
    Tile(usize),
    Background,
}

pub(super) fn tile_strip(w: i32, h: i32, count: usize, scale: f32) -> Vec<RECT> {
    let px = |dip: f32| (dip * scale).round() as i32;
    let (n, gap) = (count as i32, px(TILE_GAP));
    let mut tile_h = (h as f32 * TILE_HEIGHT_OF_SCREEN).round() as i32;
    let mut tile_w = (tile_h as i64 * w as i64 / h.max(1) as i64) as i32;
    let room = w - 2 * px(MARGIN);
    if n * tile_w + (n - 1) * gap > room {
        tile_w = (room - (n - 1) * gap) / n;
        tile_h = (tile_w as i64 * h as i64 / w.max(1) as i64) as i32;
    }
    let left = (w - (n * tile_w + (n - 1) * gap)) / 2;
    let top = px(TILE_TOP);
    (0..n).map(|i| RECT { left: left + i * (tile_w + gap), top, right: left + i * (tile_w + gap) + tile_w, bottom: top + tile_h }).collect()
}

pub(super) fn spread(area: RECT, reals: &[RECT], gap: i32, label_band: i32) -> (Vec<RECT>, i32) {
    let n = reals.len() as i32;
    if n == 0 {
        return (Vec::new(), 0);
    }
    let sizes: Vec<(i32, i32)> = reals.iter().map(|real| (real.right - real.left, real.bottom - real.top)).collect();
    let (area_w, area_h) = (area.right - area.left, area.bottom - area.top);
    let fit = |cell_w: i32, room_h: i32, (w, h): (i32, i32)| (cell_w as f64 / w.max(1) as f64).min(room_h as f64 / h.max(1) as f64).min(1.0);
    let cell_w_room_h_and_columns = |rows: i32| {
        let columns = (n + rows - 1) / rows;
        ((area_w - gap * (columns - 1)) / columns, (area_h - gap * (rows - 1)) / rows - label_band, columns)
    };
    let shown_area = |rows: i32| {
        let (cell_w, room_h, _) = cell_w_room_h_and_columns(rows);
        if cell_w <= 0 || room_h <= 0 {
            return 0.0;
        }
        sizes.iter().map(|&size| fit(cell_w, room_h, size).powi(2) * size.0 as f64 * size.1 as f64).sum::<f64>()
    };
    let mut rows = 1;
    for candidate in 2..=n {
        if shown_area(candidate) > shown_area(rows) {
            rows = candidate;
        }
    }
    let (cell_w, room_h, columns) = cell_w_room_h_and_columns(rows);
    let center = |i: usize| ((reals[i].left + reals[i].right) / 2, (reals[i].top + reals[i].bottom) / 2);
    let mut order: Vec<usize> = (0..reals.len()).collect();
    order.sort_by_key(|&i| center(i).1);
    for row in order.chunks_mut(columns as usize) {
        row.sort_by_key(|&i| center(i).0);
    }
    let mut out = vec![RECT::default(); reals.len()];
    for (k, &i) in order.iter().enumerate() {
        let (row, column) = (k as i32 / columns, k as i32 % columns);
        let in_row = (n - row * columns).min(columns);
        let x = area.left + (area_w - (in_row * cell_w + (in_row - 1) * gap)) / 2 + column * (cell_w + gap);
        let y = area.top + row * (room_h + label_band + gap);
        let scale = fit(cell_w.max(0), room_h.max(0), sizes[i]);
        let (w, h) = ((sizes[i].0 as f64 * scale).round() as i32, (sizes[i].1 as f64 * scale).round() as i32);
        let (left, top) = (x + (cell_w - w) / 2, y + (room_h - h) / 2);
        out[i] = RECT { left, top, right: left + w, bottom: top + h };
    }
    (out, cell_w.max(0))
}

pub(super) fn place_in(real: RECT, screen: RECT, tile: RECT) -> RECT {
    let scale_x = (tile.right - tile.left) as f64 / (screen.right - screen.left).max(1) as f64;
    let scale_y = (tile.bottom - tile.top) as f64 / (screen.bottom - screen.top).max(1) as f64;
    let x = |v: i32| tile.left + ((v - screen.left) as f64 * scale_x).round() as i32;
    let y = |v: i32| tile.top + ((v - screen.top) as f64 * scale_y).round() as i32;
    RECT { left: x(real.left), top: y(real.top), right: x(real.right), bottom: y(real.bottom) }
}

fn center(rect: &RECT) -> (i32, i32) {
    ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)
}

fn reading_order(rects: &[RECT]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| center(&rects[i]).1);
    for row in order.chunk_by_mut(|&a, &b| center(&rects[b]).1 < rects[a].bottom) {
        row.sort_by_key(|&i| center(&rects[i]).0);
    }
    order
}

pub(super) fn top_left(rects: &[RECT]) -> Option<usize> {
    reading_order(rects).first().copied()
}

pub(super) fn tab_step(rects: &[RECT], from: Option<usize>, by: isize) -> Option<usize> {
    let order = reading_order(rects);
    let Some(at) = from.and_then(|from| order.iter().position(|&k| k == from)) else { return order.first().copied() };
    Some(order[(at as isize + by).rem_euclid(order.len() as isize) as usize])
}

pub(super) fn nearest(rects: &[RECT], from: usize, (dx, dy): (i32, i32)) -> Option<usize> {
    let (from_x, from_y) = center(&rects[from]);
    (0..rects.len())
        .filter(|&i| i != from)
        .filter_map(|i| {
            let (x, y) = center(&rects[i]);
            let along = (x - from_x) * dx + (y - from_y) * dy;
            let off_the_line = ((x - from_x) * dy).abs() + ((y - from_y) * dx).abs();
            (along > 0).then_some((along + 2 * off_the_line, i))
        })
        .min()
        .map(|(_, i)| i)
}

pub(super) fn intersect(a: RECT, b: RECT) -> Option<RECT> {
    let rect = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

fn source_part_shown(full: RECT, shown: RECT, source: SIZE) -> RECT {
    let full_w = (full.right - full.left).max(1) as f64;
    let full_h = (full.bottom - full.top).max(1) as f64;
    let x = |v: i32| ((v - full.left) as f64 * source.cx as f64 / full_w).round() as i32;
    let y = |v: i32| ((v - full.top) as f64 * source.cy as f64 / full_h).round() as i32;
    RECT { left: x(shown.left), top: y(shown.top), right: x(shown.right), bottom: y(shown.bottom) }
}

pub(super) fn live_preview(host: HWND, source: HWND, full: RECT, shown: RECT) -> Option<LivePreview> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let preview = LivePreview(unsafe { DwmRegisterThumbnail(host, source) }.inspect_err(|e| warn!("overview: no preview for {}: {e}", ws::views::who(source))).ok()?);
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let size = unsafe { DwmQueryThumbnailSourceSize(preview.0) }.inspect_err(|e| warn!("overview: no preview size for {}: {e}", ws::views::who(source))).ok()?;
    if size.cx <= 0 || size.cy <= 0 {
        warn!("overview: Windows draws nothing for {}, showing a card", ws::views::who(source));
        return None;
    }
    let mut properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: shown,
        fVisible: BOOL(1),
        opacity: 255,
        ..Default::default()
    };
    if shown != full {
        properties.dwFlags |= DWM_TNP_RECTSOURCE;
        properties.rcSource = source_part_shown(full, shown, size);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { DwmUpdateThumbnailProperties(preview.0, &properties) }.inspect_err(|e| warn!("overview: preview for {} not placed: {e}", ws::views::who(source))).ok()?;
    Some(preview)
}

#[cfg(test)]
mod tests;
