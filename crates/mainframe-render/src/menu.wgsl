// MAINFRAME — Apple Smoked-Glass Floating Context Menu Shader (#101114 / #17181D / #D2A373)

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv_px: vec2<f32>,
}

struct MenuUniforms {
    resolution: vec2<f32>,
    scale: f32,
    open_t: f32,
    main_rect: vec4<f32>,     // cx, cy, half_w, half_h
    sub_rect: vec4<f32>,      // cx, cy, half_w, half_h
    sel_main: vec4<f32>,      // cx, cy, half_w, half_h
    sel_sub: vec4<f32>,       // cx, cy, half_w, half_h
    fx: vec4<f32>,            // sub_t, has_main_sel, has_sub_sel, click_flash
    seps_y: vec4<f32>,        // up to 4 hairline separator local y coords (<=0 = inactive)
    chevrons_y: vec4<f32>,    // up to 3 parent chevron y coords (<=0 = inactive), w = main_right_x
    chevron_active: vec4<f32>,// idx 0..2 active glow, w = unused
}

@group(0) @binding(0)
var<uniform> u: MenuUniforms;

const GRAPHITE_DEEP: vec3<f32> = vec3<f32>(0.0052, 0.0056, 0.0070);
const GRAPHITE_SURFACE: vec3<f32> = vec3<f32>(0.0086, 0.0091, 0.0123);
const GRAPHITE_HOVER: vec3<f32> = vec3<f32>(0.022, 0.023, 0.030);
const COOL_WHITE: vec3<f32> = vec3<f32>(0.880, 0.900, 0.935);
const CHAMPAGNE: vec3<f32> = vec3<f32>(0.625, 0.375, 0.185);

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[idx];
    var out: VertexOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    out.uv_px = uv * u.resolution;
    return out;
}

fn sd_round_box(p: vec2<f32>, center: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p - center) - (half_size - vec2<f32>(r));
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_chevron_right(p: vec2<f32>, c: vec2<f32>, px: f32) -> f32 {
    let q = p - c;
    // Upper stroke (-2,-3) -> (1.5,0) and lower stroke (-2,3) -> (1.5,0)
    let aq = vec2<f32>(q.x, abs(q.y));
    let a = vec2<f32>(-1.6 * px, 3.0 * px);
    let b = vec2<f32>(1.6 * px, 0.0);
    let pa = aq - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - 0.65 * px;
}

fn shade_menu_panel(p: vec2<f32>, rect: vec4<f32>, alpha: f32, flash: f32) -> vec4<f32> {
    if rect.z <= 2.0 || rect.w <= 2.0 || alpha <= 0.01 {
        return vec4<f32>(0.0);
    }
    let px = u.scale;
    let r = 13.0 * px;
    let d = sd_round_box(p, rect.xy, rect.zw, r);
    let d_drop = sd_round_box(p - vec2<f32>(0.0, 4.0 * px), rect.xy, rect.zw, r);

    let s_amb = exp(-max(d - 0.5 * px, 0.0) / (9.0 * px)) * 0.28 * smoothstep(24.0 * px, 0.0, max(d, 0.0));
    let s_drop = exp(-max(d_drop, 0.0) / (11.0 * px)) * 0.26 * smoothstep(28.0 * px, 0.0, max(d_drop, 0.0));
    let shadow_alpha = clamp(max(s_amb, s_drop), 0.0, 0.44) * alpha;

    let fill_mask = 1.0 - smoothstep(-0.5 * px, 0.5 * px, d);
    if fill_mask <= 0.0005 && shadow_alpha <= 0.0005 {
        return vec4<f32>(0.0);
    }

    let local = (p - rect.xy) / max(rect.zw, vec2<f32>(1.0));
    let top_f = clamp(0.5 - local.y * 0.5, 0.0, 1.0);
    var surface = mix(GRAPHITE_DEEP, GRAPHITE_SURFACE, pow(top_f, 1.55));
    surface += vec3<f32>(0.004, 0.0042, 0.005) * flash;

    let rim = smoothstep(-1.1 * px, -0.15 * px, d) * (1.0 - smoothstep(-0.15 * px, 0.35 * px, d));
    let top_glint = smoothstep(-0.2, 0.96, top_f) * smoothstep(-3.0 * px, -0.3 * px, d) * (1.0 - smoothstep(-0.3 * px, 0.3 * px, d));
    let rim_col = mix(vec3<f32>(0.12, 0.125, 0.145), mix(COOL_WHITE * 0.42, CHAMPAGNE * 0.85, flash * 0.4), pow(top_f, 1.35));
    surface = mix(surface, rim_col, rim * mix(0.10, 0.24, pow(top_f, 1.3)));
    surface += COOL_WHITE * top_glint * 0.04;

    let total_alpha = clamp(max(shadow_alpha, fill_mask * 0.96 * alpha), 0.0, 1.0);
    let rgb = mix(vec3<f32>(0.001, 0.001, 0.0015), surface, fill_mask);
    return vec4<f32>(rgb * total_alpha, total_alpha);
}

