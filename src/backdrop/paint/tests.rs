use super::*;

#[test]
fn the_dim_layer_leaves_each_channel_the_share_you_chose_so_40_percent_leaves_white_at_60() {
    assert_eq!((dim_alpha(0), dim_alpha(40), dim_alpha(80)), (0, 102, 204));
    for dim in 0..=80u8 {
        let white = 255 * (255 - dim_alpha(dim) as u32) / 255;
        let promised = 255 * (100 - dim as u32) / 100;
        assert!(white.abs_diff(promised) <= 1, "dim {dim}: {white} vs {promised}");
    }
}
