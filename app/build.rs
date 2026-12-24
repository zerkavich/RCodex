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

// Polychrome language & web file icons (96x96 supersampled masters)
const FILE_PYTHON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><defs><linearGradient id="pyb" x1="4" y1="3" x2="15" y2="14" gradientUnits="userSpaceOnUse"><stop stop-color="#387EB8"/><stop offset="1" stop-color="#366994"/></linearGradient><linearGradient id="pyy" x1="10" y1="10" x2="20" y2="21" gradientUnits="userSpaceOnUse"><stop stop-color="#FFE052"/><stop offset="1" stop-color="#FFC331"/></linearGradient></defs><path d="M11.9 2.5C7.6 2.5 7.9 4.35 7.9 4.35V6.3H12.05V6.9H6.2C6.2 6.9 3.4 6.58 3.4 11C3.4 15.42 5.85 15.25 5.85 15.25H7.3V13.2C7.3 13.2 7.22 10.75 9.7 10.75H13.85C13.85 10.75 16.15 10.79 16.15 8.55V4.85C16.15 4.85 16.5 2.5 11.9 2.5ZM9.65 3.9A0.85 0.85 0 1 1 9.65 5.6A0.85 0.85 0 1 1 9.65 3.9Z" fill="url(#pyb)"/><path d="M12.1 21.5C16.4 21.5 16.1 19.65 16.1 19.65V17.7H11.95V17.1H17.8C17.8 17.1 20.6 17.42 20.6 13C20.6 8.58 18.15 8.75 18.15 8.75H16.7V10.8C16.7 10.8 16.78 13.25 14.3 13.25H10.15C10.15 13.25 7.85 13.21 7.85 15.45V19.15C7.85 19.15 7.5 21.5 12.1 21.5ZM14.35 20.1A0.85 0.85 0 1 1 14.35 18.4A0.85 0.85 0 1 1 14.35 20.1Z" fill="url(#pyy)"/></svg>"##;

const FILE_CPP_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M12 2L20.5 6.9V17.1L12 22L3.5 17.1V6.9L12 2Z" fill="#00599C"/><path d="M20.5 6.9L12 12L20.5 17.1V6.9Z" fill="#004482"/><path d="M12 12L3.5 17.1L12 22L20.5 17.1L12 12Z" fill="#004482" opacity="0.65"/><path d="M12 6.8C9.1 6.8 6.8 9.1 6.8 12C6.8 14.9 9.1 17.2 12 17.2C13.9 17.2 15.55 16.2 16.45 14.7L14.2 13.4C13.75 14.2 12.95 14.7 12 14.7C10.5 14.7 9.3 13.5 9.3 12C9.3 10.5 10.5 9.3 12 9.3C12.95 9.3 13.75 9.8 14.2 10.6L16.45 9.3C15.55 7.8 13.9 6.8 12 6.8Z" fill="white"/><path d="M15.4 11.45H16.3V10.55H17.15V11.45H18.05V12.3H17.15V13.2H16.3V12.3H15.4V11.45ZM18.55 11.45H19.45V10.55H20.3V11.45H21.2V12.3H20.3V13.2H19.45V12.3H18.55V11.45Z" fill="white"/></svg>"##;

const FILE_C_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M12 2L20.5 6.9V17.1L12 22L3.5 17.1V6.9L12 2Z" fill="#3949AB"/><path d="M20.5 6.9L12 12L20.5 17.1V6.9Z" fill="#283593"/><path d="M12 6.6C9.0 6.6 6.6 9.0 6.6 12C6.6 15.0 9.0 17.4 12 17.4C14.0 17.4 15.75 16.35 16.7 14.75L14.35 13.4C13.9 14.25 13.0 14.8 12 14.8C10.45 14.8 9.2 13.55 9.2 12C9.2 10.45 10.45 9.2 12 9.2C13.0 9.2 13.9 9.75 14.35 10.6L16.7 9.25C15.75 7.65 14.0 6.6 12 6.6Z" fill="white"/></svg>"##;

