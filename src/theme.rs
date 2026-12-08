use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(PartialEq, Clone, Copy, Serialize, Deserialize)]
pub enum ThemePreference {
    Light,
    Dark,
}

#[derive(Clone, Copy)]
pub struct ThemeColors {
    pub bg_color: Color32,
    pub border_color: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub btn_bg: Color32,
    pub btn_border: Color32,
    pub close_btn_hover: Color32,
    pub min_btn_hover: Color32,
}

impl ThemeColors {
    pub fn new(is_dark: bool) -> Self {
        if is_dark {
            Self {
                bg_color: Color32::from_rgb(32, 34, 38),
                border_color: Color32::from_rgb(60, 64, 72),
                card_bg: Color32::from_rgb(42, 45, 52),
                card_border: Color32::from_rgb(58, 62, 70),
                text_primary: Color32::from_rgb(235, 238, 242),
                text_secondary: Color32::from_rgb(160, 166, 178),
                btn_bg: Color32::from_rgb(44, 48, 56),
                btn_border: Color32::from_rgb(65, 70, 80),
                close_btn_hover: Color32::from_rgb(232, 17, 35),
                min_btn_hover: Color32::from_rgb(50, 54, 62),
            }
        } else {
            Self {
                bg_color: Color32::from_rgb(243, 246, 251),
                border_color: Color32::from_rgb(215, 222, 232),
                card_bg: Color32::WHITE,
                card_border: Color32::from_rgb(225, 230, 238),
                text_primary: Color32::from_rgb(45, 50, 60),
                text_secondary: Color32::from_rgb(110, 115, 125),
                btn_bg: Color32::WHITE,
                btn_border: Color32::from_rgb(215, 222, 232),
                close_btn_hover: Color32::from_rgb(232, 17, 35),
                min_btn_hover: Color32::from_rgb(225, 230, 238),
            }
        }
    }
}