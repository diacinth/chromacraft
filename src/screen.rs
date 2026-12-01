use crate::color::ColorModel;

#[cfg(windows)]
use windows_sys::Win32::Foundation::POINT;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

pub struct ScreenTracker;

impl ScreenTracker {
    /// 获取当前鼠标指针物理坐标及其所在像素颜色
    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        #[cfg(windows)]
        unsafe {
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            let hdc = GetDC(std::ptr::null_mut());
            let color_ref = GetPixel(hdc, pt.x, pt.y);
            ReleaseDC(std::ptr::null_mut(), hdc);

            let r = (color_ref & 0x000000ff) as u8;
            let g = ((color_ref & 0x0000ff00) >> 8) as u8;
            let b = ((color_ref & 0x00ff0000) >> 16) as u8;

            (pt.x, pt.y, ColorModel::new(r, g, b))
        }
        #[cfg(not(windows))]
        (0, 0, ColorModel::new(10, 86, 135))
    }

    /// 左键单击以确认取色
    pub fn is_left_clicked() -> bool {
        #[cfg(windows)]
        unsafe {
            (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0
        }
        #[cfg(not(windows))]
        false
    }

    /// 仅保留 ESC 键作为取消触发
    pub fn is_escape_pressed() -> bool {
        #[cfg(windows)]
        unsafe {
            (GetAsyncKeyState(VK_ESCAPE as i32) as u16 & 0x8000) != 0
        }
        #[cfg(not(windows))]
        false
    }
}