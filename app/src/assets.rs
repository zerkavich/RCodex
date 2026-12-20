//! Small 24-unit outline drawings used by the Windows frame.
//! Component-provided Lucide icons use the same stroke widths.
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct Icons;

pub const AGENT_EMBLEM_COUNT: usize = 16;

/// 16 multi-layered stained-glass subagent emblems modeled directly on official
/// Codex Desktop `yP7T` palettes and layered translucent geometry (dark & light),
/// rendered as polychrome SVGs via GPUI `img(...)` -> `resvg` (`PolychromeSprite`).
fn agent_emblem(index: usize, light: bool) -> Option<String> {
    // Exact official `yP7T` luminous gradient stops:
    // (top_light, vibrant_mid, specular_tint, dark_stroke, light_stroke)
    const PALETTES: [(&str, &str, &str, &str, &str); AGENT_EMBLEM_COUNT] = [
        // 00: Amber Octa-Rosette (be806a0053d6)
        ("#FFB455", "#FF9C2C", "#FFE5B8", "#CE7D32", "#FFFFFF"),
        // 01: Rose 4-Petal Blossom (fbade9c51600)
        ("#F886B7", "#EE569F", "#FFD4E8", "#A92F66", "#FFFFFF"),
        // 02: Sky-Cobalt Sculpted Clover (be97c010a322)
        ("#7CB6FF", "#3689EB", "#D4E8FF", "#13194D", "#FFFFFF"),
        // 03: Coral-Crimson 4-Orb Cluster (9575438397a4)
        ("#FF6C6F", "#FA6062", "#FFD1D2", "#891919", "#FFFFFF"),
        // 04: Cyan-Teal Quadrant Pinwheel (cfb2ed7d2387)
        ("#75D9E9", "#1895AA", "#CCF7FD", "#033F43", "#FFFFFF"),
        // 05: Lilac Torus Cross-Ring (1000c8981120)
        ("#CDBDEA", "#9E90BF", "#EFE8FA", "#3E214B", "#FFFFFF"),
        // 06: Mint-Emerald Concentric Bloom (789d8a305e3d)
        ("#91E8C7", "#42BA96", "#D9FFF0", "#1A5B40", "#FFFFFF"),
        // 07: Leaf-Lime Layered Flower (9bd23e610bec)
        ("#A9E597", "#7DCC60", "#E3FCD8", "#11500A", "#FFFFFF"),
        // 08: Lemon-Gold 8-Ray Spark (ca2878fb16f6)
        ("#FFE742", "#FFCD0F", "#FFF8C2", "#A07E20", "#FFFFFF"),
        // 09: Violet 6-Petal Lotus (4ae14032b3d6)
        ("#B99EF8", "#A47AF5", "#E8DCFF", "#45105B", "#FFFFFF"),
        // 10: Gold Layered Diamond Bloom (93aecf69dfcd)
        ("#FFE742", "#FFCD0F", "#FFF6B8", "#A07E20", "#FFFFFF"),
        // 11: Tangerine Pinwheel Blossom (81c89f374c47)
        ("#FFB455", "#FF9C2C", "#FFE4B5", "#CE7D32", "#FFFFFF"),
        // 12: Crimson Overlapping Trefoil (aa6b4febb20c)
        ("#FF6C6F", "#FA6062", "#FFD4D5", "#891919", "#FFFFFF"),
        // 13: Rose 5-Petal Crown (ccf81e82dd70)
        ("#F886B7", "#EE569F", "#FFD6EA", "#A92F66", "#FFFFFF"),
        // 14: Lavender Double-Ring Clover (2cca1967738a)
        ("#B99EF8", "#A47AF5", "#E9DFFF", "#45105B", "#FFFFFF"),
        // 15: Azure Layered Petal Star (1b6b32da822e)
        ("#7CB6FF", "#3689EB", "#D6E9FF", "#13194D", "#FFFFFF"),
    ];
    let &(c_hi, c_mid, c_glow, s_dark, s_light) = PALETTES.get(index)?;
    let stroke = if light { s_light } else { s_dark };
    let gloss = r#"stroke="white" stroke-opacity="0.34" stroke-width="0.36""#;
    let body = match index {
        // 00: 8-petal rotated diamond rosette (official amber rosette geometry)
        0 => format!(
            r#"<g opacity="0.82"><rect x="8" y="0.9" width="5.25" height="5.25" rx="1.15" transform="rotate(45 8 0.9)" fill="url(#g1)" stroke="{stroke}" stroke-width="0.48"/></g>
<g opacity="0.82"><rect x="15.1" y="8" width="5.25" height="5.25" rx="1.15" transform="rotate(135 15.1 8)" fill="url(#g2)" stroke="{stroke}" stroke-width="0.48"/></g>
<g opacity="0.82"><rect x="8" y="15.1" width="5.25" height="5.25" rx="1.15" transform="rotate(225 8 15.1)" fill="url(#g1)" stroke="{stroke}" stroke-width="0.48"/></g>
<g opacity="0.82"><rect x="0.9" y="8" width="5.25" height="5.25" rx="1.15" transform="rotate(-45 0.9 8)" fill="url(#g2)" stroke="{stroke}" stroke-width="0.48"/></g>
<g opacity="0.74"><rect x="5.4" y="2.35" width="5.2" height="5.2" rx="1.15" fill="url(#g2)" stroke="{stroke}" stroke-width="0.45"/></g>
<g opacity="0.74"><rect x="8.45" y="5.4" width="5.2" height="5.2" rx="1.15" fill="url(#g1)" stroke="{stroke}" stroke-width="0.45"/></g>
<g opacity="0.74"><rect x="5.4" y="8.45" width="5.2" height="5.2" rx="1.15" fill="url(#g2)" stroke="{stroke}" stroke-width="0.45"/></g>
<g opacity="0.74"><rect x="2.35" y="5.4" width="5.2" height="5.2" rx="1.15" fill="url(#g1)" stroke="{stroke}" stroke-width="0.45"/></g>
<circle cx="8" cy="8" r="2.0" fill="{c_glow}" fill-opacity="0.75" {gloss}/>"#
        ),
        // 01: 4-petal translucent blossom clover (official pink clover geometry)
        1 => format!(
            r#"<circle cx="8" cy="4.75" r="3.82" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="11.25" cy="8" r="3.82" fill="url(#g2)" opacity="0.54" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="11.25" r="3.82" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="4.75" cy="8" r="3.82" fill="url(#g2)" opacity="0.54" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="4.75" r="3.2" fill="none" {gloss}/>
<circle cx="8" cy="8" r="1.8" fill="{c_glow}" fill-opacity="0.65"/>"#
        ),
        // 02: Sculpted 4-arc sky clover
        2 => format!(
            r#"<circle cx="5.35" cy="5.35" r="3.9" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="10.65" cy="5.35" r="3.9" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="5.35" cy="10.65" r="3.9" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="10.65" cy="10.65" r="3.9" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="8" r="2.35" fill="{c_glow}" fill-opacity="0.7" {gloss}/>"#
        ),
        // 03: 4-orb floral cluster with concentric rings (official crimson orb geometry)
        3 => format!(
            r#"<circle cx="4.65" cy="4.65" r="3.35" fill="url(#g1)" opacity="0.72" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="11.35" cy="11.35" r="3.35" fill="url(#g1)" opacity="0.72" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="4.65" cy="11.35" r="3.35" fill="url(#g2)" opacity="0.94" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="11.35" cy="4.65" r="3.35" fill="url(#g2)" opacity="0.94" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="4.65" cy="4.65" r="1.65" fill="{c_glow}" fill-opacity="0.38" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.35" cy="4.65" r="1.65" fill="{c_glow}" fill-opacity="0.48" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="4.65" cy="11.35" r="1.65" fill="{c_glow}" fill-opacity="0.48" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.35" cy="11.35" r="1.65" fill="{c_glow}" fill-opacity="0.38" stroke="{stroke}" stroke-width="0.44"/>"#
        ),
        // 04: Layered quadrant pinwheel iris (official teal quadrant geometry)
        4 => format!(
            r#"<path d="M8 8V1.25A6.75 6.75 0 0 1 14.75 8H8Z" fill="url(#g1)" opacity="0.68" stroke="{stroke}" stroke-width="0.48"/>
<path d="M8 8V3.6A4.4 4.4 0 0 1 12.4 8H8Z" fill="url(#g2)" opacity="0.95" stroke="{stroke}" stroke-width="0.46"/>
<path d="M8 8V14.75A6.75 6.75 0 0 1 1.25 8H8Z" fill="url(#g1)" opacity="0.68" stroke="{stroke}" stroke-width="0.48"/>
<path d="M8 8V12.4A4.4 4.4 0 0 1 3.6 8H8Z" fill="url(#g2)" opacity="0.95" stroke="{stroke}" stroke-width="0.46"/>
<path d="M8 8H2.25A5.75 5.75 0 0 1 8 2.25V8Z" fill="url(#g2)" opacity="0.54" stroke="{stroke}" stroke-width="0.45"/>
<path d="M8 8H13.75A5.75 5.75 0 0 1 8 13.75V8Z" fill="url(#g2)" opacity="0.54" stroke="{stroke}" stroke-width="0.45"/>
<circle cx="8" cy="8" r="1.5" fill="{c_glow}" fill-opacity="0.88" {gloss}/>"#
        ),
        // 05: Gradient torus ring with translucent cross-capsules (official lilac ring geometry)
        5 => format!(
            r#"<path fill-rule="evenodd" d="M8 1.9A6.1 6.1 0 1 1 8 14.1A6.1 6.1 0 1 1 8 1.9ZM8 5.0A3.0 3.0 0 1 0 8 11.0A3.0 3.0 0 1 0 8 5.0Z" fill="url(#g1)" stroke="{stroke}" stroke-width="0.48"/>
<rect x="6.9" y="1" width="2.2" height="14" rx="1.1" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.46"/>
<rect x="1" y="6.9" width="14" height="2.2" rx="1.1" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="1.35" fill="{c_glow}" fill-opacity="0.88" {gloss}/>"#
        ),
        // 06: Nested concentric emerald crescent bloom (official mint geometry)
        6 => format!(
            r#"<circle cx="8" cy="8" r="6.75" fill="url(#g1)" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="9.8" r="4.95" fill="url(#g2)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="11.7" r="3.05" fill="{c_glow}" opacity="0.72" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="6.1" cy="4.2" rx="2.1" ry="0.95" transform="rotate(-24 6.1 4.2)" fill="white" opacity="0.36"/>"#
        ),
        // 07: Leaf-lime layered diagonal bloom
        7 => format!(
            r#"<rect x="2.75" y="2.75" width="10.5" height="10.5" rx="3.4" fill="url(#g1)" opacity="0.78" stroke="{stroke}" stroke-width="0.48"/>
<rect x="2.75" y="2.75" width="10.5" height="10.5" rx="3.4" transform="rotate(45 8 8)" fill="url(#g2)" opacity="0.82" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="8" r="3.1" fill="{c_glow}" fill-opacity="0.58" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="1.45" fill="url(#g1)" {gloss}/>"#
        ),
        // 08: 8-ray radiant gold spark
        8 => format!(
            r#"<path d="M8 0.9L9.85 6.15L15.1 8L9.85 9.85L8 15.1L6.15 9.85L0.9 8L6.15 6.15Z" fill="url(#g1)" opacity="0.90" stroke="{stroke}" stroke-width="0.48"/>
<path d="M8 2.05L9.5 6.5L13.95 8L9.5 9.5L8 13.95L6.5 9.5L2.05 8L6.5 6.5Z" transform="rotate(45 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="2.05" fill="{c_glow}" fill-opacity="0.86" {gloss}/>"#
        ),
        // 09: 6-petal violet lotus star
        9 => format!(
            r#"<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" transform="rotate(60 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" transform="rotate(120 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" transform="rotate(180 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" transform="rotate(240 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.2" rx="2.45" ry="3.6" transform="rotate(300 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="2.1" fill="{c_glow}" fill-opacity="0.84" {gloss}/>"#
        ),
        // 10: Nested gold diamond bloom
        10 => format!(
            r#"<rect x="8" y="1.0" width="9.9" height="9.9" rx="2.2" transform="rotate(45 8 1.0)" fill="url(#g1)" opacity="0.80" stroke="{stroke}" stroke-width="0.48"/>
<rect x="8" y="3.2" width="6.8" height="6.8" rx="1.6" transform="rotate(45 8 3.2)" fill="url(#g2)" opacity="0.78" stroke="{stroke}" stroke-width="0.46"/>
<rect x="8" y="5.4" width="3.7" height="3.7" rx="0.9" transform="rotate(45 8 5.4)" fill="{c_glow}" fill-opacity="0.90" {gloss}/>"#
        ),
        // 11: Tangerine 4-blade pinwheel flower
        11 => format!(
            r#"<ellipse cx="8" cy="4.35" rx="3.1" ry="3.75" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="3.1" ry="3.75" transform="rotate(90 8 8)" fill="url(#g2)" opacity="0.62" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="3.1" ry="3.75" transform="rotate(180 8 8)" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="3.1" ry="3.75" transform="rotate(270 8 8)" fill="url(#g2)" opacity="0.62" stroke="{stroke}" stroke-width="0.46"/>
<rect x="6.2" y="6.2" width="3.6" height="3.6" rx="1.0" transform="rotate(45 8 8)" fill="{c_glow}" fill-opacity="0.84" {gloss}/>"#
        ),
        // 12: Overlapping 3-lobe crimson trefoil
        12 => format!(
            r#"<circle cx="8" cy="4.95" r="3.95" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="5.05" cy="10.2" r="3.95" fill="url(#g2)" opacity="0.74" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="10.95" cy="10.2" r="3.95" fill="url(#g1)" opacity="0.74" stroke="{stroke}" stroke-width="0.48"/>
<circle cx="8" cy="8.35" r="2.15" fill="{c_glow}" fill-opacity="0.78" {gloss}/>"#
        ),
        // 13: 5-petal rose floral crown
        13 => format!(
            r#"<circle cx="8" cy="4.25" r="3.25" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.25" r="3.25" transform="rotate(72 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.25" r="3.25" transform="rotate(144 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.25" r="3.25" transform="rotate(216 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.25" r="3.25" transform="rotate(288 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="2.1" fill="{c_glow}" fill-opacity="0.86" {gloss}/>"#
        ),
        // 14: Diagonal 4-petal double-ring lavender clover
        14 => format!(
            r#"<ellipse cx="8" cy="4.35" rx="2.9" ry="3.8" transform="rotate(45 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="2.9" ry="3.8" transform="rotate(135 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="2.9" ry="3.8" transform="rotate(225 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.46"/>
<ellipse cx="8" cy="4.35" rx="2.9" ry="3.8" transform="rotate(315 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="2.75" fill="none" stroke="{c_glow}" stroke-opacity="0.85" stroke-width="0.6"/>
<circle cx="8" cy="8" r="1.45" fill="{c_glow}" fill-opacity="0.90"/>"#
        ),
        // 15: Azure 6-circle geometric bloom
        15 => format!(
            r#"<circle cx="8" cy="4.1" r="2.95" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.1" r="2.95" transform="rotate(60 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.1" r="2.95" transform="rotate(120 8 8)" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.1" r="2.95" transform="rotate(180 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.1" r="2.95" transform="rotate(240 8 8)" fill="url(#g1)" opacity="0.82" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="4.1" r="2.95" transform="rotate(300 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.46"/>
<circle cx="8" cy="8" r="2.2" fill="{c_glow}" fill-opacity="0.86" {gloss}/>"#
        ),
        _ => return None,
    };
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 16 16" fill="none">
<defs>
<linearGradient id="g1" x1="2" y1="1.5" x2="14" y2="14.5" gradientUnits="userSpaceOnUse">
<stop stop-color="{c_hi}"/>
<stop offset="1" stop-color="{c_mid}"/>
</linearGradient>
<linearGradient id="g2" x1="14" y1="2" x2="2" y2="14" gradientUnits="userSpaceOnUse">
<stop stop-color="{c_glow}"/>
<stop offset="0.45" stop-color="{c_hi}"/>
<stop offset="1" stop-color="{c_mid}"/>
</linearGradient>
</defs>
{body}
</svg>"#
    ))
}

