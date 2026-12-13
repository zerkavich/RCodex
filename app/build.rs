//! Compile the vector brand into the About image and a Windows icon group.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

fn raster(art: &usvg::Tree, size: u32) -> Vec<u8> {
    let mut image = tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / art.size().width();
    resvg::render(
        art,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut image.as_mut(),
    );
    image.encode_png().expect("encode PNG")
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let read = |path: &str| {
        println!("cargo:rerun-if-changed={path}");
        usvg::Tree::from_data(&fs::read(path).unwrap(), &usvg::Options::default()).unwrap()
    };
    let normal = read("assets/codex-rust.svg");
    let compact = read("assets/codex-rust-small.svg");
    fs::write(out.join("logo.png"), raster(&normal, 512)).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut body = vec![];
    for n in sizes {
        let frame = raster(if n <= 24 { &compact } else { &normal }, n);
        let offset = 6 + 16 * sizes.len() + body.len();
        file.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((frame.len() as u32).to_le_bytes());
        file.extend((offset as u32).to_le_bytes());
        body.extend(frame)
    }
    file.extend(body);
    let icon = out.join("desktop.ico");
    fs::write(&icon, file).unwrap();
    let rc = out.join("desktop.rc");
    let path = icon.to_str().unwrap().replace('\\', "/");
    fs::write(
        &rc,
        format!(
            r#"1 ICON "{path}"
1 VERSIONINFO
FILEVERSION 0,2,0,0
PRODUCTVERSION 0,2,0,0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "Codex Rust - independent desktop client\0"
            VALUE "FileVersion", "0.2.0\0"
            VALUE "ProductName", "Codex Rust\0"
            VALUE "ProductVersion", "0.2.0\0"
            VALUE "OriginalFilename", "Codex Rust.exe\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
        ),
    )
    .unwrap();
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
