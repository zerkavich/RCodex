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

const VISUALIZE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" fill="none" viewBox="0 0 48 48"><g transform="scale(2)"><path fill="white" d="M6.95984 4H17.0402C17.706 3.99999 18.2656 3.99997 18.7234 4.03738C19.2022 4.0765 19.6571 4.16144 20.089 4.38148C20.7475 4.71703 21.283 5.25247 21.6185 5.91103C21.8386 6.34289 21.9235 6.79785 21.9626 7.27657C22 7.73444 22 8.29396 22 8.95982V15.0402C22 15.706 22 16.2656 21.9626 16.7234C21.9235 17.2021 21.8386 17.6571 21.6185 18.089C21.283 18.7475 20.7475 19.283 20.089 19.6185C19.6571 19.8386 19.2021 19.9235 18.7234 19.9626C18.2656 20 17.706 20 17.0402 20H6.95982C6.29396 20 5.73444 20 5.27657 19.9626C4.79785 19.9235 4.34289 19.8386 3.91103 19.6185C3.25247 19.283 2.71704 18.7475 2.38148 18.089C2.16144 17.6571 2.0765 17.2021 2.03738 16.7234C1.99997 16.2656 1.99999 15.706 2 15.0402V8.95984C1.99999 8.29397 1.99997 7.73445 2.03738 7.27657C2.0765 6.79785 2.16144 6.34289 2.38148 5.91103C2.71704 5.25247 3.25247 4.71704 3.91103 4.38148C4.34289 4.16144 4.79785 4.0765 5.27657 4.03738C5.73445 3.99997 6.29397 3.99999 6.95984 4Z"/><rect x="3" y="5" width="18" height="14" rx="2.5" fill="#2E9EFF"/><path fill="#F5F5F5" d="M11.2952 7.93832C11.5345 7.28007 12.4655 7.28007 12.7048 7.93832L13.4804 10.0711C13.5562 10.2796 13.7204 10.4438 13.9289 10.5196L16.0617 11.2952C16.7199 11.5345 16.7199 12.4655 16.0617 12.7048L13.9289 13.4804C13.7204 13.5562 13.5562 13.7204 13.4804 13.9289L12.7048 16.0617C12.4655 16.7199 11.5345 16.7199 11.2952 16.0617L10.5196 13.9289C10.4438 13.7204 10.2796 13.5562 10.0711 13.4804L7.93832 12.7048C7.28007 12.4655 7.28007 11.5345 7.93832 11.2952L10.0711 10.5196C10.2796 10.4438 10.4438 10.2796 10.5196 10.0711L11.2952 7.93832Z"/></g></svg>"##;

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
    let viz_tree = usvg::Tree::from_data(VISUALIZE_ICON_SVG.as_bytes(), &usvg::Options::default())
        .expect("valid visualize svg");
    let viz_file = dir.join("plugin_visualize.png");
    fs::write(&viz_file, raster(&viz_tree, 96)).unwrap();
    let viz_path = viz_file.to_str().unwrap().replace('\\', "/");
    let generated = format!(
        "const EMBLEM_PNG_DARK: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst EMBLEM_PNG_LIGHT: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst VISUALIZE_ICON_PNG: &[u8] = include_bytes!(\"{viz_path}\");\n",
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
