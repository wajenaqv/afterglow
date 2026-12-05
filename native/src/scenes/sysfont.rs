//! Text drawn in a font of the system's (the jelly and eclipse clocks use
//! Windows' display face, as the web version's canvas does): how much of each
//! pixel the letters cover.

/// A picture of coverage, 0..1 per pixel, `w` by `h`
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub cover: Vec<f32>,
}

/// How wide `text` is at 100 px in the display face of this weight (400 regular, 700 bold)
#[cfg(windows)]
pub fn width_at_100(text: &str, weight: i32) -> f32 {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let dc = CreateCompatibleDC(None);
        // measured big, for the fractions of a pixel
        let font = face(-1000, weight);
        let before = SelectObject(dc, font.into());
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        SelectObject(dc, before);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        size.cx as f32 / 10.0
    }
}

#[cfg(windows)]
unsafe fn face(height: i32, weight: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::w;
    // The semibold is a family of its own to these calls (its name cut to 31
    // letters); asked for by weight they give the regular. (Windows picks
    // another face by itself where the variable one is missing.)
    let name = if weight == 600 { w!("Segoe UI Variable Display Semib") } else { w!("Segoe UI Variable Display") };
    unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, name) }
}

/// `text` with letters `px` tall, centred on `cx` with its baseline at `base`, in a picture w by h
#[cfg(windows)]
pub fn draw(text: &str, weight: i32, px: f32, cx: f32, base: f32, w: usize, h: usize) -> Mask {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::*;
    let mut cover = vec![0.0f32; w * h];
    unsafe {
        let dc = CreateCompatibleDC(None);
        // a bitmap we can read: 32 bits a pixel, top row first
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return Mask { w, h, cover };
        };
        let font = face(-(px.round() as i32), weight);
        let old_bitmap = SelectObject(dc, bitmap.into());
        let old_font = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(0x00ff_ffff));
        SetBkColor(dc, COLORREF(0));
        SetTextAlign(dc, TA_BASELINE | TA_LEFT);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        let _ = TextOutW(dc, (cx - size.cx as f32 / 2.0).round() as i32, base.round() as i32, &wide);
        let _ = GdiFlush();
        if !bits.is_null() {
            let px = std::slice::from_raw_parts(bits as *const u8, w * h * 4);
            for (i, c) in cover.iter_mut().enumerate() {
                *c = px[i * 4 + 1] as f32 / 255.0;
            }
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
    }
    Mask { w, h, cover }
}

// macOS: the system font (SF Pro, what the web clocks get there), by Core Text
#[cfg(target_os = "macos")]
pub fn width_at_100(text: &str, weight: i32) -> f32 {
    // measured big, for the fractions of a pixel (as on Windows)
    crate::mac::text_width(text, weight, 1000.0) / 10.0
}
#[cfg(target_os = "macos")]
pub fn draw(text: &str, weight: i32, px: f32, cx: f32, base: f32, w: usize, h: usize) -> Mask {
    let px = px.round();
    let x = (cx - crate::mac::text_width(text, weight, px) / 2.0).round();
    let (cover, _) = crate::mac::draw_text(text, weight, px, x, base.round(), w, h);
    Mask { w, h, cover: cover.iter().map(|&v| v as f32 / 255.0).collect() }
}

// (neither Windows nor macOS: the bundled font, bold)
#[cfg(not(any(windows, target_os = "macos")))]
pub fn width_at_100(text: &str, _weight: i32) -> f32 {
    let font = fontdue::Font::from_bytes(crate::gpu::FONT_BOLD, fontdue::FontSettings::default()).expect("the bundled font");
    text.chars().map(|c| font.metrics(c, 100.0).advance_width).sum()
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn draw(text: &str, _weight: i32, px: f32, cx: f32, base: f32, w: usize, h: usize) -> Mask {
    let font = fontdue::Font::from_bytes(crate::gpu::FONT_BOLD, fontdue::FontSettings::default()).expect("the bundled font");
    let mut cover = vec![0.0f32; w * h];
    let mut x = cx - text.chars().map(|c| font.metrics(c, px).advance_width).sum::<f32>() / 2.0;
    for c in text.chars() {
        let (m, bitmap) = font.rasterize(c, px);
        let (x0, y0) = ((x + m.xmin as f32).round() as i32, (base - m.ymin as f32 - m.height as f32).round() as i32);
        for r in 0..m.height {
            for q in 0..m.width {
                let (px_x, px_y) = (x0 + q as i32, y0 + r as i32);
                if px_x >= 0 && px_y >= 0 && (px_x as usize) < w && (px_y as usize) < h {
                    cover[px_y as usize * w + px_x as usize] = bitmap[r * m.width + q] as f32 / 255.0;
                }
            }
        }
        x += m.advance_width;
    }
    Mask { w, h, cover }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn live_widths() {
        for weight in [400, 600, 700] {
            let w: Vec<f32> = ["3:34", "0", "1", ":"].iter().map(|t| super::width_at_100(t, weight)).collect();
            println!("{weight}: {w:?}");
        }
    }
}