const FILE_RUST_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="9.2" fill="#DE542C"/><circle cx="12" cy="12" r="6.8" fill="none" stroke="white" stroke-width="1.35" stroke-dasharray="2.4 1.6"/><path d="M8.5 16.2V8.2H12.4C14.1 8.2 15.1 9.05 15.1 10.5C15.1 11.65 14.45 12.4 13.4 12.7L15.4 16.2H13.3L11.55 13.05H10.35V16.2H8.5ZM10.35 11.55H12.15C12.85 11.55 13.25 11.18 13.25 10.55C13.25 9.95 12.85 9.6 12.15 9.6H10.35V11.55Z" fill="white"/></svg>"##;

const FILE_JS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.5" y="2.5" width="19" height="19" rx="3.2" fill="#F7DF1E"/><path d="M12.9 16.7C12.9 18.2 11.95 19.1 10.3 19.1C8.85 19.1 8.0 18.35 7.6 17.5L9.0 16.65C9.25 17.1 9.55 17.48 10.15 17.48C10.75 17.48 11.12 17.24 11.12 16.32V10.6H12.9V16.7ZM16.85 19.1C15.2 19.1 14.15 18.35 13.65 17.35L15.05 16.5C15.42 17.1 15.92 17.55 16.78 17.55C17.5 17.55 17.95 17.18 17.95 16.68C17.95 16.08 17.48 15.88 16.62 15.5L16.15 15.3C14.8 14.72 13.95 14.0 13.95 12.48C13.95 11.08 15.0 10.02 16.65 10.02C17.85 10.02 18.72 10.45 19.32 11.52L17.98 12.4C17.68 11.88 17.35 11.65 16.65 11.65C16.05 11.65 15.65 12.02 15.65 12.48C15.65 13.05 16.05 13.28 16.95 13.68L17.42 13.88C19.0 14.55 19.82 15.25 19.82 16.78C19.82 18.42 18.55 19.1 16.85 19.1Z" fill="#18181B"/></svg>"##;

const FILE_TS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.5" y="2.5" width="19" height="19" rx="3.2" fill="#3178C6"/><path d="M10.45 12.05V19H8.65V12.05H6.15V10.55H12.95V12.05H10.45ZM16.85 19.1C15.2 19.1 14.15 18.35 13.65 17.35L15.05 16.5C15.42 17.1 15.92 17.55 16.78 17.55C17.5 17.55 17.95 17.18 17.95 16.68C17.95 16.08 17.48 15.88 16.62 15.5L16.15 15.3C14.8 14.72 13.95 14.0 13.95 12.48C13.95 11.08 15.0 10.02 16.65 10.02C17.85 10.02 18.72 10.45 19.32 11.52L17.98 12.4C17.68 11.88 17.35 11.65 16.65 11.65C16.05 11.65 15.65 12.02 15.65 12.48C15.65 13.05 16.05 13.28 16.95 13.68L17.42 13.88C19.0 14.55 19.82 15.25 19.82 16.78C19.82 18.42 18.55 19.1 16.85 19.1Z" fill="white"/></svg>"##;

const FILE_HTML_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M4 3L5.45 19.2L12 21L18.55 19.2L20 3H4Z" fill="#E34F26"/><path d="M12 4.35V19.65L17.3 18.2L18.55 4.35H12Z" fill="#EF652A"/><path d="M7.35 7.4H16.65L16.45 9.55H9.55L9.75 11.75H16.25L15.75 16.95L12 18L8.25 16.95L8.0 14.15H10.15L10.3 15.5L12 15.95L13.7 15.5L13.9 13.7H7.8L7.35 7.4Z" fill="white"/></svg>"##;

const FILE_CSS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M4 3L5.45 19.2L12 21L18.55 19.2L20 3H4Z" fill="#1572B6"/><path d="M12 4.35V19.65L17.3 18.2L18.55 4.35H12Z" fill="#33A9DC"/><path d="M7.35 7.4H16.65L16.45 9.55H11.95L16.25 11.35L15.75 16.95L12 18L8.25 16.95L8.0 14.15H10.15L10.3 15.5L12 15.95L13.7 15.5L13.9 13.5H8.0L7.85 11.45H12.1L7.55 9.55L7.35 7.4Z" fill="white"/></svg>"##;

