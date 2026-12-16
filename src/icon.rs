/// Generates the 64x64 rounded eyedropper app icon
pub fn generate_app_icon() -> eframe::egui::IconData {
    let width = 64;
    let height = 64;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let dx = (x as f32 - 32.0).abs();
            let dy = (y as f32 - 32.0).abs();
            let dist = (dx * dx + dy * dy).sqrt();

            if dist < 28.0 {
                let r = (20.0 + (x as f32 / 64.0) * 180.0) as u8;
                let g = (80.0 + (y as f32 / 64.0) * 120.0) as u8;
                let b = 240_u8;
                let a = 255_u8;
                rgba.extend_from_slice(&[r, g, b, a]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    eframe::egui::IconData {
        rgba,
        width,
        height,
    }
}