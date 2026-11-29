//! Embedded assets: fonts and icons ship inside the binary.

use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct Assets;

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../../../kit/assets/fonts/Geist-Regular.ttf"),
    include_bytes!("../../../../kit/assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../../../../kit/assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistMono-Regular.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistMono-Medium.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistMono-Bold.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistMono-Italic.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistMono-BoldItalic.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistSerif-Regular.ttf"),
    include_bytes!("../../../../kit/assets/fonts/GeistSerif-Square.ttf"),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(crate::ui::icons::svg_for(path).map(|s| Cow::Borrowed(s.as_bytes())))
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