const FILE_PHP_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><ellipse cx="12" cy="12" rx="10.2" ry="6.6" fill="#777BB4"/><ellipse cx="12" cy="12" rx="9.1" ry="5.5" fill="none" stroke="white" stroke-opacity="0.32" stroke-width="0.7"/><path d="M5.2 15.1L6.25 9.6H8.6C9.75 9.6 10.35 10.25 10.15 11.35C9.95 12.5 9.1 13.2 7.9 13.2H6.85L6.5 15.1H5.2ZM7.1 12.1H7.85C8.4 12.1 8.75 11.8 8.85 11.3C8.92 10.88 8.65 10.65 8.1 10.65H7.38L7.1 12.1ZM10.45 13.7L11.5 8.2H12.78L12.45 9.95H13.45C14.35 9.95 14.8 10.45 14.62 11.4L14.18 13.7H12.9L13.3 11.65C13.38 11.2 13.22 10.98 12.8 10.98H12.25L11.72 13.7H10.45ZM14.85 15.1L15.9 9.6H18.25C19.4 9.6 20.0 10.25 19.8 11.35C19.6 12.5 18.75 13.2 17.55 13.2H16.5L16.15 15.1H14.85ZM16.75 12.1H17.5C18.05 12.1 18.4 11.8 18.5 11.3C18.57 10.88 18.3 10.65 17.75 10.65H17.03L16.75 12.1Z" fill="white"/></svg>"##;

const FILE_JSON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M8.5 4.2C6.4 4.2 5.4 5.3 5.4 7.3V9.7C5.4 10.8 4.8 11.5 3.6 11.8V12.2C4.8 12.5 5.4 13.2 5.4 14.3V16.7C5.4 18.7 6.4 19.8 8.5 19.8" stroke="#FBBF24" stroke-width="2.3" stroke-linecap="round"/><path d="M15.5 4.2C17.6 4.2 18.6 5.3 18.6 7.3V9.7C18.6 10.8 19.2 11.5 20.4 11.8V12.2C19.2 12.5 18.6 13.2 18.6 14.3V16.7C18.6 18.7 17.6 19.8 15.5 19.8" stroke="#F59E0B" stroke-width="2.3" stroke-linecap="round"/><circle cx="10.2" cy="12" r="1.25" fill="#FDE68A"/><circle cx="13.8" cy="12" r="1.25" fill="#FDE68A"/></svg>"##;

const FILE_MD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.2" y="5" width="19.6" height="14" rx="2.6" fill="#3B82F6"/><path d="M5.4 15.4V8.6H7.25L9.1 11.2L10.95 8.6H12.8V15.4H11.05V11.45L9.1 13.95L7.15 11.45V15.4H5.4ZM16.9 15.6L14.2 12.35H15.85V8.6H17.95V12.35H19.6L16.9 15.6Z" fill="white"/></svg>"##;

