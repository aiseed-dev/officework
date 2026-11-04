//! The file type of a picture, from its first bytes.
//!
//! Every writer (docx, odt, xlsx, ods) names a picture's package part and declares its
//! content type from this one table, so that a picture in a format the file type can hold is
//! never written as another format.

/// A picture format: the extension of its part and its media type
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageFormat {
    /// Extension of the part in a package, without the dot (`jpeg` for a JPEG)
    pub ext: &'static str,
    /// The media type an OOXML package and an ODF manifest declare for the part
    pub mime: &'static str,
}

pub const PNG: ImageFormat = ImageFormat { ext: "png", mime: "image/png" };
pub const JPEG: ImageFormat = ImageFormat { ext: "jpeg", mime: "image/jpeg" };
pub const GIF: ImageFormat = ImageFormat { ext: "gif", mime: "image/gif" };
pub const BMP: ImageFormat = ImageFormat { ext: "bmp", mime: "image/bmp" };
pub const TIFF: ImageFormat = ImageFormat { ext: "tiff", mime: "image/tiff" };
pub const SVG: ImageFormat = ImageFormat { ext: "svg", mime: "image/svg+xml" };
/// Enhanced Metafile (MS-EMF); Office declares it as `image/x-emf`
pub const EMF: ImageFormat = ImageFormat { ext: "emf", mime: "image/x-emf" };
/// Windows Metafile (MS-WMF); Office declares it as `image/x-wmf`
pub const WMF: ImageFormat = ImageFormat { ext: "wmf", mime: "image/x-wmf" };
pub const WEBP: ImageFormat = ImageFormat { ext: "webp", mime: "image/webp" };

/// Every format that is known
pub const ALL: [ImageFormat; 9] = [PNG, JPEG, GIF, BMP, TIFF, SVG, EMF, WMF, WEBP];

/// The format of a picture, or `None` when its first bytes are none of the known ones
pub fn image_format(b: &[u8]) -> Option<ImageFormat> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) || b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(PNG)
    } else if b.starts_with(&[0xFF, 0xD8]) {
        Some(JPEG)
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") || b.starts_with(b"GIF8") {
        Some(GIF)
    } else if b.starts_with(&[b'I', b'I', 0x2A, 0x00]) || b.starts_with(&[b'M', b'M', 0x00, 0x2A]) {
        Some(TIFF)
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(WEBP)
    } else if b.len() >= 44 && b[0..4] == [1, 0, 0, 0] && &b[40..44] == b" EMF" {
        // EMR_HEADER (record type 1) with the signature " EMF" at offset 40
        Some(EMF)
    } else if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) || b.starts_with(&[0x01, 0x00, 0x09, 0x00]) || b.starts_with(&[0x02, 0x00, 0x09, 0x00]) {
        // A placeable metafile, or the header of a plain one (type, header size 9 words)
        Some(WMF)
    } else if b.len() >= 14 && b.starts_with(b"BM") && b[6..10] == [0, 0, 0, 0] {
        Some(BMP)
    } else if is_svg(b) {
        Some(SVG)
    } else {
        None
    }
}

/// Whether the bytes are an SVG document: `<svg` at the start (after a byte order mark and
/// white space), or an XML declaration, a doctype or comments and then `<svg` near the start
pub fn is_svg(b: &[u8]) -> bool {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    let start = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
    let b = &b[start..];
    if b.starts_with(b"<svg") {
        return true;
    }
    (b.starts_with(b"<?xml") || b.starts_with(b"<!DOCTYPE") || b.starts_with(b"<!--")) && b.windows(4).take(2048).any(|w| w == b"<svg")
}

/// A transparent 1x1 PNG. A docx holds an SVG picture beside a raster picture that older
/// readers draw (`asvg:svgBlip` extends an `a:blip` that names a raster part); a picture that
/// has only the SVG gets this one.
pub const BLANK_PNG: [u8; 68] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78,
    0x9c, 0x63, 0x60, 0x00, 0x02, 0x00, 0x00, 0x05, 0x00, 0x01, 0x7a, 0x5e, 0xab, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn emf() -> Vec<u8> {
        let mut v = vec![0u8; 88];
        v[0] = 1;
        v[40..44].copy_from_slice(b" EMF");
        v
    }

    #[test]
    fn every_format_is_known_by_its_first_bytes() {
        assert_eq!(image_format(&BLANK_PNG), Some(PNG));
        assert_eq!(image_format(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some(JPEG));
        assert_eq!(image_format(b"GIF89a\x01\x00"), Some(GIF));
        assert_eq!(image_format(b"II*\x00\x08\x00\x00\x00"), Some(TIFF));
        assert_eq!(image_format(b"MM\x00*\x00\x00\x00\x08"), Some(TIFF));
        assert_eq!(image_format(b"RIFF\x10\x00\x00\x00WEBPVP8 "), Some(WEBP));
        assert_eq!(image_format(&emf()), Some(EMF));
        assert_eq!(image_format(&[0xD7, 0xCD, 0xC6, 0x9A, 0, 0, 0, 0]), Some(WMF));
        assert_eq!(image_format(&[0x01, 0x00, 0x09, 0x00, 0x00, 0x03]), Some(WMF));
        let mut bmp = b"BM".to_vec();
        bmp.extend_from_slice(&[0x36, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x28, 0, 0, 0]);
        assert_eq!(image_format(&bmp), Some(BMP));
        assert_eq!(image_format(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), Some(SVG));
        assert_eq!(image_format(b"\xEF\xBB\xBF\n <?xml version=\"1.0\"?>\n<!-- x --><svg/>"), Some(SVG));
        assert_eq!(image_format(b"<?xml version=\"1.0\"?><html/>"), None);
        assert_eq!(image_format(b"plain"), None);
    }
}
