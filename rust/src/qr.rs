use crate::hash::parse_official_deck_payload;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::{collections::BTreeMap, io::Cursor};

pub fn deck_payload(bytes: &[u8]) -> Result<String, Box<dyn std::error::Error>> {
    let decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 25_000_000 {
        return Err("QR image dimensions are outside the supported limit".into());
    }
    let gray = DynamicImage::from_decoder(decoder)?.into_luma8();
    let mut unique = BTreeMap::new();
    for scale in [1, 2, 4] {
        let (width, height) = ((w / scale) as usize, (h / scale) as usize);
        if width.min(height) < 21 {
            break;
        }
        for invert in [0, 255] {
            let mut prepared =
                rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
                    gray.get_pixel(x as u32 * scale, y as u32 * scale)[0] ^ invert
                });
            for grid in prepared.detect_grids() {
                if let Ok((_, text)) = grid.decode()
                    && let Ok(deck) = parse_official_deck_payload(&text)
                {
                    unique
                        .entry(deck.source_hash)
                        .or_insert_with(|| text.trim().to_owned());
                }
            }
        }
    }
    match unique.len() {
        0 => Err("QR image contains no supported official constructed deck".into()),
        1 => Ok(unique.pop_first().unwrap().1),
        _ => Err("QR image contains multiple different official decks".into()),
    }
}

#[test]
fn fixture() {
    let data = include_bytes!("../../tests/fixtures/official_deck_qr_international_forest.png");
    let d = parse_official_deck_payload(&deck_payload(data).unwrap()).unwrap();
    assert_eq!(
        d.content_sha256(),
        "d539ae76ac71b37a2ce1e0c5380b79762a365050f402815008c8eed586c7c119"
    );
    assert!(deck_payload(b"invalid").is_err());
}
