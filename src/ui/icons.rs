//! 内嵌矢量图标，避免平台 emoji 字体不同导致按钮缺字。
use fltk::{
    enums::Color,
    image::{RgbImage, SvgImage},
    prelude::ImageExt,
};
use fltk_sys::image;
use std::ffi::{CString, c_int, c_ulong};

// FLTK 的通用加载入口会同时注册 JPEG、GIF 等解码器和系统图标。
// 这里只解析内嵌资源。构造成功后把唯一所有权交给 fltk-rs，随控件释放。
pub(super) fn svg_image(source: &str) -> SvgImage {
    let source = CString::new(source).expect("embedded SVG");
    // SAFETY: FLTK 在构造时同步解析，C 字符串在此期间一直有效。
    unsafe {
        let ptr = image::Fl_SVG_Image_from(source.as_ptr());
        assert!(!ptr.is_null());
        if image::Fl_SVG_Image_fail(ptr) < 0 {
            image::Fl_SVG_Image_delete(ptr);
            panic!("invalid embedded SVG");
        }
        SvgImage::from_image_ptr(ptr.cast())
    }
}

const LOGO_SIZE: (i32, i32) = include!(concat!(env!("OUT_DIR"), "/logo_size.rs"));
const LOGO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.rgba.z"));

fn logo_pixels() -> Vec<u8> {
    // FLTK 的预编译包已静态链接使用 fltk_z_ 前缀的 zlib。
    unsafe extern "C" {
        fn fltk_z_uncompress(
            dst: *mut u8,
            dst_len: *mut c_ulong,
            src: *const u8,
            src_len: c_ulong,
        ) -> c_int;
    }
    let (w, h) = LOGO_SIZE;
    let mut pixels = vec![0; w as usize * h as usize * 4];
    let mut len = pixels.len() as c_ulong;
    // SAFETY: 输入是构建时生成的静态数据，输出缓冲区独占，长度均为实际字节数。
    let rc = unsafe {
        fltk_z_uncompress(
            pixels.as_mut_ptr(),
            &mut len,
            LOGO.as_ptr(),
            LOGO.len() as c_ulong,
        )
    };
    assert_eq!(rc, 0, "Logo 解压失败");
    assert_eq!(len as usize, pixels.len(), "Logo 像素数据不完整");
    pixels
}

pub(super) fn logo() -> RgbImage {
    let (w, h) = LOGO_SIZE;
    RgbImage::new(&logo_pixels(), w, h, fltk::enums::ColorDepth::Rgba8).expect("embedded Cuby logo")
}

pub const LIST: &str = "M9 6h12M9 12h12M9 18h12M3 6h1M3 12h1M3 18h1";
pub const QUEUE: &str = "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M7 9l1.5 1.5L11 8m3 1h3M7 15h3m4 0h3";
pub const FOLDER: &str =
    "M3 18V6a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v2M3 18l2-7h17l-2 8a1 1 0 0 1-1 1H5a2 2 0 0 1-2-2";
pub const TARGET: &str =
    "M21 12V9a2 2 0 0 0-2-2h-6l-3-3H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h7m1-4h9m-4-4 4 4-4 4";
pub const TV: &str = "M5 7h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2M8 3l4 4 4-4M8 12v3m8-3v3";
pub const FILM: &str = "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M3 9h18M9 4 6 9m10-5-3 5m-3 4 4 2-4 2z";
pub const ARROW: &str = "M3 12h17m-6-6 6 6-6 6";
pub const INFO: &str = "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 11v5m0-9v.3";
pub const SEARCH: &str = "M17 10A7 7 0 1 1 3 10a7 7 0 0 1 14 0M15 15l6 6";
pub const MENU: &str = "M3 6h18M3 12h18M3 18h18";
pub const ADD_MENU: &str = "M13 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v7M7 8h10M7 12h5M7 16h3m5 2h7m-3.5-3.5v7";
pub const REMOVE_MENU: &str =
    "M13 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v7M7 8h10M7 12h5M7 16h3m5 2h7";
pub const EXTERNAL: &str = "M6 18 18 6M7 6h11v11";
pub const POWER: &str = "M12 3v9M6.5 5.8a9 9 0 1 0 11 0";
pub const RETRY: &str = "M3 5v6h6M3.5 10a9 9 0 1 1 1.7 8";
pub const REMOVE: &str = "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M8 12h8";
pub const PLAY: &str = "M6 4l13 8-13 8z";

pub fn icon(path: &str, color: Color, size: i32) -> SvgImage {
    let (r, g, b) = color.to_rgb();
    let stroke = format!("#{r:02x}{g:02x}{b:02x}");
    let fill = if path == PLAY {
        stroke.as_str()
    } else {
        "none"
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 24 24">
    <path d="{path}" fill="{fill}" stroke="{stroke}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg_image(&svg)
}

pub fn row(file: bool) -> SvgImage {
    let svg = if file {
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="32">
        <path d="M3 11h1m3 0h1M3 16h1m3 0h1M3 21h1m3 0h1" stroke="#B5C3D8" stroke-width="2" stroke-linecap="round"/>
        <rect x="16" y="9" width="17" height="14" rx="3" fill="#E2EEFF" stroke="#7FA9F4"/>
        <path d="M23 13l5 3-5 3z" fill="#5284E4"/></svg>"##
    } else {
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="22" height="32">
        <circle cx="9" cy="16" r="4.5" fill="#EDF2FF" stroke="#94ADF0" stroke-width="1.5"/></svg>"##
    };
    svg_image(svg)
}

#[test]
fn embedded_logo_decodes_without_a_display() {
    let (w, h) = LOGO_SIZE;
    let pixels = logo_pixels();
    assert_eq!(pixels.len(), w as usize * h as usize * 4);
    let (rgba, _) = pixels.as_chunks::<4>();
    assert!(rgba.iter().any(|pixel| pixel[3] == 255));
    assert!(rgba.iter().any(|pixel| pixel[3] == 0));
}
