use super::*;

#[derive(Clone, Copy)]
pub(crate) enum F {
    Body,
    Bold,
    Small,
    SmallBold,
    Title,
    Mono,
    Number,
    Icon,
    IconSmall,
    Heading,
    IconTiny,
    TinyBold,
    Code,
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Text,
    Display,
    Mono,
    Icons,
    Code,
}

const REGULAR: i32 = 400;
const SEMIBOLD: i32 = 600;

const FACES: [(Face, f32, i32); 13] = [
    (Face::Text, 14.0, REGULAR),
    (Face::Text, 14.0, SEMIBOLD),
    (Face::Text, 12.0, REGULAR),
    (Face::Text, 12.0, SEMIBOLD),
    (Face::Display, 20.0, SEMIBOLD),
    (Face::Mono, 12.0, REGULAR),
    (Face::Display, 36.0, SEMIBOLD),
    (Face::Icons, 16.0, REGULAR),
    (Face::Icons, 12.0, REGULAR),
    (Face::Display, 24.0, SEMIBOLD),
    (Face::Icons, 10.0, REGULAR),
    (Face::Text, 10.0, SEMIBOLD),
    (Face::Code, 14.0, REGULAR),
];

pub(crate) struct Fonts {
    handles: [HFONT; FACES.len()],
    pub(super) widths_px: [RefCell<HashMap<String, i32>>; FACES.len()],
}

thread_local! {
    static HAS_SEGOE_UI_VARIABLE: Cell<Option<bool>> = const { Cell::new(None) };
    static HAS_SEGOE_FLUENT_ICONS: Cell<Option<bool>> = const { Cell::new(None) };
    static FONTS_BY_SCALE: RefCell<HashMap<u32, Rc<Fonts>>> = RefCell::new(HashMap::new());
    static LAST_SIZED: RefCell<Vec<(u32, Rc<Fonts>)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn fonts(scale: f32) -> Rc<Fonts> {
    let key = (scale * 100.0).round() as u32;
    FONTS_BY_SCALE.with_borrow_mut(|by_scale| by_scale.entry(key).or_insert_with(|| Rc::new(Fonts::new(scale))).clone())
}

const SIZED_KEPT: usize = 4;

pub(crate) fn sized(scale: f32) -> Rc<Fonts> {
    let key = (scale * 100.0).round() as u32;
    LAST_SIZED.with_borrow_mut(|kept| {
        if let Some((_, fonts)) = kept.iter().find(|(k, _)| *k == key) {
            return fonts.clone();
        }
        if kept.len() == SIZED_KEPT {
            kept.remove(0);
        }
        let fonts = Rc::new(Fonts::new(scale));
        kept.push((key, fonts.clone()));
        fonts
    })
}

fn family(face: Face, variable: bool) -> &'static str {
    match (variable, face) {
        (_, Face::Mono) => "Consolas",
        (_, Face::Code) => "Cascadia Mono",
        (_, Face::Icons) if has_segoe_fluent_icons() => "Segoe Fluent Icons",
        (_, Face::Icons) => "Segoe MDL2 Assets",

        (true, Face::Display) => "Segoe UI Variable Display",
        (true, _) => "Segoe UI Variable Text",
        (false, _) => "Segoe UI",
    }
}

impl Fonts {
    pub(crate) fn new(scale: f32) -> Fonts {
        let variable = has_segoe_ui_variable();
        let handles = FACES.map(|(face, size, weight)| {
            let family = family(face, variable);
            let family = if weight == SEMIBOLD { format!("{family} Semibold") } else { family.to_string() };
            let quality = if face == Face::Icons { ANTIALIASED_QUALITY } else { CLEARTYPE_QUALITY };
            font_with(PCWSTR(HSTRING::from(family).as_ptr()), size * scale, weight, quality)
        });
        Fonts { handles, widths_px: std::array::from_fn(|_| RefCell::default()) }
    }

    pub(crate) fn get(&self, f: F) -> HFONT {
        self.handles[f as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in self.handles {
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe { let _ = DeleteObject(font.into()); }
        }
    }
}

pub(crate) fn has_segoe_ui_variable() -> bool {
    HAS_SEGOE_UI_VARIABLE.get().unwrap_or_else(|| {
        let has = installed(w!("Segoe UI Variable Text"));
        if !has {
            warn!("fonts: Segoe UI Variable is not installed, des-k uses Segoe UI");
        }
        HAS_SEGOE_UI_VARIABLE.set(Some(has));
        has
    })
}

fn has_segoe_fluent_icons() -> bool {
    HAS_SEGOE_FLUENT_ICONS.get().unwrap_or_else(|| {
        let has = installed(w!("Segoe Fluent Icons"));
        if !has {
            warn!("fonts: Segoe Fluent Icons is not installed, des-k uses Segoe MDL2 Assets");
        }
        HAS_SEGOE_FLUENT_ICONS.set(Some(has));
        has
    })
}

pub(crate) fn font(face: PCWSTR, px: f32, weight: i32) -> HFONT {
    font_with(face, px, weight, CLEARTYPE_QUALITY)
}

fn font_with(face: PCWSTR, px: f32, weight: i32, quality: FONT_QUALITY) -> HFONT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        CreateFontW(
            -(px.round() as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            face,
        )
    }
}

fn installed(face: PCWSTR) -> bool {
    let font = font(face, 14.0, 400);
    let mut name = [0u16; 64];
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let screen = GetDC(None);
        let old = SelectObject(screen, font.into());
        let length = GetTextFaceW(screen, Some(&mut name)).max(1) as usize - 1;
        SelectObject(screen, old);
        ReleaseDC(None, screen);
        let _ = DeleteObject(font.into());
        name[..length] == *face.as_wide()
    }
}
