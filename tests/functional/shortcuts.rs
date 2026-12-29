use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_BACK, VK_ESCAPE, VK_F, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_P, VK_RETURN, VK_RIGHT, VK_TAB, VK_U};

pub const PREVIOUS: [VIRTUAL_KEY; 3] = [VK_LWIN, VK_LCONTROL, VK_LEFT];
pub const NEXT: [VIRTUAL_KEY; 3] = [VK_LWIN, VK_LCONTROL, VK_RIGHT];
pub const SEND_NEXT: [VIRTUAL_KEY; 4] = [VK_LWIN, VK_LCONTROL, VK_LSHIFT, VK_RIGHT];
pub const SEND_NEXT_STAY: [VIRTUAL_KEY; 4] = [VK_LWIN, VK_LCONTROL, VK_LMENU, VK_RIGHT];
pub const BACK: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_BACK];
pub const FINDER: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_F];
pub const OVERVIEW: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_TAB];
pub const ALT_TAB: [VIRTUAL_KEY; 2] = [VK_LMENU, VK_TAB];
pub const PIN: [VIRTUAL_KEY; 3] = [VK_LWIN, VK_LCONTROL, VK_U];
pub const PAUSE_SETTING: &str = "[shortcuts]\npause = [\"Win+Alt+P\"]\n";
pub const PAUSE: [VIRTUAL_KEY; 3] = [VK_LWIN, VK_LMENU, VK_P];
pub const ENTER: [VIRTUAL_KEY; 1] = [VK_RETURN];
pub const ESCAPE: [VIRTUAL_KEY; 1] = [VK_ESCAPE];

pub fn digit(number: u8) -> VIRTUAL_KEY {
    VIRTUAL_KEY(u16::from(b'0' + number))
}

pub fn jump(number: u8) -> [VIRTUAL_KEY; 2] {
    [VK_LWIN, digit(number)]
}

pub fn send_to(number: u8) -> [VIRTUAL_KEY; 3] {
    [VK_LWIN, VK_LSHIFT, digit(number)]
}

pub fn send_to_stay(number: u8) -> [VIRTUAL_KEY; 3] {
    [VK_LWIN, VK_LCONTROL, digit(number)]
}
