//! Compile the vector brand into the About image and a Windows icon group.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

include!("src/emblems.rs");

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

fn build_emblem_masters(out: &std::path::Path) {
    println!("cargo:rerun-if-changed=src/emblems.rs");
    let dir = out.join("emblems");
    fs::create_dir_all(&dir).unwrap();
    let mut dark_entries = Vec::with_capacity(AGENT_EMBLEM_COUNT);
    let mut light_entries = Vec::with_capacity(AGENT_EMBLEM_COUNT);
    for index in 0..AGENT_EMBLEM_COUNT {
        for (light, mode) in [(false, "dark"), (true, "light")] {
            let svg = agent_emblem(index, light).expect("emblem svg");
            let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default())
                .expect("valid emblem svg");
            // 96x96 master provides >= 4x supersampling for all 14-22 px UI icons.
            let png = raster(&tree, 96);
            let file = dir.join(format!("emblem_{index}_{mode}.png"));
            fs::write(&file, png).unwrap();
            let path = file.to_str().unwrap().replace('\\', "/");
            let expr = format!("include_bytes!(\"{path}\")");
            if light {
                light_entries.push(expr);
            } else {
                dark_entries.push(expr);
            }
        }
    }
    let generated = format!(
        "const EMBLEM_PNG_DARK: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst EMBLEM_PNG_LIGHT: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\n",
        dark_entries.join(",\n    "),
        light_entries.join(",\n    "),
    );
    fs::write(out.join("emblems_data.rs"), generated).unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    build_emblem_masters(&out);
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