// Extended 96x96 supersampled polychrome file icons (borderless, transparent background)
const FILE_SHELL_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.5" y="4" width="19" height="16" rx="3" fill="#27272A"/><path d="M6.5 9.2L10.2 12L6.5 14.8" stroke="#4ADE80" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><path d="M12.2 15H17" stroke="#E4E4E7" stroke-width="2" stroke-linecap="round"/></svg>"##;
const FILE_POWERSHELL_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M5.5 4.5H20.5L18.5 19.5H3.5L5.5 4.5Z" fill="#012456"/><path d="M8.5 8.8L12.5 12L8.5 15.2" stroke="#60A5FA" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><path d="M13 15.2H16.2" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"##;
const FILE_YAML_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M6.5 4.5L12 12L17.5 4.5" stroke="#EF4444" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 12V19.5" stroke="#F87171" stroke-width="2.6" stroke-linecap="round"/><circle cx="17.5" cy="17.5" r="2" fill="#FCA5A5"/></svg>"##;
const FILE_CONFIG_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="9.2" fill="#64748B"/><circle cx="12" cy="12" r="3.4" fill="white"/><path d="M12 4.5V7M12 17V19.5M4.5 12H7M17 12H19.5M6.7 6.7L8.5 8.5M15.5 15.5L17.3 17.3M17.3 6.7L15.5 8.5M8.5 15.5L6.7 17.3" stroke="white" stroke-width="2" stroke-linecap="round"/></svg>"##;
const FILE_XML_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M8.5 7L3.5 12L8.5 17" stroke="#F97316" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/><path d="M15.5 7L20.5 12L15.5 17" stroke="#F97316" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/><path d="M13.5 5.5L10.5 18.5" stroke="#FB923C" stroke-width="2.1" stroke-linecap="round"/></svg>"##;
const FILE_GIT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M12 2.4L21.6 12L12 21.6L2.4 12L12 2.4Z" fill="#F05032"/><circle cx="12" cy="8.2" r="1.7" fill="white"/><circle cx="12" cy="15.8" r="1.7" fill="white"/><circle cx="15.8" cy="12" r="1.7" fill="white"/><path d="M12 9.8V14.2M12.9 9.1L14.9 11.1" stroke="white" stroke-width="1.6" stroke-linecap="round"/></svg>"##;
const FILE_LOCK_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="5" y="10.5" width="14" height="10" rx="2.5" fill="#F59E0B"/><path d="M8 10.5V7.8C8 5.5 9.8 3.8 12 3.8C14.2 3.8 16 5.5 16 7.8V10.5" stroke="#FBBF24" stroke-width="2.2" stroke-linecap="round"/><circle cx="12" cy="15.3" r="1.5" fill="#78350F"/></svg>"##;
const FILE_GO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2" y="6" width="20" height="12" rx="6" fill="#00ADD8"/><path d="M10.4 11.2C10.1 10.3 9.4 9.8 8.3 9.8C6.7 9.8 5.7 10.8 5.7 12.1C5.7 13.5 6.8 14.3 8.2 14.3C9.2 14.3 9.9 13.8 10.2 13.1H8.4V11.8H11.8C11.8 14.2 10.4 15.8 8.1 15.8C5.8 15.8 4.1 14.2 4.1 12.1C4.1 9.9 5.9 8.3 8.3 8.3C10.1 8.3 11.4 9.2 11.9 10.7L10.4 11.2Z" fill="white"/><circle cx="16.2" cy="12" r="3.2" stroke="white" stroke-width="1.8"/></svg>"##;
const FILE_JAVA_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M6.5 11.5H16.5V14.5C16.5 17 14.5 19 12 19H11C8.5 19 6.5 17 6.5 14.5V11.5Z" fill="#5382A1"/><path d="M16.5 12.5H18C19.1 12.5 20 13.3 20 14.4C20 15.5 19.1 16.3 18 16.3H16.3" stroke="#5382A1" stroke-width="1.8"/><path d="M9.5 9C10.5 7.7 8.5 6.6 9.8 5M13 9C14 7.7 12 6.6 13.3 5" stroke="#EA2D2E" stroke-width="1.7" stroke-linecap="round"/><path d="M6 20.5H17" stroke="#5382A1" stroke-width="1.6" stroke-linecap="round"/></svg>"##;
const FILE_KOTLIN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><defs><linearGradient id="ktg" x1="3" y1="21" x2="21" y2="3" gradientUnits="userSpaceOnUse"><stop stop-color="#E44857"/><stop offset="0.5" stop-color="#C711E1"/><stop offset="1" stop-color="#7F52FF"/></linearGradient></defs><path d="M3.5 3.5H20.5L12 12L20.5 20.5H3.5V3.5Z" fill="url(#ktg)"/></svg>"##;
const FILE_CSHARP_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M12 2L20.5 6.9V17.1L12 22L3.5 17.1V6.9L12 2Z" fill="#68217A"/><path d="M20.5 6.9L12 12L20.5 17.1V6.9Z" fill="#9B4F96"/><path d="M11.6 7.4C9 7.4 6.9 9.5 6.9 12.1C6.9 14.7 9 16.8 11.6 16.8C13.3 16.8 14.8 15.9 15.6 14.5L13.6 13.4C13.2 14.1 12.4 14.6 11.6 14.6C10.2 14.6 9.1 13.5 9.1 12.1C9.1 10.7 10.2 9.6 11.6 9.6C12.5 9.6 13.2 10.1 13.6 10.8L15.6 9.7C14.8 8.3 13.3 7.4 11.6 7.4Z" fill="white"/><path d="M16.2 10.5H17V13.8H16.2M18.2 10.5H19V13.8H18.2M15.4 11.3H19.8M15.4 12.9H19.8" stroke="white" stroke-width="1.15" stroke-linecap="round"/></svg>"##;
const FILE_RUBY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M6.5 4.5H17.5L21 9.5L12 20.5L3 9.5L6.5 4.5Z" fill="#CC342D"/><path d="M6.5 4.5L12 9.5L17.5 4.5H6.5Z" fill="#F87171"/><path d="M3 9.5H21L12 20.5L3 9.5Z" fill="#991B1B" opacity="0.45"/><path d="M8.5 9.5L12 20.5L15.5 9.5H8.5Z" fill="#EF4444"/></svg>"##;
const FILE_SWIFT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.5" y="2.5" width="19" height="19" rx="4.5" fill="#F05138"/><path d="M16.6 14.3C17.2 12.4 16.5 9.9 14.7 8.1C15.1 9.8 14.7 11.4 13.7 12.6C11.9 10.9 9.8 9.2 8.2 7.8C9.2 9.6 10.7 11.4 12.3 12.9C10.4 11.8 8.3 10.2 6.8 8.8C7.7 11.3 9.5 13.6 11.6 15C9.9 15.8 7.9 15.7 6.1 14.7C7.6 16.8 10.4 18 13.2 17.5C15.2 17.2 16.8 16.1 18.1 17.3C18.2 16 17.6 14.9 16.6 14.3Z" fill="white"/></svg>"##;
const FILE_SQL_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><ellipse cx="12" cy="6.2" rx="7.5" ry="3" fill="#38BDF8"/><path d="M4.5 6.2V11.8C4.5 13.45 7.85 14.8 12 14.8C16.15 14.8 19.5 13.45 19.5 11.8V6.2C19.5 7.85 16.15 9.2 12 9.2C7.85 9.2 4.5 7.85 4.5 6.2Z" fill="#0284C7"/><path d="M4.5 11.8V17.6C4.5 19.25 7.85 20.6 12 20.6C16.15 20.6 19.5 19.25 19.5 17.6V11.8C19.5 13.45 16.15 14.8 12 14.8C7.85 14.8 4.5 13.45 4.5 11.8Z" fill="#0369A1"/></svg>"##;
const FILE_VUE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M2.5 4.5H6.5L12 14L17.5 4.5H21.5L12 20.8L2.5 4.5Z" fill="#41B883"/><path d="M6.5 4.5H10L12 8L14 4.5H17.5L12 14L6.5 4.5Z" fill="#35495E"/></svg>"##;
const FILE_SVELTE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M16.2 4.4C14.7 2.4 11.9 1.9 9.8 3.2L6.2 5.5C4.4 6.6 3.7 8.8 4.4 10.8C4.1 11.8 4.2 12.9 4.8 13.8C4.4 15.1 4.6 16.6 5.5 17.8C7 19.8 9.8 20.3 11.9 19L15.5 16.7C17.3 15.6 18 13.4 17.3 11.4C17.6 10.4 17.5 9.3 16.9 8.4C17.3 7.1 17.1 5.6 16.2 4.4Z" fill="#FF3E00"/><path d="M10.4 17.1C9.2 17.4 7.9 16.9 7.2 15.9C6.8 15.3 6.7 14.5 6.9 13.8L7.2 13.2L7.8 13.6C8.5 14.1 9.4 14.5 10.3 14.7L10.6 14.8V15C10.5 15.4 10.8 15.8 11.2 15.9C11.4 15.9 11.6 15.9 11.8 15.8L15.1 13.7C15.5 13.4 15.7 12.9 15.5 12.4C15.4 12.1 15.1 11.9 14.8 11.8L10.4 10.6C8.8 10.2 7.8 8.7 8.1 7.1C8.3 6.3 8.8 5.6 9.5 5.2L12.9 3.1C13.9 2.5 15.2 2.8 15.9 3.8C16.3 4.4 16.4 5.2 16.2 5.9L15.9 6.5L15.3 6.1C14.6 5.6 13.7 5.2 12.8 5L12.5 4.9V4.7C12.6 4.3 12.3 3.9 11.9 3.8C11.7 3.8 11.5 3.8 11.3 3.9L8 6C7.6 6.3 7.4 6.8 7.6 7.3C7.7 7.6 8 7.8 8.3 7.9L12.7 9.1C14.3 9.5 15.3 11 15 12.6C14.8 13.4 14.3 14.1 13.6 14.5L10.4 17.1Z" fill="white" opacity="0.92"/></svg>"##;
const FILE_SVG_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M12 3.5L20.5 19H3.5L12 3.5Z" fill="#FFB13B"/><circle cx="12" cy="14" r="2.6" fill="white"/><path d="M12 3.5V11.4" stroke="white" stroke-width="1.5"/></svg>"##;
const FILE_CSV_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="3" y="4" width="18" height="16" rx="2.5" fill="#10B981"/><path d="M3 9H21M3 14H21M9 4V20M15 4V20" stroke="white" stroke-opacity="0.88" stroke-width="1.4"/></svg>"##;
const FILE_VIDEO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="2.5" y="4.5" width="19" height="15" rx="3" fill="#8B5CF6"/><path d="M10 8.8L16 12L10 15.2V8.8Z" fill="white"/></svg>"##;
const FILE_ARCHIVE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="4" y="3.5" width="16" height="17" rx="2.5" fill="#EA580C"/><path d="M10.5 3.5H13.5V6H10.5V3.5ZM10.5 7.2H13.5V9.2H10.5V7.2ZM10.5 10.4H13.5V12.4H10.5V10.4Z" fill="#FED7AA"/><rect x="9.5" y="13.5" width="5" height="4.2" rx="1" fill="white"/></svg>"##;
const FILE_EXE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><rect x="3" y="4" width="18" height="16" rx="2.8" fill="#3B82F6"/><rect x="3" y="4" width="18" height="4.2" rx="1.5" fill="#1D4ED8"/><circle cx="6" cy="6.1" r="0.85" fill="white"/><circle cx="8.6" cy="6.1" r="0.85" fill="#93C5FD"/><path d="M12 10.4L15.8 12.6V16.8L12 19L8.2 16.8V12.6L12 10.4Z" fill="white" opacity="0.92"/></svg>"##;
const FILE_TEXT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><path d="M5 3.5C5 2.7 5.7 2 6.5 2H14L19 7V20.5C19 21.3 18.3 22 17.5 22H6.5C5.7 22 5 21.3 5 20.5V3.5Z" fill="#64748B"/><path d="M14 2L19 7H15.5C14.7 7 14 6.3 14 5.5V2Z" fill="#94A3B8"/><path d="M8 11H16M8 14.2H16M8 17.4H12.8" stroke="white" stroke-width="1.6" stroke-linecap="round"/></svg>"##;
const FILE_REACT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="2.1" fill="#61DAFB"/><ellipse cx="12" cy="12" rx="9.2" ry="3.6" stroke="#61DAFB" stroke-width="1.35"/><ellipse cx="12" cy="12" rx="9.2" ry="3.6" transform="rotate(60 12 12)" stroke="#61DAFB" stroke-width="1.35"/><ellipse cx="12" cy="12" rx="9.2" ry="3.6" transform="rotate(120 12 12)" stroke="#61DAFB" stroke-width="1.35"/></svg>"##;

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
    let file_masters: [(&str, &str, &str); 13] = [
        ("FILE_PDF_PNG", FILE_PDF_SVG, "file_pdf.png"),
        ("FILE_PPTX_PNG", FILE_PPTX_SVG, "file_pptx.png"),
        ("FILE_DOCX_PNG", FILE_DOCX_SVG, "file_docx.png"),
        ("FILE_XLSX_PNG", FILE_XLSX_SVG, "file_xlsx.png"),
        ("FILE_PYTHON_PNG", FILE_PYTHON_SVG, "file_python.png"),
        ("FILE_CPP_PNG", FILE_CPP_SVG, "file_cpp.png"),
        ("FILE_C_PNG", FILE_C_SVG, "file_c.png"),
        ("FILE_RUST_PNG", FILE_RUST_SVG, "file_rust.png"),
        ("FILE_JS_PNG", FILE_JS_SVG, "file_js.png"),
        ("FILE_TS_PNG", FILE_TS_SVG, "file_ts.png"),
        ("FILE_HTML_PNG", FILE_HTML_SVG, "file_html.png"),
        ("FILE_CSS_PNG", FILE_CSS_SVG, "file_css.png"),
        ("FILE_PHP_PNG", FILE_PHP_SVG, "file_php.png"),
    ];
    let mut extra = String::new();
    for (const_name, svg, file_name) in file_masters {
        let p = write_svg_master(svg, file_name);
        extra.push_str(&format!("const {const_name}: &[u8] = include_bytes!(\"{p}\");\n"));
    }
    for (const_name, svg, file_name) in [
        ("FILE_JSON_PNG", FILE_JSON_SVG, "file_json.png"),
        ("FILE_MD_PNG", FILE_MD_SVG, "file_md.png"),
        ("FILE_SHELL_PNG", FILE_SHELL_SVG, "file_shell.png"),
        ("FILE_POWERSHELL_PNG", FILE_POWERSHELL_SVG, "file_powershell.png"),
        ("FILE_YAML_PNG", FILE_YAML_SVG, "file_yaml.png"),
        ("FILE_CONFIG_PNG", FILE_CONFIG_SVG, "file_config.png"),
        ("FILE_XML_PNG", FILE_XML_SVG, "file_xml.png"),
        ("FILE_GIT_PNG", FILE_GIT_SVG, "file_git.png"),
        ("FILE_LOCK_PNG", FILE_LOCK_SVG, "file_lock.png"),
        ("FILE_GO_PNG", FILE_GO_SVG, "file_go.png"),
        ("FILE_JAVA_PNG", FILE_JAVA_SVG, "file_java.png"),
        ("FILE_KOTLIN_PNG", FILE_KOTLIN_SVG, "file_kotlin.png"),
        ("FILE_CSHARP_PNG", FILE_CSHARP_SVG, "file_csharp.png"),
        ("FILE_RUBY_PNG", FILE_RUBY_SVG, "file_ruby.png"),
        ("FILE_SWIFT_PNG", FILE_SWIFT_SVG, "file_swift.png"),
        ("FILE_SQL_PNG", FILE_SQL_SVG, "file_sql.png"),
        ("FILE_VUE_PNG", FILE_VUE_SVG, "file_vue.png"),
        ("FILE_SVELTE_PNG", FILE_SVELTE_SVG, "file_svelte.png"),
        ("FILE_SVG_PNG", FILE_SVG_SVG, "file_svg.png"),
        ("FILE_CSV_PNG", FILE_CSV_SVG, "file_csv.png"),
        ("FILE_VIDEO_PNG", FILE_VIDEO_SVG, "file_video.png"),
        ("FILE_ARCHIVE_PNG", FILE_ARCHIVE_SVG, "file_archive.png"),
        ("FILE_EXE_PNG", FILE_EXE_SVG, "file_exe.png"),
        ("FILE_TEXT_PNG", FILE_TEXT_SVG, "file_text.png"),
        ("FILE_REACT_PNG", FILE_REACT_SVG, "file_react.png"),
    ] {
        let p = write_svg_master(svg, file_name);
        extra.push_str(&format!("const {const_name}: &[u8] = include_bytes!(\"{p}\");\n"));
    }
    let generated = format!(
        "const EMBLEM_PNG_DARK: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst EMBLEM_PNG_LIGHT: [&[u8]; AGENT_EMBLEM_COUNT] = [\n    {},\n];\nconst VISUALIZE_ICON_PNG: &[u8] = include_bytes!(\"{viz_path}\");\n{extra}",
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
            VALUE "FileDescription", "RCodex\0"
            VALUE "FileVersion", "0.2.0\0"
            VALUE "InternalName", "RCodex\0"
            VALUE "ProductName", "RCodex\0"
            VALUE "ProductVersion", "0.2.0\0"
            VALUE "OriginalFilename", "RCodex.exe\0"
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