fn overlay_row_sel(base: vec4<f32>, p: vec2<f32>, rect: vec4<f32>, px: f32, alpha: f32, flash: f32) -> vec4<f32> {
    if rect.z <= 2.0 || rect.w <= 2.0 || alpha <= 0.01 {
        return base;
    }
    let d = sd_round_box(p, rect.xy, rect.zw, 7.0 * px);
    let m = 1.0 - smoothstep(-0.48 * px, 0.48 * px, d);
    if m <= 0.001 {
        return base;
    }
    let rim = smoothstep(-1.0 * px, -0.15 * px, d) * (1.0 - smoothstep(-0.15 * px, 0.30 * px, d));
    let fill = mix(GRAPHITE_HOVER, CHAMPAGNE * 0.08, flash * 0.7);
    let col = mix(fill, mix(COOL_WHITE * 0.45, CHAMPAGNE * 0.95, 0.42 + flash * 0.45), rim * 0.28);
    let a = m * alpha * 0.94;
    return vec4<f32>(base.rgb * (1.0 - a) + col * a, max(base.a, a));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = in.uv_px;
    let px = u.scale;
    let open_t = clamp(u.open_t, 0.0, 1.0);
    let sub_t = clamp(u.fx.x, 0.0, 1.0);
    let flash = clamp(u.fx.w, 0.0, 1.0);

    var c_main = shade_menu_panel(p, u.main_rect, open_t, flash);
    if c_main.a > 0.001 && sd_round_box(p, u.main_rect.xy, u.main_rect.zw, 13.0 * px) < 0.0 {
        if u.fx.y > 0.5 {
            c_main = overlay_row_sel(c_main, p, u.sel_main, px, open_t, flash);
        }
        // Subtle hairline separators
        let seps = array<f32, 4>(u.seps_y.x, u.seps_y.y, u.seps_y.z, u.seps_y.w);
        for (var i = 0; i < 4; i = i + 1) {
            if seps[i] > 1.0 {
                let d_sep = sd_round_box(p, vec2<f32>(u.main_rect.x, seps[i]), vec2<f32>(u.main_rect.z - 12.0 * px, 0.42 * px), 0.3 * px);
                let sm = (1.0 - smoothstep(-0.4 * px, 0.4 * px, d_sep)) * open_t;
                c_main = vec4<f32>(c_main.rgb + vec3<f32>(0.070, 0.072, 0.084) * sm * c_main.a, c_main.a);
            }
        }
        // Parent submenu chevron triangles
        let chevs = array<f32, 3>(u.chevrons_y.x, u.chevrons_y.y, u.chevrons_y.z);
        let ch_act = array<f32, 3>(u.chevron_active.x, u.chevron_active.y, u.chevron_active.z);
        for (var i = 0; i < 3; i = i + 1) {
            if chevs[i] > 1.0 {
                let d_ch = sd_chevron_right(p, vec2<f32>(u.chevrons_y.w, chevs[i]), px);
                let cm = (1.0 - smoothstep(-0.42 * px, 0.42 * px, d_ch)) * open_t;
                let ch_col = mix(vec3<f32>(0.42, 0.44, 0.49), CHAMPAGNE * 1.15, clamp(ch_act[i], 0.0, 1.0));
                c_main = vec4<f32>(c_main.rgb + ch_col * cm * c_main.a, c_main.a);
            }
        }
    }

    var c_sub = vec4<f32>(0.0);
    if sub_t > 0.01 && u.sub_rect.z > 2.0 {
        c_sub = shade_menu_panel(p, u.sub_rect, sub_t * open_t, flash * 0.5);
        if c_sub.a > 0.001 && sd_round_box(p, u.sub_rect.xy, u.sub_rect.zw, 13.0 * px) < 0.0 {
            if u.fx.z > 0.5 {
                c_sub = overlay_row_sel(c_sub, p, u.sel_sub, px, sub_t * open_t, flash);
            }
        }
    }

    return c_main + c_sub * (1.0 - c_main.a);
}
