fn main() {
    let version_baked_into_this_script_so_a_bump_rebuilds_it = env!("CARGO_PKG_VERSION");
    embed_icon_and_version_card(version_baked_into_this_script_so_a_bump_rebuilds_it);
}

fn embed_icon_and_version_card(version: &str) {
    let mut parts = version.split(['.', '-']);
    let mut next = || parts.next().unwrap_or("0").to_owned();
    let macros = [
        format!("VER_MAJOR={}", next()),
        format!("VER_MINOR={}", next()),
        format!("VER_PATCH={}", next()),
        format!("VER_TEXT=\"{version}\""),
    ];
    embed_resource::compile("res/des-k.rc", &macros).manifest_required().unwrap();
}
