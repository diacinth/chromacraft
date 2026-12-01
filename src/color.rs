use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorModel {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ColorModel {
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_color32(&self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }

    pub fn to_hex(&self) -> String {
        format!("{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let clean = hex.trim().trim_start_matches('#');
        if clean.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
        Some(Self::new(r, g, b))
    }

    pub fn to_rgb_str(&self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn from_rgb_str(s: &str) -> Option<Self> {
        let clean = s.trim().to_lowercase();
        let stripped = clean.strip_prefix("rgb(")?.strip_suffix(')')?;
        let parts: Vec<&str> = stripped.split(',').map(|p| p.trim()).collect();
        if parts.len() != 3 {
            return None;
        }
        let r = parts[0].parse().ok()?;
        let g = parts[1].parse().ok()?;
        let b = parts[2].parse().ok()?;
        Some(Self::new(r, g, b))
    }

    // ================= HSL =================
    pub fn to_hsl(&self) -> (f32, f32, f32) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let l = (max + min) / 2.0;

        if delta == 0.0 {
            return (0.0, 0.0, l * 100.0);
        }

        let s = if l > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };

        let mut h = if max == r {
            ((g - b) / delta) + (if g < b { 6.0 } else { 0.0 })
        } else if max == g {
            ((b - r) / delta) + 2.0
        } else {
            ((r - g) / delta) + 4.0
        };
        h *= 60.0;

        (h.round(), (s * 100.0).round(), (l * 100.0).round())
    }

    pub fn from_hsl(h: f32, s: f32, l: f32) -> Self {
        let h = (h % 360.0 + 360.0) % 360.0;
        let s = (s / 100.0).clamp(0.0, 1.0);
        let l = (l / 100.0).clamp(0.0, 1.0);

        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = l - c / 2.0;

        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self::new(
            ((r1 + m) * 255.0).round() as u8,
            ((g1 + m) * 255.0).round() as u8,
            ((b1 + m) * 255.0).round() as u8,
        )
    }

    pub fn to_hsl_str(&self) -> String {
        let (h, s, l) = self.to_hsl();
        format!("hsl({:.0}, {:.0}%, {:.0}%)", h, s, l)
    }

    pub fn from_hsl_str(s: &str) -> Option<Self> {
        let clean = s.trim().to_lowercase();
        let stripped = clean.strip_prefix("hsl(")?.strip_suffix(')')?;
        let parts: Vec<&str> = stripped.split(',').map(|p| p.trim()).collect();
        if parts.len() != 3 {
            return None;
        }
        let h = parts[0].parse().ok()?;
        let s = parts[1].trim_end_matches('%').parse().ok()?;
        let l = parts[2].trim_end_matches('%').parse().ok()?;
        Some(Self::from_hsl(h, s, l))
    }

    // ================= HSV / HSB =================
    pub fn to_hsv(&self) -> (f32, f32, f32) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let v = max;
        let s = if max == 0.0 { 0.0 } else { delta / max };

        let h = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * (((g - b) / delta) % 6.0)
        } else if max == g {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };

        let h_norm = if h < 0.0 { h + 360.0 } else { h };
        (h_norm.round(), (s * 100.0).round(), (v * 100.0).round())
    }

    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = (h % 360.0 + 360.0) % 360.0;
        let s = (s / 100.0).clamp(0.0, 1.0);
        let v = (v / 100.0).clamp(0.0, 1.0);

        let c = v * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self::new(
            ((r1 + m) * 255.0).round() as u8,
            ((g1 + m) * 255.0).round() as u8,
            ((b1 + m) * 255.0).round() as u8,
        )
    }

    pub fn to_hsv_str(&self) -> String {
        let (h, s, v) = self.to_hsv();
        format!("hsv({:.0}, {:.0}%, {:.0}%)", h, s, v)
    }

    pub fn from_hsv_str(s: &str) -> Option<Self> {
        let clean = s.trim().to_lowercase();
        let stripped = clean.strip_prefix("hsv(")?.strip_suffix(')')?;
        let parts: Vec<&str> = stripped.split(',').map(|p| p.trim()).collect();
        if parts.len() != 3 {
            return None;
        }
        let h = parts[0].parse().ok()?;
        let s = parts[1].trim_end_matches('%').parse().ok()?;
        let v = parts[2].trim_end_matches('%').parse().ok()?;
        Some(Self::from_hsv(h, s, v))
    }

    // ================= CMYK =================
    pub fn to_cmyk(&self) -> (f32, f32, f32, f32) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;

        let k = 1.0 - r.max(g).max(b);
        if (1.0 - k).abs() < 1e-4 {
            return (0.0, 0.0, 0.0, 100.0);
        }

        let c = (1.0 - r - k) / (1.0 - k);
        let m = (1.0 - g - k) / (1.0 - k);
        let y = (1.0 - b - k) / (1.0 - k);

        (
            (c * 100.0).round(),
            (m * 100.0).round(),
            (y * 100.0).round(),
            (k * 100.0).round(),
        )
    }

    pub fn from_cmyk(c: f32, m: f32, y: f32, k: f32) -> Self {
        let c = (c / 100.0).clamp(0.0, 1.0);
        let m = (m / 100.0).clamp(0.0, 1.0);
        let y = (y / 100.0).clamp(0.0, 1.0);
        let k = (k / 100.0).clamp(0.0, 1.0);

        let r = 255.0 * (1.0 - c) * (1.0 - k);
        let g = 255.0 * (1.0 - m) * (1.0 - k);
        let b = 255.0 * (1.0 - y) * (1.0 - k);

        Self::new(r.round() as u8, g.round() as u8, b.round() as u8)
    }

    pub fn to_cmyk_str(&self) -> String {
        let (c, m, y, k) = self.to_cmyk();
        format!("cmyk({:.0}%, {:.0}%, {:.0}%, {:.0}%)", c, m, y, k)
    }

    pub fn from_cmyk_str(s: &str) -> Option<Self> {
        let clean = s.trim().to_lowercase();
        let stripped = clean.strip_prefix("cmyk(")?.strip_suffix(')')?;
        let parts: Vec<&str> = stripped.split(',').map(|p| p.trim()).collect();
        if parts.len() != 4 {
            return None;
        }
        let c = parts[0].trim_end_matches('%').parse().ok()?;
        let m = parts[1].trim_end_matches('%').parse().ok()?;
        let y = parts[2].trim_end_matches('%').parse().ok()?;
        let k = parts[3].trim_end_matches('%').parse().ok()?;
        Some(Self::from_cmyk(c, m, y, k))
    }

    pub fn tint(&self, factor: f32) -> Color32 {
        let r = ((self.r as f32 * factor).min(255.0)) as u8;
        let g = ((self.g as f32 * factor).min(255.0)) as u8;
        let b = ((self.b as f32 * factor).min(255.0)) as u8;
        Color32::from_rgb(r, g, b)
    }
}