// Outlined sidebar caption, in logical design units. Keep menu labels in
// selectable system type. The narrow title is drawn directly at any scale.
const CAPTION: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="70" height="18" viewBox="0 0 70 18">
<g fill="currentColor" fill-rule="evenodd">
<path d="M16.15 6.12h-3.4C12.22 4.01 10.8 2.9 8.48 2.9 5.17 2.9 3.3 5.28 3.3 8.72c0 3.5 1.97 5.82 5.18 5.82 2.29 0 3.75-1.11 4.36-3.28h3.42c-.69 4-3.53 6.15-7.84 6.15C3.32 17.41 0 13.95 0 8.72 0 3.56 3.36 0 8.48 0c4.22 0 7.12 2.32 7.67 6.12Z"/>
<path d="M23.68 4.74c3.77 0 6.29 2.54 6.29 6.34 0 3.78-2.52 6.33-6.29 6.33-3.71 0-6.26-2.55-6.26-6.33 0-3.8 2.55-6.34 6.26-6.34Zm0 2.59c-1.99 0-3.19 1.39-3.19 3.75s1.2 3.75 3.19 3.75c1.98 0 3.23-1.39 3.23-3.75s-1.25-3.75-3.23-3.75Z"/>
<path d="M40.95.26h3.04v16.87h-2.94V15.6c-.81 1.18-2.23 1.81-3.98 1.81-3.44 0-5.71-2.65-5.71-6.33 0-3.76 2.27-6.34 5.71-6.34 1.72 0 3.04.64 3.88 1.8ZM37.73 7.3c-2.03 0-3.29 1.49-3.29 3.78s1.26 3.77 3.29 3.77c2.06 0 3.33-1.48 3.33-3.77S39.79 7.3 37.73 7.3Z"/>
<path d="M57.93 11.92H48.9c.18 1.92 1.35 3.09 3.27 3.09 1.44 0 2.34-.52 2.75-1.59h2.94c-.67 2.5-2.64 3.99-5.77 3.99-3.85 0-6.3-2.54-6.3-6.32 0-3.7 2.5-6.35 6.2-6.35 3.62 0 5.98 2.52 5.98 6.27 0 .38-.02.66-.04.91Zm-9-2.15h6.01c-.22-1.63-1.31-2.67-2.99-2.67-1.62 0-2.74.91-3.02 2.67Z"/>
<path d="M58.59 5.02h3.46l2.27 3.64 2.34-3.64h3.32l-3.9 5.9L70 17.13h-3.4l-2.36-3.89-2.49 3.89h-3.37l4.1-6.19Z"/>
</g></svg>"#;
fn drawing(name: &str) -> Option<&'static str> {
    Some(match name {
        "history" => r#"<path d="M3.3 9.2A9.1 9.1 0 1 1 4.4 17M3 4v5.5h5.5M12 7.3v5l3.5 2.2"/>"#,
        "dot-link" => {
            r#"<path d="M6.7 4.1c2.5-3.2 7-3.4 9.4-.8 3.2-.3 5.6 2.7 5.1 5.4 2.2 2.6 1.3 6.4-1.2 7.9-.4 3.7-3.9 5.5-6.7 4.8-2.9 1.7-6.3.4-7.6-2.3-3.4-.7-4.6-4.1-3.3-6.9C.2 8.8 2.6 4.6 6.7 4.1Z"/><path d="M5.8 11.8h.45m3.5 0h.45m3.5 0h.45" stroke-width="2.25"/>"#
        }
        "folder" => {
            r#"<path d="M2.5 7V5.5a3 3 0 0 1 3-3h3.4c1.2 0 1.7.8 2.2 1.6l.5.75a2 2 0 0 0 1.75.9h5.15c1.75 0 3 1.3 3 3v9.5a3 3 0 0 1-3 3h-13a3 3 0 0 1-3-3V7Zm0 2.7h19" stroke-width="1.25"/>"#
        }
        "panel-left" => {
            r#"<rect x="2.5" y="4" width="19" height="16" rx="3.75"/><path d="M9.3 4.5v15"/>"#
        }
        "panel-right" => {
            r#"<rect x="2.5" y="4.75" width="19" height="14.5" rx="3.65"/><path d="M14.7 5.15v13.7"/>"#
        }
        "list-tree" => {
            r#"<circle cx="5.6" cy="6.5" r="3"/><circle cx="5.6" cy="17.5" r="3"/><path d="M13 6.5h8.5M13 17.5h8.5"/>"#
        }
        "list-filter" => r#"<path d="M2.5 6h19M6 12h12m-8.4 6h4.8"/>"#,
        "square-terminal" => {
            r#"<g stroke-width="1.35"><rect x="2.1" y="2.2" width="19.8" height="19.6" rx="4.7"/><path d="m7.6 9.2 2.75 2.8-2.75 2.8m5.6 0h3.4"/></g>"#
        }
        "square-pen" => {
            r#"<path d="M10.5 3.4H7.2a4 4 0 0 0-4 4V17a4 4 0 0 0 4 4h9.45a4 4 0 0 0 4-4v-3.2M9.1 14.8l.9-3.7 8.5-8.45a2.08 2.08 0 0 1 2.9 3L13 14l-3.9.8Z"/>"#
        }
        "restore-window" => r#"<path d="M7 7V4h13v13h-3M4 7h13v13H4z"/>"#,
        "minimize-2" => r#"<path d="M3 10h7V3m11 11h-7v7"/>"#,
        "maximize-2" => r#"<path d="M6.4 13.1v4.7h4.7m1.3-10.6h4.7v4.7"/>"#,
        "upload" => {
            r#"<path d="M12 14V3m-4.5 4.5L12 3l4.5 4.5M3.5 13v3.7a3.8 3.8 0 0 0 3.8 3.8h9.4a3.8 3.8 0 0 0 3.8-3.8V13"/>"#
        }
        "composer-add" => r#"<path d="M3.6 13.2h16.8M12 4.8v16.8" stroke-width="2.4"/>"#,
        "composer-mic" => {
            r#"<g stroke-width="1.78"><rect x="7.5" y="3.35" width="7.6" height="12.7" rx="3.8"/><path d="M4 14.5c1.3 6.2 13.4 6.2 14.6 0m-7.3 4.7v3.3"/></g>"#
        }
        "composer-shield" => {
            r#"<path d="M12 3.7c1.7 0 5.9 2 7.4 2.85.7.36 1 .97 1 1.78v4.3c0 4.9-3.7 8.3-7.25 9.45a3.55 3.55 0 0 1-2.3 0C7.3 20.93 3.6 17.53 3.6 12.63v-4.3c0-.81.3-1.42 1-1.78C6.1 5.7 10.3 3.7 12 3.7ZM12 9.4v4.9m0 3.25v.1" stroke-width="1.64"/>"#
        }
        "shield-alert" => {
            r#"<path d="m10.3 2.9-5 2.25c-1 .5-1.6 1-1.6 2.5v4.2c0 5.4 4.3 8.3 7.3 9.5a3.2 3.2 0 0 0 2 0c3-1.2 7.3-4.1 7.3-9.5v-4.2c0-1.5-.6-2-1.6-2.5l-5-2.25a4 4 0 0 0-3.4 0Z" fill="currentColor" fill-opacity=".12"/><path d="M12 8v5m0 2.6v.2"/>"#
        }
        "chevron-left" => r#"<path d="m14.5 5-7 7 7 7"/>"#,
        "chevron-right" => r#"<path d="m9.5 5 7 7-7 7"/>"#,
        "loader-circle" => {
            r#"<circle cx="12" cy="12" r="8.75" opacity=".26" stroke-width="2.6"/><path d="M12 3.25A8.75 8.75 0 0 1 20.75 12" stroke-width="2.6"/><path d="M20.75 12A8.75 8.75 0 0 1 12 20.75" stroke-width="2.6" opacity=".6"/>"#
        }
        "message-square" => {
            r#"<path d="M6 3.5h10A4 4 0 0 1 20 7.5v6a4 4 0 0 1-4 4h-1.5l-3.8 3.3a1.1 1.1 0 0 1-1.7-.9v-2.4H7a4 4 0 0 1-3.8-3M4 4l.8 2.2L7 7l-2.2.8L4 10l-.8-2.2L1 7l2.2-.8Z"/>"#
        }
        "mcp-badge" => {
            r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" d="M6.8 2.2h10.4a2.9 2.9 0 0 1 2.9 2.9v16.1a.9.9 0 0 1-1.45.72L12 16.95l-6.65 4.97a.9.9 0 0 1-1.45-.72V5.1a2.9 2.9 0 0 1 2.9-2.9Zm5.2 4.1 1.32 2.68 2.96.43-2.14 2.08.5 2.94L12 13.04l-2.64 1.39.5-2.94-2.14-2.08 2.96-.43L12 6.3Z"/>"#
        }
        "sources-link" => {
            r#"<circle cx="7.5" cy="16.5" r="3.2"/><circle cx="16.5" cy="7.5" r="3.2"/><path d="m9.8 14.2 4.4-4.4"/>"#
        }
        "braces" => {
            r#"<path d="M8.5 4.5C6.8 4.5 6 5.4 6 7v3c0 1.1-.6 1.8-1.6 2 1 .2 1.6.9 1.6 2v3c0 1.6.8 2.5 2.5 2.5m7-15c1.7 0 2.5.9 2.5 2.5v3c0 1.1.6 1.8 1.6 2-1 .2-1.6.9-1.6 2v3c0 1.6-.8 2.5-2.5 2.5"/>"#
        }
        _ => return None,
    })
}
impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == "codex-caption.svg" {
            return Ok(Some(Cow::Borrowed(CAPTION.as_bytes())));
        }
        if let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            if let Some(rest) = name.strip_prefix("agent-emblem-")
                && let Some((index, mode)) = rest.rsplit_once('-')
                && let Ok(index) = index.parse::<usize>()
                && matches!(mode, "dark" | "light")
                && let Some(markup) = agent_emblem(index, mode == "light")
            {
                return Ok(Some(Cow::Owned(markup.into_bytes())));
            }
            if let Some(body) = drawing(name) {
                let markup = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
                );
                return Ok(Some(Cow::Owned(markup.into_bytes())));
            }
            if let Some(bytes) = gpui_kit_assets::AllAssets.load(path)? {
                if let Ok(source) = std::str::from_utf8(&bytes) {
                    let width = match name {
                        "x" | "square" | "minus" => "1.45",
                        "plus" | "mic" | "infinity" => "2.15",
                        "search" => "1.45",
                        _ => "1.65",
                    };
                    let source =
                        source.replace("stroke-width=\"2\"", &format!("stroke-width=\"{width}\""));
                    return Ok(Some(Cow::Owned(source.into_bytes())));
                }
                return Ok(Some(bytes));
            }
        }
        gpui_kit_assets::AllAssets.load(path)
    }
    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut list = gpui_kit_assets::AllAssets.list(path)?;
        for name in ["icons/dot-link.svg", "icons/history.svg"] {
            if name.starts_with(path) {
                list.push(name.into())
            }
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{AGENT_EMBLEM_COUNT, Icons};
    use gpui::AssetSource;

    #[test]
    fn loads_all_polychrome_agent_emblems() {
        for index in 0..AGENT_EMBLEM_COUNT {
            for mode in ["dark", "light"] {
                let path = format!("icons/agent-emblem-{index}-{mode}.svg");
                let bytes = Icons
                    .load(&path)
                    .expect("asset load succeeds")
                    .expect("emblem exists");
                let svg = std::str::from_utf8(&bytes).expect("valid utf-8 svg");
                assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
                assert!(svg.contains("<linearGradient"));
                assert!(svg.contains("width=\"48\""));
            }
        }
    }
}
