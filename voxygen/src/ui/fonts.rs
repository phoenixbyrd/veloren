use crate::ui::ice::RawFont;
use common::assets::{self, AssetExt};

pub struct Font {
    metadata: i18n::Font,
    pub conrod_id: conrod_core::text::font::Id,
}

impl Font {
    fn new(font: &i18n::Font, ui: &mut crate::ui::Ui) -> Result<Self, assets::Error> {
        let raw_font = RawFont::load(&font.asset_key)?.cloned();

        Ok(Self {
            metadata: font.clone(),
            conrod_id: ui.new_font(raw_font),
        })
    }

    /// Scale input size to final UI size
    pub fn scale(&self, value: u32) -> u32 {
        let base = self.metadata.scale(value);
        #[cfg(target_os = "android")]
        {
            (base as f32 * crate::ui::responsive::text_scale()).round().max(1.0) as u32
        }
        #[cfg(not(target_os = "android"))]
        {
            base
        }
    }
}

macro_rules! conrod_fonts {
    ($([ $( $name:ident$(,)? )* ])*) => {
        $(
            pub struct Fonts {
                $(pub $name: Font,)*
            }

            impl Fonts {
                // TODO: test that no additional fonts are present
                pub fn load(fonts: &i18n::Fonts, ui: &mut crate::ui::Ui) -> Result<Self, assets::Error> {
                    Ok(Self {
                        $( $name: Font::new(fonts.get(stringify!($name)).unwrap(), ui)?, )*
                    })
                }
            }
        )*
    };
}

conrod_fonts! {
    [universal, alkhemi, cyri]
}

pub struct IcedFont {
    metadata: i18n::Font,
    pub id: crate::ui::ice::FontId,
}

impl IcedFont {
    fn new(font: &i18n::Font, ui: &mut crate::ui::ice::IcedUi) -> Result<Self, assets::Error> {
        let raw_font = RawFont::load(&font.asset_key)?.cloned();

        Ok(Self {
            metadata: font.clone(),
            id: ui.add_font(raw_font),
        })
    }

    /// Scale input size to final UI size
    /// TODO: change metadata to use u16
    pub fn scale(&self, value: u16) -> u16 {
        let base = self.metadata.scale(value as u32);
        #[cfg(target_os = "android")]
        {
            (base as f32 * crate::ui::responsive::text_scale()).round().max(1.0) as u16
        }
        #[cfg(not(target_os = "android"))]
        {
            base as u16
        }
    }
}

macro_rules! iced_fonts {
    ($([ $( $name:ident$(,)? )* ])*) => {
        $(
            pub struct IcedFonts {
                $(pub $name: IcedFont,)*
            }

            impl IcedFonts {
                pub fn load(fonts: &i18n::Fonts, ui: &mut crate::ui::ice::IcedUi) -> Result<Self, assets::Error> {
                    Ok(Self {
                        $( $name: IcedFont::new(fonts.get(stringify!($name)).unwrap(), ui)?, )*
                    })
                }
            }
        )*
    };
}

iced_fonts! {
    [universal, alkhemi, cyri]
}

#[cfg(test)]
mod tests {
    use super::*;
    use conrod_core::text::Font as ConrodFont;
    use glyph_brush::ab_glyph::FontArc as GlyphFont;

    #[test]
    fn test_font_manifests() {
        let lang_list = i18n::list_localizations();
        for meta in lang_list {
            let lang = i18n::LocalizationHandle::load_expect(&meta.language_identifier);
            let lang = lang.read();
            let fonts = lang.fonts();

            // conrod check
            for font in fonts.values() {
                let raw_font = RawFont::load(&font.asset_key).unwrap().cloned();
                let _ = ConrodFont::from_bytes(raw_font.0).unwrap();
            }

            // iced check
            for font in fonts.values() {
                let raw_font = RawFont::load(&font.asset_key).unwrap().cloned();
                let _ = GlyphFont::try_from_vec(raw_font.0).unwrap();
            }
        }
    }
}
