use std::io::{BufReader, Write};
use std::path::PathBuf;

// 以原 PNG 为唯一来源。解码和压缩只发生在构建机，发布文件不含 PNG 解码器。
fn pack_logo() -> Result<(), Box<dyn std::error::Error>> {
    const SOURCE: &str = "images/ice-cubes.png";
    println!("cargo:rerun-if-changed={SOURCE}");
    let file = std::fs::File::open(SOURCE)?;
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("Logo 过大")?];
    let frame = reader.next_frame(&mut pixels)?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return Err("Logo 应为 8 位 RGBA 格式".into());
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&pixels[..frame.buffer_size()])?;
    std::fs::write(out.join("logo.rgba.z"), encoder.finish()?)?;
    std::fs::write(
        out.join("logo_size.rs"),
        format!("({}, {})", frame.width, frame.height),
    )?;
    Ok(())
}

fn main() {
    pack_logo().expect("生成内嵌 Logo 失败");
    // Linux: fltk-sys 的 bundled 构建在某些环境下会编进 Cairo 相关代码，但链接阶段未自动补齐 cairo/gobject 库。
    // 这里通过 pkg-config 显式补齐所需的 -L/-l，避免 CI 上出现 undefined symbol: cairo_* / g_object_unref。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
        println!("cargo:rerun-if-env-changed=PKG_CONFIG_LIBDIR");
        println!("cargo:rerun-if-env-changed=PKG_CONFIG_SYSROOT_DIR");

        if let Ok(output) = std::process::Command::new("pkg-config")
            .args(["--libs", "cairo", "gobject-2.0", "pangocairo"])
            .output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for token in stdout.split_whitespace() {
                if let Some(path) = token.strip_prefix("-L") {
                    println!("cargo:rustc-link-search=native={}", path);
                } else if let Some(lib) = token.strip_prefix("-l") {
                    println!("cargo:rustc-link-lib={}", lib);
                }
            }
        }
    }

    if std::env::var_os("CARGO_FEATURE_ICON").is_some() {
        println!("cargo:rerun-if-changed=images/ice-cubes.ico");
        println!("cargo:rerun-if-changed=images/ico.rc");
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
        let p1 = std::path::Path::new(&manifest_dir)
            .join("images")
            .join("ico.rc");
        let p2 = std::path::Path::new(&manifest_dir)
            .join("..")
            .join("images")
            .join("ico.rc");

        let path = if p1.exists() { p1 } else { p2 };
        let _ = embed_resource::compile(path.to_string_lossy().as_ref(), embed_resource::NONE);
    }
}
