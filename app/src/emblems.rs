pub const AGENT_EMBLEM_COUNT: usize = 16;

/// 16 multi-layered stained-glass subagent emblems modeled directly on official
/// Codex Desktop `yP7T` palettes and layered translucent geometry (dark & light).
/// Every emblem is optically normalized to the same ~14.2/16 diameter centered at (8, 8)
/// so circular, clover, and rosette variants share identical visual weight at 14-22 px.
pub fn agent_emblem(index: usize, light: bool) -> Option<String> {
    // Exact official `yP7T` luminous gradient stops:
    // (top_light, vibrant_mid, specular_tint, dark_stroke, light_stroke)
    const PALETTES: [(&str, &str, &str, &str, &str); AGENT_EMBLEM_COUNT] = [
        // 00: Amber Octa-Rosette (be806a0053d6)
        ("#FFB455", "#FF9C2C", "#FFE5B8", "#CE7D32", "#FFFFFF"),
        // 01: Rose 4-Petal Blossom (fbade9c51600)
        ("#F886B7", "#EE569F", "#FFD4E8", "#A92F66", "#FFFFFF"),
        // 02: Sky-Cobalt Sculpted Clover (be97c010a322)
        ("#7CB6FF", "#3689EB", "#D4E8FF", "#1E4B9E", "#FFFFFF"),
        // 03: Coral-Crimson 4-Orb Cluster (9575438397a4)
        ("#FF6C6F", "#FA6062", "#FFD1D2", "#9A2628", "#FFFFFF"),
        // 04: Cyan-Teal Quadrant Pinwheel (cfb2ed7d2387)
        ("#75D9E9", "#1895AA", "#CCF7FD", "#0E6270", "#FFFFFF"),
        // 05: Lilac Torus Cross-Ring (1000c8981120)
        ("#CDBDEA", "#9E90BF", "#EFE8FA", "#5C3C78", "#FFFFFF"),
        // 06: Mint-Emerald Concentric Bloom (789d8a305e3d)
        ("#91E8C7", "#42BA96", "#D9FFF0", "#2A8565", "#FFFFFF"),
        // 07: Leaf-Lime Layered Flower (9bd23e610bec)
        ("#A9E597", "#7DCC60", "#E3FCD8", "#3B8C2A", "#FFFFFF"),
        // 08: Lemon-Gold 8-Ray Spark (ca2878fb16f6)
        ("#FFE742", "#FFCD0F", "#FFF8C2", "#A07E20", "#FFFFFF"),
        // 09: Violet 6-Petal Lotus (4ae14032b3d6)
        ("#B99EF8", "#A47AF5", "#E8DCFF", "#5E3299", "#FFFFFF"),
        // 10: Gold Layered Diamond Bloom (93aecf69dfcd)
        ("#FFE742", "#FFCD0F", "#FFF6B8", "#A07E20", "#FFFFFF"),
        // 11: Tangerine Pinwheel Blossom (81c89f374c47)
        ("#FFB455", "#FF9C2C", "#FFE4B5", "#CE7D32", "#FFFFFF"),
        // 12: Crimson Overlapping Trefoil (aa6b4febb20c)
        ("#FF6C6F", "#FA6062", "#FFD4D5", "#9A2628", "#FFFFFF"),
        // 13: Rose 5-Petal Crown (ccf81e82dd70)
        ("#F886B7", "#EE569F", "#FFD6EA", "#A92F66", "#FFFFFF"),
        // 14: Lavender Double-Ring Clover (2cca1967738a)
        ("#B99EF8", "#A47AF5", "#E9DFFF", "#5E3299", "#FFFFFF"),
        // 15: Azure Layered Petal Star (1b6b32da822e)
        ("#7CB6FF", "#3689EB", "#D6E9FF", "#1E4B9E", "#FFFFFF"),
    ];
    let &(c_hi, c_mid, c_glow, s_dark, s_light) = PALETTES.get(index)?;
    let stroke = if light { s_light } else { s_dark };
    let gloss = r#"stroke="white" stroke-opacity="0.34" stroke-width="0.36""#;
    let body = match index {
        // 00: 8-petal rotated diamond rosette (extent 1.0..15.0)
        0 => format!(
            r#"<g opacity="0.84"><rect x="8" y="1.05" width="4.95" height="4.95" rx="1.1" transform="rotate(45 8 1.05)" fill="url(#g1)" stroke="{stroke}" stroke-width="0.44"/></g>
<g opacity="0.84"><rect x="14.95" y="8" width="4.95" height="4.95" rx="1.1" transform="rotate(135 14.95 8)" fill="url(#g2)" stroke="{stroke}" stroke-width="0.44"/></g>
<g opacity="0.84"><rect x="8" y="14.95" width="4.95" height="4.95" rx="1.1" transform="rotate(225 8 14.95)" fill="url(#g1)" stroke="{stroke}" stroke-width="0.44"/></g>
<g opacity="0.84"><rect x="1.05" y="8" width="4.95" height="4.95" rx="1.1" transform="rotate(-45 1.05 8)" fill="url(#g2)" stroke="{stroke}" stroke-width="0.44"/></g>
<g opacity="0.76"><rect x="5.5" y="2.45" width="5.0" height="5.0" rx="1.1" fill="url(#g2)" stroke="{stroke}" stroke-width="0.42"/></g>
<g opacity="0.76"><rect x="8.55" y="5.5" width="5.0" height="5.0" rx="1.1" fill="url(#g1)" stroke="{stroke}" stroke-width="0.42"/></g>
<g opacity="0.76"><rect x="5.5" y="8.55" width="5.0" height="5.0" rx="1.1" fill="url(#g2)" stroke="{stroke}" stroke-width="0.42"/></g>
<g opacity="0.76"><rect x="2.45" y="5.5" width="5.0" height="5.0" rx="1.1" fill="url(#g1)" stroke="{stroke}" stroke-width="0.42"/></g>
<circle cx="8" cy="8" r="2.0" fill="{c_glow}" fill-opacity="0.78" {gloss}/>"#
        ),
        // 01: 4-petal translucent blossom clover (extent 1.05..14.95)
        1 => format!(
            r#"<circle cx="8" cy="4.75" r="3.7" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.25" cy="8" r="3.7" fill="url(#g2)" opacity="0.58" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="8" cy="11.25" r="3.7" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="4.75" cy="8" r="3.7" fill="url(#g2)" opacity="0.58" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="8" cy="4.75" r="3.05" fill="none" {gloss}/>
<circle cx="8" cy="8" r="1.8" fill="{c_glow}" fill-opacity="0.68"/>"#
        ),
        // 02: Sculpted 4-arc sky clover (extent 1.05..14.95)
        2 => format!(
            r#"<circle cx="5.0" cy="5.0" r="3.95" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.0" cy="5.0" r="3.95" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="5.0" cy="11.0" r="3.95" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.0" cy="11.0" r="3.95" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="8" cy="8" r="2.35" fill="{c_glow}" fill-opacity="0.72" {gloss}/>"#
        ),
        // 03: 4-orb floral cluster with concentric rings (extent 1.1..14.9)
        3 => format!(
            r#"<circle cx="4.75" cy="4.75" r="3.65" fill="url(#g1)" opacity="0.76" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.25" cy="11.25" r="3.65" fill="url(#g1)" opacity="0.76" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="4.75" cy="11.25" r="3.65" fill="url(#g2)" opacity="0.94" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.25" cy="4.75" r="3.65" fill="url(#g2)" opacity="0.94" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="4.75" cy="4.75" r="1.75" fill="{c_glow}" fill-opacity="0.40" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="11.25" cy="4.75" r="1.75" fill="{c_glow}" fill-opacity="0.50" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="4.75" cy="11.25" r="1.75" fill="{c_glow}" fill-opacity="0.50" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="11.25" cy="11.25" r="1.75" fill="{c_glow}" fill-opacity="0.40" stroke="{stroke}" stroke-width="0.42"/>"#
        ),
        // 04: Layered quadrant pinwheel iris (extent 1.05..14.95)
        4 => format!(
            r#"<path d="M8 8V1.05A6.95 6.95 0 0 1 14.95 8H8Z" fill="url(#g1)" opacity="0.72" stroke="{stroke}" stroke-width="0.44"/>
<path d="M8 8V3.45A4.55 4.55 0 0 1 12.55 8H8Z" fill="url(#g2)" opacity="0.95" stroke="{stroke}" stroke-width="0.42"/>
<path d="M8 8V14.95A6.95 6.95 0 0 1 1.05 8H8Z" fill="url(#g1)" opacity="0.72" stroke="{stroke}" stroke-width="0.44"/>
<path d="M8 8V12.55A4.55 4.55 0 0 1 3.45 8H8Z" fill="url(#g2)" opacity="0.95" stroke="{stroke}" stroke-width="0.42"/>
<path d="M8 8H2.05A5.95 5.95 0 0 1 8 2.05V8Z" fill="url(#g2)" opacity="0.56" stroke="{stroke}" stroke-width="0.42"/>
<path d="M8 8H13.95A5.95 5.95 0 0 1 8 13.95V8Z" fill="url(#g2)" opacity="0.56" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="1.55" fill="{c_glow}" fill-opacity="0.90" {gloss}/>"#
        ),
        // 05: Gradient torus ring with translucent cross-capsules (extent 1.05..14.95)
        5 => format!(
            r#"<path fill-rule="evenodd" d="M8 1.65A6.35 6.35 0 1 1 8 14.35A6.35 6.35 0 1 1 8 1.65ZM8 4.9A3.1 3.1 0 1 0 8 11.1A3.1 3.1 0 1 0 8 4.9Z" fill="url(#g1)" stroke="{stroke}" stroke-width="0.44"/>
<rect x="6.85" y="1.05" width="2.3" height="13.9" rx="1.15" fill="url(#g2)" opacity="0.72" stroke="{stroke}" stroke-width="0.42"/>
<rect x="1.05" y="6.85" width="13.9" height="2.3" rx="1.15" fill="url(#g2)" opacity="0.72" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="1.4" fill="{c_glow}" fill-opacity="0.90" {gloss}/>"#
        ),
        // 06: Nested concentric emerald crescent bloom (full optical r=7.05 to match clovers)
        6 => format!(
            r#"<circle cx="8" cy="8" r="7.0" fill="url(#g1)" stroke="{stroke}" stroke-width="0.38"/>
<circle cx="8" cy="8" r="6.75" fill="none" stroke="white" stroke-opacity="0.28" stroke-width="0.32"/>
<circle cx="8" cy="9.9" r="5.1" fill="url(#g2)" opacity="0.86" stroke="{stroke}" stroke-width="0.40"/>
<circle cx="8" cy="11.85" r="3.15" fill="{c_glow}" opacity="0.76" stroke="{stroke}" stroke-width="0.38"/>
<ellipse cx="6.0" cy="4.0" rx="2.25" ry="0.95" transform="rotate(-24 6.0 4.0)" fill="white" opacity="0.40"/>"#
        ),
        // 07: Leaf-lime layered diagonal bloom (normalized w=12.2, rotated extent 1.0..15.0)
        7 => format!(
            r#"<rect x="1.9" y="1.9" width="12.2" height="12.2" rx="4.05" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<rect x="1.9" y="1.9" width="12.2" height="12.2" rx="4.05" transform="rotate(45 8 8)" fill="url(#g2)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="3.45" fill="{c_glow}" fill-opacity="0.62" stroke="{stroke}" stroke-width="0.40"/>
<circle cx="8" cy="8" r="1.6" fill="url(#g1)" {gloss}/>"#
        ),
        // 08: 8-ray radiant gold spark (extent 1.0..15.0)
        8 => format!(
            r#"<path d="M8 1.0L9.9 6.1L15.0 8L9.9 9.9L8 15.0L6.1 9.9L1.0 8L6.1 6.1Z" fill="url(#g1)" opacity="0.92" stroke="{stroke}" stroke-width="0.44"/>
<path d="M8 1.9L9.6 6.4L14.1 8L9.6 9.6L8 14.1L6.4 9.6L1.9 8L6.4 6.4Z" transform="rotate(45 8 8)" fill="url(#g2)" opacity="0.74" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="2.1" fill="{c_glow}" fill-opacity="0.88" {gloss}/>"#
        ),
        // 09: 6-petal violet lotus star (extent 1.0..15.0)
        9 => format!(
            r#"<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" transform="rotate(60 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" transform="rotate(120 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" transform="rotate(180 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" transform="rotate(240 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.35" rx="2.8" ry="3.55" transform="rotate(300 8 8)" fill="url(#g2)" opacity="0.70" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="2.15" fill="{c_glow}" fill-opacity="0.86" {gloss}/>"#
        ),
        // 10: Nested gold diamond bloom (centered at 8,8; rotated extent 1.0..15.0)
        10 => format!(
            r#"<rect x="2.4" y="2.4" width="11.2" height="11.2" rx="2.4" transform="rotate(45 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.44"/>
<rect x="4.3" y="4.3" width="7.4" height="7.4" rx="1.7" transform="rotate(45 8 8)" fill="url(#g2)" opacity="0.82" stroke="{stroke}" stroke-width="0.42"/>
<rect x="6.1" y="6.1" width="3.8" height="3.8" rx="0.95" transform="rotate(45 8 8)" fill="{c_glow}" fill-opacity="0.92" {gloss}/>"#
        ),
        // 11: Tangerine 4-blade pinwheel flower (extent 1.05..14.95)
        11 => format!(
            r#"<ellipse cx="8" cy="4.45" rx="3.15" ry="3.4" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.45" rx="3.15" ry="3.4" transform="rotate(90 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.45" rx="3.15" ry="3.4" transform="rotate(180 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="4.45" rx="3.15" ry="3.4" transform="rotate(270 8 8)" fill="url(#g2)" opacity="0.66" stroke="{stroke}" stroke-width="0.42"/>
<rect x="6.2" y="6.2" width="3.6" height="3.6" rx="1.0" transform="rotate(45 8 8)" fill="{c_glow}" fill-opacity="0.86" {gloss}/>"#
        ),
        // 12: Overlapping 3-lobe crimson trefoil (extent 1.05..14.95)
        12 => format!(
            r#"<circle cx="8" cy="5.0" r="3.95" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="5.0" cy="10.55" r="3.95" fill="url(#g2)" opacity="0.78" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="11.0" cy="10.55" r="3.95" fill="url(#g1)" opacity="0.78" stroke="{stroke}" stroke-width="0.44"/>
<circle cx="8" cy="8.45" r="2.2" fill="{c_glow}" fill-opacity="0.80" {gloss}/>"#
        ),
        // 13: 5-petal rose floral crown (extent 1.05..14.95)
        13 => format!(
            r#"<circle cx="8" cy="4.45" r="3.4" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.45" r="3.4" transform="rotate(72 8 8)" fill="url(#g2)" opacity="0.72" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.45" r="3.4" transform="rotate(144 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.45" r="3.4" transform="rotate(216 8 8)" fill="url(#g2)" opacity="0.72" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.45" r="3.4" transform="rotate(288 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="2.15" fill="{c_glow}" fill-opacity="0.88" {gloss}/>"#
        ),
        // 14: Diagonal 4-petal double-ring lavender clover (axis extent ~1.0..15.0)
        14 => format!(
            r#"<ellipse cx="8" cy="3.8" rx="3.45" ry="4.35" transform="rotate(45 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="3.8" rx="3.45" ry="4.35" transform="rotate(135 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="3.8" rx="3.45" ry="4.35" transform="rotate(225 8 8)" fill="url(#g1)" opacity="0.86" stroke="{stroke}" stroke-width="0.42"/>
<ellipse cx="8" cy="3.8" rx="3.45" ry="4.35" transform="rotate(315 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="2.9" fill="none" stroke="{c_glow}" stroke-opacity="0.86" stroke-width="0.58"/>
<circle cx="8" cy="8" r="1.55" fill="{c_glow}" fill-opacity="0.92"/>"#
        ),
        // 15: Azure 6-circle geometric bloom (extent 1.0..15.0)
        15 => format!(
            r#"<circle cx="8" cy="4.2" r="3.25" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.2" r="3.25" transform="rotate(60 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.2" r="3.25" transform="rotate(120 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.2" r="3.25" transform="rotate(180 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.2" r="3.25" transform="rotate(240 8 8)" fill="url(#g1)" opacity="0.84" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="4.2" r="3.25" transform="rotate(300 8 8)" fill="url(#g2)" opacity="0.68" stroke="{stroke}" stroke-width="0.42"/>
<circle cx="8" cy="8" r="2.2" fill="{c_glow}" fill-opacity="0.88" {gloss}/>"#
        ),
        _ => return None,
    };
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 16 16" fill="none">
<defs>
<linearGradient id="g1" x1="1.5" y1="1.5" x2="14.5" y2="14.5" gradientUnits="userSpaceOnUse">
<stop stop-color="{c_hi}"/>
<stop offset="1" stop-color="{c_mid}"/>
</linearGradient>
<linearGradient id="g2" x1="14.5" y1="1.5" x2="1.5" y2="14.5" gradientUnits="userSpaceOnUse">
<stop stop-color="{c_glow}"/>
<stop offset="0.45" stop-color="{c_hi}"/>
<stop offset="1" stop-color="{c_mid}"/>
</linearGradient>
</defs>
{body}
</svg>"#
    ))
}