pub struct SwatchMeta {
    pub rgb: (u8, u8, u8),
    pub name_zh: &'static str,
    pub name_en: &'static str,
}

pub const BASIC_SWATCHES_META: &[SwatchMeta] = &[
    SwatchMeta { rgb: (242, 142, 142), name_zh: "浅珊瑚红", name_en: "Light Coral" },
    SwatchMeta { rgb: (235, 87, 87),   name_zh: "番茄红",   name_en: "Tomato Red" },
    SwatchMeta { rgb: (142, 68, 68),   name_zh: "暗深红",   name_en: "Dark Crimson" },
    SwatchMeta { rgb: (120, 40, 40),   name_zh: "栗褐色",   name_en: "Chestnut Brown" },
    SwatchMeta { rgb: (60, 20, 20),    name_zh: "黑红",     name_en: "Blackened Red" },
    SwatchMeta { rgb: (142, 220, 240), name_zh: "浅天蓝",   name_en: "Light Sky Blue" },
    SwatchMeta { rgb: (90, 200, 240),  name_zh: "天蓝",     name_en: "Sky Blue" },
    SwatchMeta { rgb: (45, 140, 240),  name_zh: "道奇蓝",   name_en: "Dodger Blue" },
    SwatchMeta { rgb: (20, 80, 220),   name_zh: "宝蓝",     name_en: "Royal Blue" },
    SwatchMeta { rgb: (10, 40, 160),   name_zh: "海军蓝",   name_en: "Navy Blue" },

    SwatchMeta { rgb: (255, 240, 142), name_zh: "浅金黄",   name_en: "Pale Gold" },
    SwatchMeta { rgb: (250, 220, 60),  name_zh: "明黄",     name_en: "Bright Yellow" },
    SwatchMeta { rgb: (242, 160, 100), name_zh: "暖杏色",   name_en: "Warm Apricot" },
    SwatchMeta { rgb: (220, 110, 50),  name_zh: "橙色",     name_en: "Orange" },
    SwatchMeta { rgb: (140, 60, 20),   name_zh: "赭石色",   name_en: "Ochre" },
    SwatchMeta { rgb: (120, 100, 20),  name_zh: "暗金橄榄", name_en: "Dark Olive Gold" },
    SwatchMeta { rgb: (140, 140, 240), name_zh: "薰衣草蓝", name_en: "Lavender Blue" },
    SwatchMeta { rgb: (110, 80, 220),  name_zh: "紫罗兰",   name_en: "Violet" },
    SwatchMeta { rgb: (50, 100, 180),  name_zh: "钢蓝",     name_en: "Steel Blue" },
    SwatchMeta { rgb: (10, 20, 80),    name_zh: "午夜蓝",   name_en: "Midnight Blue" },

    SwatchMeta { rgb: (180, 240, 180), name_zh: "浅薄荷绿", name_en: "Pale Mint" },
    SwatchMeta { rgb: (140, 230, 100), name_zh: "嫩绿",     name_en: "Lime Green" },
    SwatchMeta { rgb: (100, 220, 100), name_zh: "鲜绿",     name_en: "Vivid Green" },
    SwatchMeta { rgb: (80, 210, 130),  name_zh: "翡翠绿",   name_en: "Emerald Green" },
    SwatchMeta { rgb: (130, 140, 70),  name_zh: "苔藓绿",   name_en: "Moss Green" },
    SwatchMeta { rgb: (230, 130, 170), name_zh: "浅洋红",   name_en: "Light Magenta" },
    SwatchMeta { rgb: (220, 120, 220), name_zh: "淡紫",     name_en: "Orchid" },
    SwatchMeta { rgb: (210, 40, 160),  name_zh: "品红",     name_en: "Magenta" },
    SwatchMeta { rgb: (210, 60, 120),  name_zh: "深玫瑰红", name_en: "Deep Rose" },
    SwatchMeta { rgb: (120, 100, 140), name_zh: "灰紫",     name_en: "Muted Purple" },

    SwatchMeta { rgb: (46, 125, 50),   name_zh: "森林绿",   name_en: "Forest Green" },
    SwatchMeta { rgb: (38, 102, 60),   name_zh: "深碧绿",   name_en: "Dark Sea Green" },
    SwatchMeta { rgb: (40, 110, 120),  name_zh: "墨青",     name_en: "Dark Teal" },
    SwatchMeta { rgb: (50, 90, 100),   name_zh: "石板青",   name_en: "Slate Cyan" },
    SwatchMeta { rgb: (20, 40, 30),    name_zh: "墨绿",     name_en: "Dark Green" },
    SwatchMeta { rgb: (30, 50, 60),    name_zh: "暗青蓝",   name_en: "Deep Petrol" },
    SwatchMeta { rgb: (90, 30, 100),   name_zh: "暗紫",     name_en: "Dark Violet" },
    SwatchMeta { rgb: (40, 20, 80),    name_zh: "深邃紫",   name_en: "Deep Indigo" },
    SwatchMeta { rgb: (0, 0, 0),       name_zh: "纯黑",     name_en: "Black" },
    SwatchMeta { rgb: (128, 128, 128), name_zh: "中灰",     name_en: "Medium Gray" },
];