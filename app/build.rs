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

// Official Codex FilePdf (`maS2`), FileMsPowerpoint (`kV9L`), FileMsWord (`REGN`), FileMsExcel (`hUen`)
const FILE_PDF_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M4 4C4 2.89543 4.89543 2 6 2H14L20 8V20C20 21.1046 19.1046 22 18 22H6C4.89543 22 4 21.1046 4 20V4Z" fill="#FF4343"/><path d="M16.0964 17.0018H14.7573V12.6902H18V13.8311H16.0964V14.5157H17.6577V15.6266H16.0964V17.0018Z" fill="white"/><path d="M10.2615 17.0018V12.6902H11.9309C13.3541 12.6902 14.1887 13.5309 14.1887 14.846C14.1887 16.1611 13.3541 17.0018 11.9309 17.0018H10.2615ZM11.5946 15.8608H11.9309C12.5374 15.8608 12.8376 15.4585 12.8376 14.846C12.8376 14.2335 12.5374 13.8311 11.9309 13.8311H11.5946V15.8608Z" fill="white"/><path d="M7.36314 15.7647V17.0018H6V12.6902H7.96364C9.06856 12.6902 9.74712 13.2186 9.74712 14.2275C9.74712 15.2363 9.06856 15.7647 7.96364 15.7647H7.36314ZM7.36314 14.6358H7.89158C8.24587 14.6358 8.402 14.4737 8.402 14.2275C8.402 13.9813 8.24587 13.8191 7.89158 13.8191H7.36314V14.6358Z" fill="white"/><path d="M14 2L20 8H16C14.8954 8 14 7.10457 14 6V2Z" fill="#A53636"/></svg>"##;

const FILE_PPTX_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><defs><linearGradient id="p0" x1="15.5" y1="9" x2="4.5" y2="19.5" gradientUnits="userSpaceOnUse"><stop stop-color="#9D1D04"/><stop offset="0.6" stop-color="#D02B15"/><stop offset="1" stop-color="#E83D5A"/></linearGradient><linearGradient id="p1" x1="19.5" y1="4.5" x2="12" y2="12" gradientUnits="userSpaceOnUse"><stop stop-color="#FF9115"/><stop offset="0.185" stop-color="#FBA962"/><stop offset="0.536" stop-color="#FE9359"/><stop offset="1" stop-color="#FC7CAC"/></linearGradient><linearGradient id="p2" x1="5.5" y1="11" x2="5.5" y2="20" gradientUnits="userSpaceOnUse"><stop stop-color="#D85944"/><stop offset="0.862" stop-color="#AD131E"/></linearGradient></defs><circle cx="12" cy="12" r="10" fill="url(#p0)"/><path d="M12 2C17.5228 2 22 6.47715 22 12C22 13.8096 21.5164 15.5053 20.6758 16.9697C20.883 16.5227 21 16.0252 21 15.5C21 13.7367 19.5 12 18 12H13.5C12.6716 12 12 11.3284 12 10.5V6C12 4.5 10.5 3 8.5 3C7.97778 3 7.48224 3.11431 7.03711 3.31934C8.49984 2.48126 10.1934 2 12 2Z" fill="url(#p1)"/><rect x="1" y="11" width="9" height="9" rx="1.75" fill="url(#p2)"/><path d="M3.7002 17.8999V12.8999H5.39209C6.03323 12.8999 6.45116 12.9249 6.64588 12.9749C6.94508 13.05 7.19559 13.2137 7.39743 13.4661C7.59928 13.7162 7.7002 14.0402 7.7002 14.4381C7.7002 14.7451 7.64202 15.0031 7.52566 15.2123C7.40931 15.4215 7.2609 15.5864 7.08043 15.7069C6.90233 15.8251 6.72068 15.9035 6.53546 15.9422C6.28375 15.9899 5.91925 16.0138 5.44196 16.0138H4.75451V17.8999H3.7002ZM4.75451 13.7457V15.1646H5.33154C5.74709 15.1646 6.02492 15.1384 6.16502 15.0861C6.30512 15.0338 6.41435 14.952 6.49272 14.8406C6.57345 14.7291 6.61382 14.5995 6.61382 14.4517C6.61382 14.2698 6.55802 14.1198 6.44641 14.0015C6.33481 13.8833 6.19352 13.8094 6.02255 13.7798C5.89669 13.7571 5.6438 13.7457 5.26386 13.7457H4.75451Z" fill="white"/></svg>"##;

