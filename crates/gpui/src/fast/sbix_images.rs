//! Which glyphs of an `sbix` table have a color image, read without the images.
//!
//! A face's color glyphs are found when it is first used. Upstream asks ttf-parser for
//! each glyph's image, which reads the header at the start of it. Apple Color Emoji holds
//! about 190 MB of images, so that touches pages all over the file: with none of them in
//! the disk cache, the first emoji laid out stopped the UI thread for over a second. A
//! strike's glyph offsets already say which glyphs have an image, and lie together at its
//! start.

/// The bytes a glyph's image has before its data: two origin offsets and its type.
const IMAGE_HEADER: u32 = 8;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// The glyphs with a color image in the largest strike of the table `sbix` of a face of
/// `glyphs` glyphs, in ascending order. `None` leaves each glyph to be asked for its
/// image: the table can't be read, or its images aren't PNG. Only the first image's type
/// is read: a strike's images are of one type, but for those that name another glyph to
/// draw (`dupe`, and Apple's `flip`, mirrored), which are in color as it is.
pub(crate) fn color_images(sbix: &[u8], glyphs: u16) -> Option<Vec<u16>> {
    let strikes = u32_at(sbix, 4)?;
    let mut largest: Option<(u16, &[u8])> = None;
    for ix in 0..usize::try_from(strikes).ok()? {
        let offset = u32_at(sbix, ix.checked_mul(4)?.checked_add(8)?)?;
        let strike = sbix.get(usize::try_from(offset).ok()?..)?;
        let ppem = u16_at(strike, 0)?;
        if largest.is_none_or(|(most, _)| ppem > most) {
            largest = Some((ppem, strike));
        }
    }
    let (_, strike) = largest?;
    let offset = |glyph: usize| u32_at(strike, 4 + glyph * 4);

    let mut images = Vec::new();
    for glyph in 0..glyphs {
        let start = offset(glyph.into())?;
        let length = offset(usize::from(glyph) + 1)?.checked_sub(start)?;
        if length <= IMAGE_HEADER {
            continue;
        }
        if images.is_empty() {
            let kind = usize::try_from(start).ok()?.checked_add(4)?;
            if strike.get(kind..kind.checked_add(4)?)? != b"png " {
                return None;
            }
        }
        images.push(glyph);
    }
    Some(images)
}

#[cfg(test)]
mod tests {
    use super::color_images;

    /// A table with one strike for each of `strikes`: its size, and each glyph's image.
    fn sbix(strikes: &[(u16, &[&[u8]])]) -> Vec<u8> {
        let mut table = vec![0, 1, 0, 1];
        table.extend((strikes.len() as u32).to_be_bytes());
        let mut at = 8 + strikes.len() as u32 * 4;
        let mut bodies = Vec::new();
        for (ppem, images) in strikes {
            table.extend(at.to_be_bytes());
            let mut strike = ppem.to_be_bytes().to_vec();
            strike.extend(72u16.to_be_bytes());
            let mut start = 4 + (images.len() as u32 + 1) * 4;
            strike.extend(start.to_be_bytes());
            for image in *images {
                start += image.len() as u32;
                strike.extend(start.to_be_bytes());
            }
            strike.extend(images.concat());
            at += strike.len() as u32;
            bodies.extend(strike);
        }
        table.extend(bodies);
        table
    }

    const PNG: &[u8] = b"\0\0\0\0png image";
    const NONE: &[u8] = b"";

    #[test]
    fn the_glyphs_with_an_image_in_the_largest_strike_are_found() {
        let table = sbix(&[
            (20, &[PNG, PNG, PNG]),
            (160, &[NONE, PNG, PNG]),
            (40, &[NONE; 3]),
        ]);
        assert_eq!(color_images(&table, 3), Some(vec![1, 2]));
    }

    #[test]
    fn a_table_that_needs_its_images_read_is_left_to_the_caller() {
        let jpeg: &[u8] = b"\0\0\0\0jpg image";
        assert_eq!(color_images(&sbix(&[(20, &[jpeg])]), 1), None);
        let table = sbix(&[(20, &[PNG, PNG])]);
        assert_eq!(color_images(&table, 9), None, "more glyphs than offsets");
        assert_eq!(color_images(&table[..14], 2), None, "cut short");
        assert_eq!(color_images(&[], 1), None);
    }

    /// Every glyph ttf-parser finds an image for, and those that mirror another's: Apple
    /// Color Emoji's `flip` images, which name a glyph and which ttf-parser doesn't read.
    #[cfg(target_os = "macos")]
    #[test]
    fn apple_color_emoji_has_the_images_its_glyphs_do() {
        let data = std::fs::read("/System/Library/Fonts/Apple Color Emoji.ttc").unwrap();
        let face = ttf_parser::Face::parse(&data, 0).unwrap();
        let sbix = face
            .raw_face()
            .table(ttf_parser::Tag::from_bytes(b"sbix"))
            .unwrap();
        let glyphs = face.number_of_glyphs();
        let found = color_images(sbix, glyphs).unwrap();
        let (read, mirrored): (Vec<u16>, Vec<u16>) = found.iter().partition(|glyph| {
            face.glyph_raster_image(ttf_parser::GlyphId(**glyph), u16::MAX)
                .is_some()
        });
        assert!(read.len() > 1000, "{} glyphs have an image", read.len());
        assert!(
            mirrored.len() * 10 < read.len(),
            "{} glyphs mirror another's",
            mirrored.len()
        );
        for glyph in (0..glyphs).filter(|glyph| found.binary_search(glyph).is_err()) {
            let image = face.glyph_raster_image(ttf_parser::GlyphId(glyph), u16::MAX);
            assert!(image.is_none(), "glyph {glyph} has an image");
        }
    }
}