const FILE_DOCX_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><defs><linearGradient id="w0" x1="12" y1="13" x2="12" y2="22" gradientUnits="userSpaceOnUse"><stop stop-color="#2739C3"/><stop offset="1" stop-color="#1C54E3"/></linearGradient><linearGradient id="w1" x1="6.5" y1="10" x2="19.5" y2="14" gradientUnits="userSpaceOnUse"><stop stop-color="#435ADB"/><stop offset="1" stop-color="#24A4FF"/></linearGradient><linearGradient id="w2" x1="6.5" y1="11" x2="6.5" y2="20" gradientUnits="userSpaceOnUse"><stop stop-color="#4F82E1"/><stop offset="0.862" stop-color="#1532A4"/></linearGradient><linearGradient id="w3" x1="4.5" y1="6" x2="19.5" y2="6" gradientUnits="userSpaceOnUse"><stop stop-color="#A4A3FC"/><stop offset="1" stop-color="#59D7FA"/></linearGradient><linearGradient id="w4" x1="4.5" y1="6" x2="19.5" y2="6" gradientUnits="userSpaceOnUse"><stop stop-color="#1E1CFF"/><stop offset="1" stop-color="#59D7FA"/></linearGradient></defs><path d="M4 5C4 3.34315 5.34315 2 7 2H18C19.1046 2 20 2.89543 20 4V20C20 21.1046 19.1046 22 18 22H7C5.34315 22 4 20.6569 4 19V5Z" fill="url(#w0)"/><path d="M4 10C4 9.17157 4.67157 8.5 5.5 8.5H11.728C11.9079 8.5 12.0863 8.46765 12.2547 8.40449L17.9733 6.26001C18.9539 5.89227 20 6.61719 20 7.6645V13C20 14.1046 19.1046 15 18 15H7.25C6.14835 15 5.11099 15.5187 4.45 16.4L4 17V10Z" fill="url(#w1)"/><rect x="2" y="11" width="9" height="9" rx="1.75" fill="url(#w2)"/><path d="M4 5C4 3.34315 5.34315 2 7 2H17.5C18.8807 2 20 3.11929 20 4.5V7C20 7.82843 19.3284 8.5 18.5 8.5H7.23607C5.86566 8.5 4.61287 9.27427 4 10.5V5Z" fill="url(#w3)"/><path d="M12 4C12 2.89543 12.8954 2 14 2H18C19.1046 2 20 2.89543 20 4V6.5C20 7.60457 19.1046 8.5 18 8.5H14C12.8954 8.5 12 7.60457 12 6.5V4Z" fill="url(#w4)"/><path d="M4.66765 17.8999L3.57617 12.8999H4.52108L5.21027 16.3344L6.04603 12.8999H7.14374L7.94519 16.3924L8.64686 12.8999H9.57617L8.46598 17.8999H7.48677L6.57617 14.1618L5.66869 17.8999H4.66765Z" fill="white"/></svg>"##;

const FILE_XLSX_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><defs><linearGradient id="x0" x1="12" y1="15.5" x2="16" y2="22" gradientUnits="userSpaceOnUse"><stop stop-color="#166865"/><stop offset="1" stop-color="#328E44"/></linearGradient><linearGradient id="x1" x1="6.5" y1="10" x2="19.5" y2="14" gradientUnits="userSpaceOnUse"><stop stop-color="#2D814A"/><stop offset="1" stop-color="#4BA653"/></linearGradient><linearGradient id="x2" x1="6.5" y1="11" x2="6.5" y2="20" gradientUnits="userSpaceOnUse"><stop stop-color="#4A9D5A"/><stop offset="0.862" stop-color="#0F5A3B"/></linearGradient><linearGradient id="x3" x1="4.5" y1="6" x2="14" y2="6" gradientUnits="userSpaceOnUse"><stop stop-color="#CAE2A6"/><stop offset="0.415" stop-color="#75DC5E"/><stop offset="1" stop-color="#60B33C"/></linearGradient><linearGradient id="x4" x1="11.5" y1="6" x2="19.5" y2="6" gradientUnits="userSpaceOnUse"><stop stop-color="#AEE875"/><stop offset="1" stop-color="#7BE773"/></linearGradient></defs><path d="M4 5C4 3.34315 5.34315 2 7 2H18C19.1046 2 20 2.89543 20 4V20C20 21.1046 19.1046 22 18 22H7C5.34315 22 4 20.6569 4 19V5Z" fill="url(#x0)"/><path d="M4 10C4 9.17157 4.67157 8.5 5.5 8.5H11H13.5C12.6344 8.64426 12 9.39317 12 10.2707V13C12 14.1046 11.1046 15 10 15H7.25C6.14835 15 5.11099 15.5187 4.45 16.4L4 17V10Z" fill="url(#x1)"/><rect x="2" y="11" width="9" height="9" rx="1.75" fill="url(#x2)"/><path d="M4 5C4 3.34315 5.34315 2 7 2H17.5C18.8807 2 20 3.11929 20 4.5V7C20 7.82843 19.3284 8.5 18.5 8.5H7.23607C5.86566 8.5 4.61287 9.27427 4 10.5V5Z" fill="url(#x3)"/><path d="M12 4C12 2.89543 12.8954 2 14 2H18C19.1046 2 20 2.89543 20 4V6.5C20 7.60457 19.1046 8.5 18 8.5H14C12.8954 8.5 12 7.60457 12 6.5V4Z" fill="url(#x4)"/><path d="M4 17.8999L5.83786 15.2908L4.17241 12.8999H5.44167L6.52018 14.5063L7.57667 12.8999H8.83492L7.16214 15.3283L9 17.8999H7.69039L6.49817 16.1707L5.30227 17.8999H4Z" fill="white"/></svg>"##;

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
    let write_svg_master = |svg: &str, name: &str| -> String {
        let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default())
            .expect("valid icon svg");
        let file = dir.join(name);
        fs::write(&file, raster(&tree, 96)).unwrap();
        file.to_str().unwrap().replace('\\', "/")
    };
    let viz_path = write_svg_master(VISUALIZE_ICON_SVG, "plugin_visualize.png");
    let pdf_path = write_svg_master(FILE_PDF_SVG, "file_pdf.png");
    let pptx_path = write_svg_master(FILE_PPTX_SVG, "file_pptx.png");
    let docx_path = write_svg_master(FILE_DOCX_SVG, "file_docx.png");
    let xlsx_path = write_svg_master(FILE_XLSX_SVG, "file_xlsx.png");
    let generated = format!(
        "const EMBLEM_PNG_DARK: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst EMBLEM_PNG_LIGHT: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst VISUALIZE_ICON_PNG: &[u8] = include_bytes!(\"{viz_path}\");\nconst FILE_PDF_PNG: &[u8] = include_bytes!(\"{pdf_path}\");\nconst FILE_PPTX_PNG: &[u8] = include_bytes!(\"{pptx_path}\");\nconst FILE_DOCX_PNG: &[u8] = include_bytes!(\"{docx_path}\");\nconst FILE_XLSX_PNG: &[u8] = include_bytes!(\"{xlsx_path}\");\n",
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
