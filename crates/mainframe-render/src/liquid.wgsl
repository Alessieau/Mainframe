// MAINFRAME — Gateway Smoked Graphite Glass & Real-Audio Liquid Physics Compositor
// Palette (linear values calibrated for Bgra8UnormSrgb):
// - Deep Graphite Base   #101114 -> (0.0052, 0.0056, 0.0070)
// - Smoked Glass Surface #17181D -> (0.0086, 0.0091, 0.0123)
// - Secondary Gray       #A1A1AA -> (0.356, 0.356, 0.402)
// - Off-White Primary    #F5F5F7 -> (0.913, 0.913, 0.930)
// - Champagne Micro-Edge #D2A373 -> (0.625, 0.375, 0.185) [used sparingly for active accents]

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv_px: vec2<f32>,
}

struct BarUniforms {
    resolution: vec2<f32>,
    scale: f32,
    time: f32,
    flags: vec4<f32>,        // audio_rms, expand_t, palette_t, media_playing
    flags2: vec4<f32>,       // layout_morph (0..1), link_val (0..1), media_progress, vol_smooth (0..1)
    flags3: vec4<f32>,       // has_artwork, call_active, cpu_smooth, ram_smooth
    audio_bands: vec4<f32>,  // rms, bass, mids, highs (real FFT energy)
    audio_phases: vec4<f32>, // bass_phase, mid_phase, high_phase, crest
    radii: vec4<f32>,        // left_r, center_r, right_r, glass_opacity
    anim: vec4<f32>,         // star_spin_rad, vol_pulse, center_vel_norm, is_secondary_surface
    hover_l: vec4<f32>,      // hover_star, hover_link, hover_layout, hover_center
    hover_r: vec4<f32>,      // hover_telemetry, hover_net, hover_power, hover_vol
    hover_ws_a: vec4<f32>,   // hover_ws[0..4]
    hover_ws_b: vec4<f32>,   // hover_ws[4..8]
    misc_state: vec4<f32>,   // hover_ws[8], power_accent (0..1), press_amount, reduced_motion
    ws_slider: vec4<f32>,    // cx, cy, half_w, vel_stretch
    left_rect: vec4<f32>,
    center_rect: vec4<f32>,
    right_rect: vec4<f32>,
    star_pos: vec4<f32>,     // cx, cy, outer_r, inner_r
    link_pos: vec4<f32>,     // cx, cy, ws_count, occ_mask
    layout_pill: vec4<f32>,
    telemetry_pill: vec4<f32>,
    network_pill: vec4<f32>,
    power_pill: vec4<f32>,
    volume_pill: vec4<f32>,
    ws_flags: vec4<f32>,     // muted, picker_open, pal_sel_y, pal_sel_stretch
    card_rects: array<vec4<f32>, 4>,
    card_kinds: vec4<f32>,
    card_close: array<vec4<f32>, 4>,
    plus_btn_rect: vec4<f32>,
    picker_rects: array<vec4<f32>, 4>,
    timer_btns: vec4<f32>,
    task_checks: vec4<f32>,
    palette_rect: vec4<f32>,
    palette_sel_rect: vec4<f32>,
    accent_tint: vec4<f32>,  // cover ambient rgb, w=strength
    island_fx: vec4<f32>,    // island_impulse, picker_reveal, plus_hover, press_flash
    media_fx: vec4<f32>,     // play_morph, skip_nudge, btn_scale_prev, btn_scale_play
    media_fx2: vec4<f32>,    // btn_scale_next, hover_prev, hover_play, hover_next
    timer_fx: vec4<f32>,     // btn_scale_0, btn_scale_1, btn_scale_2, timer_flash
    timer_hover: vec4<f32>,  // hover_0, hover_1, hover_2, reserved
    task_flash: vec4<f32>,   // row_flash[0..4]
    task_hover: vec4<f32>,   // row_hover[0..4]
    card_scale_alpha: array<vec4<f32>, 4>, // scale, alpha, card_hover, close_hover
    ghost_card: vec4<f32>,   // exiting deleted card rect
    ghost_fx: vec4<f32>,     // ghost_kind, ghost_scale, ghost_alpha, 0
    picker_hover: vec4<f32>, // picker hover[0..4]
    controls_pill: vec4<f32>,
    star_menu_rect: vec4<f32>,
    star_sel_rect: vec4<f32>,
    star_menu_fx: vec4<f32>, // star_t, star_has_hover, hover_controls, vol_reveal
    ctrl_rect: vec4<f32>,
    ctrl_tiles: array<vec4<f32>, 4>,     // net, bt, wall, disp
    ctrl_pwr_rects: array<vec4<f32>, 3>, // ECO, BAL, PERF
    ctrl_audio_rect: vec4<f32>,
    ctrl_fx: vec4<f32>,      // ctrl_t, net_connected, ctrl_pwr_slider_x, active_pwr_idx
    ctrl_hover: vec4<f32>,   // h_net, h_bt, h_wall, h_disp
    ctrl_hover2: vec4<f32>,  // h_pwr0, h_pwr1, h_pwr2, h_audio
    clock_rect: vec4<f32>,
    right_fx: vec4<f32>,     // hover_clock, net_is_wifi, 0, 0
    greeting_fx: vec4<f32>,  // kind (0=none, 1=hello, 2=goodbye), alpha, draw_progress, glow_boost
}

@group(0) @binding(0)
var<uniform> u: BarUniforms;
@group(0) @binding(1)
var art_tex: texture_2d<f32>;
@group(0) @binding(2)
var art_samp: sampler;

const GRAPHITE_DEEP: vec3<f32> = vec3<f32>(0.0052, 0.0056, 0.0070);
const GRAPHITE_SURFACE: vec3<f32> = vec3<f32>(0.0086, 0.0091, 0.0123);
const GRAPHITE_INNER: vec3<f32> = vec3<f32>(0.0138, 0.0148, 0.0196);
const COOL_WHITE: vec3<f32> = vec3<f32>(0.880, 0.900, 0.935);
const CHAMPAGNE: vec3<f32> = vec3<f32>(0.625, 0.375, 0.185);
const HAIRLINE_COOL: vec3<f32> = vec3<f32>(0.24, 0.25, 0.29);

var<private> HELLO_PTS: array<vec2<f32>, 100> = array<vec2<f32>, 100>(
    vec2<f32>(-2.2766, 0.4894), vec2<f32>(-2.1212, 0.4387), vec2<f32>(-1.9664, 0.3860), vec2<f32>(-1.8147, 0.3252), vec2<f32>(-1.6711, 0.2474),
    vec2<f32>(-1.5353, 0.1564), vec2<f32>(-1.4043, 0.0587), vec2<f32>(-1.2776, -0.0446), vec2<f32>(-1.1572, -0.1551), vec2<f32>(-1.0545, -0.2814),
    vec2<f32>(-1.0034, -0.4351), vec2<f32>(-1.0476, -0.5816), vec2<f32>(-1.2025, -0.5782), vec2<f32>(-1.3005, -0.4499), vec2<f32>(-1.3679, -0.3010),
    vec2<f32>(-1.4279, -0.1490), vec2<f32>(-1.4851, 0.0042), vec2<f32>(-1.5402, 0.1581), vec2<f32>(-1.5904, 0.3137), vec2<f32>(-1.6364, 0.4706),
    vec2<f32>(-1.6481, 0.5565), vec2<f32>(-1.5584, 0.4199), vec2<f32>(-1.4598, 0.2895), vec2<f32>(-1.3368, 0.1827), vec2<f32>(-1.1940, 0.1037),
    vec2<f32>(-1.0363, 0.0702), vec2<f32>(-0.9387, 0.1937), vec2<f32>(-0.8901, 0.3496), vec2<f32>(-0.8834, 0.5125), vec2<f32>(-0.7757, 0.5884),
    vec2<f32>(-0.6220, 0.5334), vec2<f32>(-0.4708, 0.4714), vec2<f32>(-0.3194, 0.4098), vec2<f32>(-0.1714, 0.3404), vec2<f32>(-0.0452, 0.2400),
    vec2<f32>(-0.0232, 0.0834), vec2<f32>(-0.1584, 0.0101), vec2<f32>(-0.3052, 0.0747), vec2<f32>(-0.4019, 0.2057), vec2<f32>(-0.4279, 0.3628),
    vec2<f32>(-0.3633, 0.5118), vec2<f32>(-0.2307, 0.5938), vec2<f32>(-0.0719, 0.5607), vec2<f32>(0.0744, 0.4884), vec2<f32>(0.2089, 0.3956),
    vec2<f32>(0.3350, 0.2916), vec2<f32>(0.4526, 0.1781), vec2<f32>(0.5602, 0.0552), vec2<f32>(0.6493, -0.0817), vec2<f32>(0.7251, -0.2265),
    vec2<f32>(0.7879, -0.3774), vec2<f32>(0.8164, -0.5351), vec2<f32>(0.6757, -0.5938), vec2<f32>(0.5498, -0.5049), vec2<f32>(0.4804, -0.3571),
    vec2<f32>(0.4212, -0.2048), vec2<f32>(0.3680, -0.0502), vec2<f32>(0.3232, 0.1070), vec2<f32>(0.2924, 0.2674), vec2<f32>(0.2822, 0.4304),
    vec2<f32>(0.3258, 0.5844), vec2<f32>(0.4810, 0.5816), vec2<f32>(0.6264, 0.5071), vec2<f32>(0.7619, 0.4158), vec2<f32>(0.8889, 0.3128),
    vec2<f32>(1.0091, 0.2021), vec2<f32>(1.1188, 0.0810), vec2<f32>(1.2126, -0.0526), vec2<f32>(1.2901, -0.1965), vec2<f32>(1.3561, -0.3460),
    vec2<f32>(1.4007, -0.5024), vec2<f32>(1.2892, -0.5912), vec2<f32>(1.1480, -0.5331), vec2<f32>(1.0732, -0.3882), vec2<f32>(1.0130, -0.2362),
    vec2<f32>(0.9587, -0.0820), vec2<f32>(0.9111, 0.0744), vec2<f32>(0.8774, 0.2343), vec2<f32>(0.8628, 0.3969), vec2<f32>(0.8862, 0.5571),
    vec2<f32>(1.0296, 0.5859), vec2<f32>(1.1789, 0.5198), vec2<f32>(1.3133, 0.4283), vec2<f32>(1.4011, 0.2911), vec2<f32>(1.5039, 0.1644),
    vec2<f32>(1.6508, 0.1192), vec2<f32>(1.7758, 0.0959), vec2<f32>(1.6139, 0.1019), vec2<f32>(1.4746, 0.1842), vec2<f32>(1.3970, 0.3254),
    vec2<f32>(1.4233, 0.4828), vec2<f32>(1.5516, 0.5781), vec2<f32>(1.7129, 0.5774), vec2<f32>(1.8527, 0.4961), vec2<f32>(1.9314, 0.3555),
    vec2<f32>(1.9066, 0.1978), vec2<f32>(1.8005, 0.1062), vec2<f32>(1.9601, 0.1408), vec2<f32>(2.1223, 0.1591), vec2<f32>(2.2766, 0.1094),
);

var<private> GOODBYE_PTS: array<vec2<f32>, 140> = array<vec2<f32>, 140>(
    vec2<f32>(-3.1970, 0.1670), vec2<f32>(-3.0441, 0.0880), vec2<f32>(-2.8991, -0.0040), vec2<f32>(-2.7691, -0.1155), vec2<f32>(-2.6001, -0.1325),
    vec2<f32>(-2.6171, -0.1428), vec2<f32>(-2.7794, -0.0928), vec2<f32>(-2.8900, 0.0359), vec2<f32>(-2.8949, 0.2036), vec2<f32>(-2.7747, 0.3197),
    vec2<f32>(-2.6055, 0.3270), vec2<f32>(-2.4592, 0.2406), vec2<f32>(-2.3863, 0.0881), vec2<f32>(-2.4387, -0.0699), vec2<f32>(-2.4194, 0.0035),
    vec2<f32>(-2.4653, 0.1695), vec2<f32>(-2.5152, 0.3342), vec2<f32>(-2.5774, 0.4946), vec2<f32>(-2.6543, 0.6485), vec2<f32>(-2.7511, 0.7903),
    vec2<f32>(-2.9057, 0.8105), vec2<f32>(-3.0121, 0.6859), vec2<f32>(-2.9329, 0.5363), vec2<f32>(-2.8094, 0.4171), vec2<f32>(-2.6597, 0.3333),
    vec2<f32>(-2.4993, 0.2709), vec2<f32>(-2.3389, 0.2083), vec2<f32>(-2.1926, 0.1191), vec2<f32>(-2.0760, -0.0071), vec2<f32>(-1.9417, -0.1052),
    vec2<f32>(-1.7729, -0.1249), vec2<f32>(-1.7248, -0.1413), vec2<f32>(-1.8914, -0.1090), vec2<f32>(-2.0155, 0.0069), vec2<f32>(-2.0443, 0.1726),
    vec2<f32>(-1.9440, 0.3061), vec2<f32>(-1.7772, 0.3336), vec2<f32>(-1.6227, 0.2629), vec2<f32>(-1.5317, 0.1200), vec2<f32>(-1.5581, -0.0451),
    vec2<f32>(-1.5591, -0.1142), vec2<f32>(-1.3870, -0.1148), vec2<f32>(-1.2150, -0.1222), vec2<f32>(-1.0432, -0.1325), vec2<f32>(-0.8711, -0.1289),
    vec2<f32>(-0.9072, -0.1425), vec2<f32>(-1.0678, -0.0872), vec2<f32>(-1.1736, 0.0453), vec2<f32>(-1.1710, 0.2128), vec2<f32>(-1.0452, 0.3232),
    vec2<f32>(-0.8758, 0.3243), vec2<f32>(-0.7324, 0.2331), vec2<f32>(-0.6655, 0.0781), vec2<f32>(-0.7270, -0.0756), vec2<f32>(-0.6566, -0.1134),
    vec2<f32>(-0.4845, -0.1168), vec2<f32>(-0.3126, -0.1257), vec2<f32>(-0.1407, -0.1337), vec2<f32>(0.0314, -0.1376), vec2<f32>(-0.1174, -0.1457),
    vec2<f32>(-0.2681, -0.0667), vec2<f32>(-0.3539, 0.0794), vec2<f32>(-0.3256, 0.2446), vec2<f32>(-0.1869, 0.3393), vec2<f32>(-0.0176, 0.3283),
    vec2<f32>(0.1218, 0.2309), vec2<f32>(0.1847, 0.0740), vec2<f32>(0.2049, -0.0481), vec2<f32>(0.2788, -0.2036), vec2<f32>(0.3525, -0.3592),
    vec2<f32>(0.4256, -0.5150), vec2<f32>(0.4969, -0.6717), vec2<f32>(0.5555, -0.7963), vec2<f32>(0.5081, -0.6308), vec2<f32>(0.4614, -0.4651),
    vec2<f32>(0.4171, -0.2988), vec2<f32>(0.3761, -0.1316), vec2<f32>(0.3330, 0.0351), vec2<f32>(0.2958, 0.2031), vec2<f32>(0.3321, 0.3535),
    vec2<f32>(0.4948, 0.3048), vec2<f32>(0.6494, 0.2293), vec2<f32>(0.7743, 0.1113), vec2<f32>(0.8970, -0.0094), vec2<f32>(1.0144, -0.1353),
    vec2<f32>(1.1164, -0.2738), vec2<f32>(1.2027, -0.4226), vec2<f32>(1.2775, -0.5776), vec2<f32>(1.3288, -0.7410), vec2<f32>(1.2116, -0.8342),
    vec2<f32>(1.0681, -0.7649), vec2<f32>(0.9998, -0.6073), vec2<f32>(0.9469, -0.4435), vec2<f32>(0.9012, -0.2776), vec2<f32>(0.8637, -0.1096),
    vec2<f32>(0.8397, 0.0607), vec2<f32>(0.8363, 0.2325), vec2<f32>(0.9235, 0.3599), vec2<f32>(1.0886, 0.3153), vec2<f32>(1.2351, 0.2263),
    vec2<f32>(1.2986, 0.0694), vec2<f32>(1.2523, -0.0760), vec2<f32>(1.1467, -0.0711), vec2<f32>(1.3184, -0.0589), vec2<f32>(1.4901, -0.0461),
    vec2<f32>(1.6362, -0.1207), vec2<f32>(1.6954, -0.0395), vec2<f32>(1.6566, 0.1282), vec2<f32>(1.6818, 0.2895), vec2<f32>(1.8402, 0.3397),
    vec2<f32>(1.9730, 0.2369), vec2<f32>(2.0703, 0.0949), vec2<f32>(2.1572, -0.0534), vec2<f32>(2.1684, -0.0880), vec2<f32>(2.1199, 0.0772),
    vec2<f32>(2.0698, 0.2419), vec2<f32>(2.0145, 0.4049), vec2<f32>(1.9499, 0.5644), vec2<f32>(1.8745, 0.7191), vec2<f32>(1.7560, 0.8342),
    vec2<f32>(1.6125, 0.7466), vec2<f32>(1.6275, 0.5900), vec2<f32>(1.7386, 0.4593), vec2<f32>(1.8796, 0.3617), vec2<f32>(2.0364, 0.2909),
    vec2<f32>(2.1970, 0.2291), vec2<f32>(2.3583, 0.1688), vec2<f32>(2.5214, 0.1139), vec2<f32>(2.6833, 0.0555), vec2<f32>(2.8252, -0.0357),
    vec2<f32>(2.8009, -0.1952), vec2<f32>(2.6415, -0.2158), vec2<f32>(2.5114, -0.1075), vec2<f32>(2.4363, 0.0458), vec2<f32>(2.4717, 0.2118),
    vec2<f32>(2.5811, 0.3391), vec2<f32>(2.7468, 0.3170), vec2<f32>(2.9027, 0.2442), vec2<f32>(3.0551, 0.1644), vec2<f32>(3.1970, 0.0670),
);

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

fn eval_greeting_script(p: vec2<f32>, center: vec2<f32>, px: f32, is_goodbye: bool, draw_p: f32) -> vec3<f32> {
    let unit = select(12.2 * px, 11.4 * px, is_goodbye);
    let local = (p - center) / unit;
    let bound_x = select(2.75, 3.65, is_goodbye);
    if abs(local.x) > bound_x || abs(local.y) > 1.25 {
        return vec3<f32>(0.0);
    }

    let n_segs = select(99, 139, is_goodbye);
    let exact_pos = clamp(draw_p, 0.0, 1.0) * f32(n_segs);
    let full_segs = i32(floor(exact_pos));
    let frac = exact_pos - f32(full_segs);

    var d = 100.0;
    var tip = select(HELLO_PTS[0], GOODBYE_PTS[0], is_goodbye);

    for (var i = 0; i < 139; i = i + 1) {
        if i >= n_segs || i > full_segs {
            break;
        }
        let a = select(HELLO_PTS[min(i, 98)], GOODBYE_PTS[i], is_goodbye);
        let b_full = select(HELLO_PTS[min(i + 1, 99)], GOODBYE_PTS[i + 1], is_goodbye);
        var b = b_full;
        if i == full_segs {
            if frac <= 0.001 {
                tip = a;
                break;
            }
            b = mix(a, b_full, frac);
            tip = b;
        } else if i == n_segs - 1 {
            tip = b_full;
        }
        d = min(d, sd_segment(local, a, b));
    }

    let stroke_r = 0.064;
    let d_px = (d - stroke_r) * unit;
    let aa = 0.48 * px;
    let mask = 1.0 - smoothstep(-aa, aa, d_px);
    let halo = exp(-max(d_px, 0.0) / (2.3 * px)) * 0.16;

    let tip_vis = smoothstep(0.0, 0.06, draw_p) * (1.0 - smoothstep(0.90, 1.0, draw_p));
    let d_tip = length(local - tip);
    let nib_glow = exp(-d_tip * 3.8) * tip_vis;

    return vec3<f32>(mask, nib_glow, halo);
}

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

fn sd_circle(p: vec2<f32>, center: vec2<f32>, radius: f32) -> f32 {
    return length(p - center) - radius;
}

fn sd_ring(p: vec2<f32>, center: vec2<f32>, radius: f32, thickness: f32) -> f32 {
    return abs(length(p - center) - radius) - thickness;
}

fn rotate2d(v: vec2<f32>, angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(v.x * c - v.y * s, v.x * s + v.y * c);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.001 {
        return min(a, b);
    }
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn sd_star4_rot(p: vec2<f32>, center: vec2<f32>, outer_r: f32, inner_r: f32, angle: f32) -> f32 {
    let rel = rotate2d(p - center, angle);
    let p0 = abs(rel);
    let q = select(p0, p0.yx, p0.y > p0.x);
    let a = vec2<f32>(outer_r, 0.0);
    let b = vec2<f32>(inner_r, inner_r);
    let pa = q - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    let d = length(pa - ba * h);
    let inside = (ba.x * pa.y - ba.y * pa.x) > 0.0;
    return select(d, -d, inside);
}

fn sd_triangle_x(p: vec2<f32>, center: vec2<f32>, r: f32, dir: f32) -> f32 {
    var q = (p - center) * vec2<f32>(dir, 1.0);
    q.y = abs(q.y);
    let a = vec2<f32>(r, 0.0);
    let b = vec2<f32>(-r * 0.55, r * 0.85);
    let pa = q - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    let d1 = length(pa - ba * h);
    let d2 = length(q - vec2<f32>(-r * 0.55, min(q.y, r * 0.85)));
    let inside = q.x > -r * 0.55 && (ba.x * pa.y - ba.y * pa.x) > 0.0;
    return select(min(d1, d2), -min(d1, d2), inside);
}

fn sd_layout_morph(p: vec2<f32>, center: vec2<f32>, px: f32, t: f32) -> f32 {
    let bounce = 1.0 + sin(t * 3.14159265) * 0.10;
    let q = center + (p - center) / bounce;

    let d1 = sd_round_box(q, center + vec2<f32>(-3.4 * px, 0.0), vec2<f32>(2.3 * px, 4.9 * px), 0.9 * px);
    let d2 = sd_round_box(q, center + vec2<f32>(3.0 * px, -2.7 * px), vec2<f32>(2.5 * px, 2.1 * px), 0.8 * px);
    let d3 = sd_round_box(q, center + vec2<f32>(3.0 * px, 2.7 * px), vec2<f32>(2.5 * px, 2.1 * px), 0.8 * px);
    let d_tile = min(d1, min(d2, d3));

    let f_back = abs(sd_round_box(q, center + vec2<f32>(-2.1 * px, -1.7 * px), vec2<f32>(4.1 * px, 3.1 * px), 1.2 * px)) - 0.72 * px;
    let f_front_fill = sd_round_box(q, center + vec2<f32>(2.1 * px, 1.7 * px), vec2<f32>(4.1 * px, 3.1 * px), 1.2 * px);
    let f_front_ring = abs(f_front_fill) - 0.78 * px;
    let d_float = min(max(f_back, -f_front_fill + 0.45 * px), f_front_ring);

    return mix(d_tile, d_float, clamp(t, 0.0, 1.0));
}

fn sd_link_icon(p: vec2<f32>, center: vec2<f32>, px: f32) -> f32 {
    let q = rotate2d(p - center, -0.72);
    let c1 = abs(sd_round_box(q, vec2<f32>(-2.2 * px, 0.0), vec2<f32>(3.0 * px, 1.75 * px), 1.65 * px)) - 0.64 * px;
    let c2 = abs(sd_round_box(q, vec2<f32>(2.2 * px, 0.0), vec2<f32>(3.0 * px, 1.75 * px), 1.75 * px)) - 0.64 * px;
    return min(c1, c2);
}

fn sd_tri(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d = min(
        min(
            vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x)),
            vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x)),
        ),
        vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x)),
    );
    return -sqrt(d.x) * sign(d.y);
}

fn sd_arc_sym(p_local: vec2<f32>, half_angle: f32, ra: f32, rb: f32) -> f32 {
    let q = vec2<f32>(abs(p_local.x), p_local.y);
    let sc = vec2<f32>(sin(half_angle), cos(half_angle));
    if sc.y * q.x > sc.x * q.y {
        return length(q - sc * ra) - rb;
    }
    return abs(length(q) - ra) - rb;
}

fn sd_arc_cw(p: vec2<f32>, center: vec2<f32>, ra: f32, rb: f32, frac: f32) -> f32 {
    let f = clamp(frac, 0.0, 1.0);
    // Flip Y so 12 o'clock is +Y and clockwise sweep matches rotation angle
    let m = vec2<f32>(p.x - center.x, -(p.y - center.y));
    if f >= 0.995 {
        return abs(length(m) - ra) - rb;
    }
    let span = max(f, 0.018) * 6.2831853;
    let half_a = span * 0.5;
    let local_p = rotate2d(m, half_a);
    return sd_arc_sym(local_p, half_a, ra, rb);
}

fn sd_wifi_icon(p: vec2<f32>, center: vec2<f32>, px: f32) -> f32 {
    let base = center + vec2<f32>(0.0, 4.3 * px);
    let m = vec2<f32>(p.x - base.x, -(p.y - base.y));
    let d_dot = sd_circle(m, vec2<f32>(0.0, 0.0), 1.05 * px);
    let a1 = sd_arc_sym(m, 0.68, 3.35 * px, 0.58 * px);
    let a2 = sd_arc_sym(m, 0.72, 5.90 * px, 0.58 * px);
    let a3 = sd_arc_sym(m, 0.75, 8.45 * px, 0.58 * px);
    return min(min(d_dot, a1), min(a2, a3));
}

fn sd_globe_icon(p: vec2<f32>, center: vec2<f32>, px: f32) -> f32 {
    let q = p - center;
    let r = 5.3 * px;
    let d_outer = abs(length(q) - r) - 0.58 * px;
    let d_eq = max(abs(q.y) - 0.52 * px, length(q) - r);
    let m1 = abs(length(q - vec2<f32>(-4.4 * px, 0.0)) - 6.89 * px) - 0.50 * px;
    let m2 = abs(length(q - vec2<f32>(4.4 * px, 0.0)) - 6.89 * px) - 0.50 * px;
    let d_mer = max(min(m1, m2), length(q) - r);
    return min(d_outer, min(d_eq, d_mer));
}

fn sd_power_icon(p: vec2<f32>, center: vec2<f32>, px: f32, mode_idx: f32) -> f32 {
    let q = p - center;
    if mode_idx > 1.5 {
        // High Performance: sleek Apple lightning bolt
        let t1 = sd_tri(q, vec2<f32>(1.45 * px, -5.6 * px), vec2<f32>(-3.25 * px, 0.55 * px), vec2<f32>(0.45 * px, 0.55 * px));
        let t2 = sd_tri(q, vec2<f32>(-1.45 * px, 5.6 * px), vec2<f32>(3.25 * px, -0.55 * px), vec2<f32>(-0.45 * px, -0.55 * px));
        return min(t1, t2) - 0.22 * px;
    } else if mode_idx > 0.5 {
        // Balanced: crisp speedometer dial arc + center hub + needle
        let m = vec2<f32>(q.x, -(q.y - 0.8 * px));
        let d_arc = sd_arc_sym(m, 1.92, 4.9 * px, 0.60 * px);
        let d_hub = length(q - vec2<f32>(0.0, 1.1 * px)) - 1.05 * px;
        let nq = rotate2d(q - vec2<f32>(-0.8 * px, -0.2 * px), 0.58);
        let d_needle = sd_round_box(nq, vec2<f32>(0.0), vec2<f32>(0.52 * px, 1.85 * px), 0.45 * px);
        return min(d_arc, min(d_hub, d_needle));
    } else {
        // Eco: sculpted Apple leaf outline + midrib
        let lq = rotate2d(q, 0.72);
        let lens = max(length(lq - vec2<f32>(2.5 * px, 0.0)) - 5.1 * px, length(lq + vec2<f32>(2.5 * px, 0.0)) - 5.1 * px);
        let outline = abs(lens) - 0.55 * px;
        let vein = sd_round_box(lq, vec2<f32>(0.0, 1.1 * px), vec2<f32>(0.44 * px, 3.3 * px), 0.4 * px);
        return min(outline, vein);
    }
}

fn sd_speaker_icon(p: vec2<f32>, center: vec2<f32>, px: f32, vol_norm: f32, muted: bool) -> f32 {
    let shift_x = select(-1.3 * px, -0.4 * px, muted);
    let spk_c = center + vec2<f32>(shift_x, 0.0);
    let body = sd_round_box(p, spk_c + vec2<f32>(-2.5 * px, 0.0), vec2<f32>(1.45 * px, 1.75 * px), 0.5 * px);
    let cone = sd_triangle_x(p, spk_c + vec2<f32>(-0.45 * px, 0.0), 2.85 * px, -1.0) - 0.18 * px;
    var d = min(body, cone);
    if muted {
        let slash = sd_round_box(rotate2d(p - center, -0.785), vec2<f32>(0.0), vec2<f32>(5.4 * px, 0.56 * px), 0.3 * px);
        d = min(d, slash);
    } else {
        let wave_m = vec2<f32>(p.y - center.y, p.x - (spk_c.x + 0.65 * px));
        if vol_norm > 0.03 {
            let w1 = sd_arc_sym(wave_m, 0.68, 2.75 * px, 0.52 * px);
            d = min(d, w1);
        }
        if vol_norm > 0.44 {
            let w2 = sd_arc_sym(wave_m, 0.72, 4.75 * px, 0.52 * px);
            d = min(d, w2);
        }
    }
    return d;
}

fn sample_blurred_art(uv: vec2<f32>, spread: f32) -> vec3<f32> {
    var acc = vec3<f32>(0.0);
    let offs = array<vec2<f32>, 9>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(spread, 0.0),
        vec2<f32>(-spread, 0.0),
        vec2<f32>(0.0, spread),
        vec2<f32>(0.0, -spread),
        vec2<f32>(spread, spread),
        vec2<f32>(-spread, spread),
        vec2<f32>(spread, -spread),
        vec2<f32>(-spread, -spread),
    );
    for (var i = 0; i < 9; i = i + 1) {
        acc += textureSampleLevel(art_tex, art_samp, clamp(uv + offs[i], vec2<f32>(0.02), vec2<f32>(0.98)), 0.0).rgb;
    }
    return acc / 9.0;
}

// Smoked Architectural Glass (#101114 -> #17181D)
// Diffuse floating shadow, ultra-subtle hairline contour, gentle top specular highlight, zero bright borders.
fn shade_smoked_glass(
    p: vec2<f32>,
    dist: f32,
    drop_dist: f32,
    center: vec2<f32>,
    half_size: vec2<f32>,
    hover_boost: f32,
    audio_shimmer: f32,
    champagne_edge: f32,
    opacity: f32,
) -> vec4<f32> {
    let px = u.scale;
    // Soft ambient + lower drop shadow so capsules float naturally above desktop surfaces
    let s_amb = exp(-max(dist - 0.5 * px, 0.0) / (7.5 * px)) * 0.28 * smoothstep(22.0 * px, 0.0, max(dist, 0.0));
    let s_drop = exp(-max(drop_dist, 0.0) / (9.0 * px)) * 0.24 * smoothstep(26.0 * px, 0.0, max(drop_dist, 0.0));
    let shadow_alpha = clamp(max(s_amb, s_drop), 0.0, 0.42);

    let fill_mask = 1.0 - smoothstep(-0.55 * px, 0.55 * px, dist);
    if fill_mask <= 0.0005 && shadow_alpha <= 0.0005 {
        return vec4<f32>(0.0);
    }

    let local = (p - center) / max(half_size, vec2<f32>(1.0));
    let top_factor = clamp(0.5 - local.y * 0.5, 0.0, 1.0);

    // Core Deep Graphite (#101114) to Translucent Surface (#17181D) internal depth
    var surface = mix(GRAPHITE_DEEP, GRAPHITE_SURFACE, pow(top_factor, 1.55));
    surface += vec3<f32>(0.0022, 0.0024, 0.0030) * hover_boost;

    // Gentle frosted interior depth + optional restrained cover-art reflection
    let radial = exp(-dot(local * vec2<f32>(0.72, 1.15), local * vec2<f32>(0.72, 1.15)) * 1.55);
    let inner_cool = vec3<f32>(0.018, 0.020, 0.025);
    let tint_mix = mix(inner_cool, u.accent_tint.rgb * 0.14, u.accent_tint.w * 0.55);
    surface += tint_mix * radial * (0.45 + audio_shimmer * 0.65);

    // Overhead subtle top specular glass glint (fades cleanly before vertical walls)
    let top_glint = smoothstep(-0.2, 0.96, top_factor) * smoothstep(-3.2 * px, -0.4 * px, dist) * (1.0 - smoothstep(-0.4 * px, 0.3 * px, dist));
    let rim_mask = smoothstep(-1.1 * px, -0.15 * px, dist) * (1.0 - smoothstep(-0.15 * px, 0.35 * px, dist));

    let base_rim = mix(vec3<f32>(0.10, 0.105, 0.12), COOL_WHITE * 0.36, pow(top_factor, 1.65));
    let accent_rim = mix(base_rim, CHAMPAGNE * 0.55, clamp(champagne_edge, 0.0, 1.0) * 0.65);
    let rim_strength = mix(0.08, 0.22 + hover_boost * 0.10 + audio_shimmer * 0.16, pow(top_factor, 1.4));
    surface = mix(surface, accent_rim, rim_mask * rim_strength);
    surface += COOL_WHITE * (top_glint * (0.045 + audio_shimmer * 0.07));

    let fill_alpha = clamp(opacity, 0.86, 0.96);
    let total_alpha = clamp(max(shadow_alpha, fill_mask * fill_alpha), 0.0, 1.0);
    let final_rgb = mix(vec3<f32>(0.0012, 0.0013, 0.0018), surface, fill_mask);
    return vec4<f32>(final_rgb * total_alpha, total_alpha);
}

fn overlay_pill(
    base: vec4<f32>,
    p: vec2<f32>,
    rect: vec4<f32>,
    radius: f32,
    fill_col: vec3<f32>,
    rim_col: vec3<f32>,
    rim_strength: f32,
    alpha: f32,
) -> vec4<f32> {
    if rect.z <= 1.0 || rect.w <= 1.0 || alpha <= 0.01 {
        return base;
    }
    let px = u.scale;
    let d = sd_round_box(p, rect.xy, rect.zw, radius);
    let mask = 1.0 - smoothstep(-0.5 * px, 0.5 * px, d);
    if mask <= 0.001 {
        return base;
    }
    let top_f = clamp(0.5 - ((p.y - rect.y) / max(rect.w, 1.0)) * 0.5, 0.0, 1.0);
    let shaded_fill = fill_col * (0.92 + 0.16 * top_f);
    let rim = smoothstep(-1.05 * px, -0.15 * px, d) * (1.0 - smoothstep(-0.15 * px, 0.30 * px, d));
    let col = mix(shaded_fill, rim_col, rim * rim_strength * (0.45 + 0.55 * top_f));
    let a = mask * alpha;
    return vec4<f32>(base.rgb * (1.0 - a) + col * a, max(base.a, a));
}

fn draw_hairline_sep(base: vec4<f32>, p: vec2<f32>, x: f32, y: f32, half_h: f32) -> vec4<f32> {
    let px = u.scale;
    let d = sd_round_box(p, vec2<f32>(x, y), vec2<f32>(0.45 * px, half_h), 0.4 * px);
    let m = 1.0 - smoothstep(-0.4 * px, 0.4 * px, d);
    return vec4<f32>(base.rgb + vec3<f32>(0.065, 0.068, 0.080) * m * base.a, base.a);
}

fn draw_glass_bar(
    base: vec4<f32>,
    p: vec2<f32>,
    center: vec2<f32>,
    half_w: f32,
    half_h: f32,
    norm: f32,
    fill_rgb: vec3<f32>,
    alpha: f32,
) -> vec4<f32> {
    let px = u.scale;
    let d_track = sd_round_box(p, center, vec2<f32>(half_w, half_h), half_h);
    let track_m = 1.0 - smoothstep(-0.45 * px, 0.45 * px, d_track);
    if track_m <= 0.001 || alpha <= 0.01 {
        return base;
    }
    let fill_w = max(half_h, half_w * clamp(norm, 0.02, 1.0));
    let fill_cx = center.x - half_w + fill_w;
    let d_fill = sd_round_box(p, vec2<f32>(fill_cx, center.y), vec2<f32>(fill_w, half_h), half_h);
    let fill_m = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_fill)) * track_m;
    let col = mix(vec3<f32>(0.016, 0.018, 0.024), fill_rgb, fill_m);
    let a = track_m * alpha;
    return vec4<f32>(base.rgb * (1.0 - a) + col * a, max(base.a, a));
}

fn ws_hover_at(idx: i32) -> f32 {
    if idx == 0 { return u.hover_ws_a.x; }
    if idx == 1 { return u.hover_ws_a.y; }
    if idx == 2 { return u.hover_ws_a.z; }
    if idx == 3 { return u.hover_ws_a.w; }
    if idx == 4 { return u.hover_ws_b.x; }
    if idx == 5 { return u.hover_ws_b.y; }
    if idx == 6 { return u.hover_ws_b.z; }
    if idx == 7 { return u.hover_ws_b.w; }
    if idx == 8 { return u.misc_state.x; }
    return 0.0;
}

// Smooth sliding frosted workspace track with subtle champagne active indicator & hover lift
fn draw_workspace_track(
    base_in: vec4<f32>,
    p: vec2<f32>,
    first_pill_x: f32,
    y_center: f32,
    count: i32,
    slider: vec4<f32>,
    occ_mask: u32,
) -> vec4<f32> {
    if count <= 0 {
        return base_in;
    }
    let px = u.scale;
    let step_x = 28.0 * px;
    let track_w = (f32(count) * 28.0 + 4.0) * 0.5 * px;
    let track_cx = first_pill_x + track_w - 15.0 * px;
    let track_rect = vec4<f32>(track_cx, y_center, track_w, 13.0 * px);
    var out = overlay_pill(
        base_in,
        p,
        track_rect,
        10.5 * px,
        vec3<f32>(0.0042, 0.0046, 0.0060),
        vec3<f32>(0.15, 0.16, 0.20),
        0.18,
        0.92,
    );

    // Restrained hover highlights per slot + subtle occupation ticks
    for (var i = 0; i < 9; i = i + 1) {
        if i >= count { break; }
        let slot_cx = first_pill_x + f32(i) * step_x;
        let hv = ws_hover_at(i);
        if hv > 0.01 {
            out = overlay_pill(
                out,
                p,
                vec4<f32>(slot_cx, y_center, 11.5 * px, 10.5 * px),
                7.5 * px,
                vec3<f32>(0.020, 0.021, 0.027),
                COOL_WHITE * 0.35,
                0.20,
                hv * 0.72,
            );
        }
        let bit = 1u << u32(i + 1);
        if (occ_mask & bit) != 0u {
            let dot_c = vec2<f32>(slot_cx, y_center + 8.6 * px);
            let d_dot = sd_circle(p, dot_c, 1.15 * px);
            let dm = 1.0 - smoothstep(-0.35 * px, 0.35 * px, d_dot);
            out = vec4<f32>(out.rgb + vec3<f32>(0.36, 0.37, 0.42) * dm * out.a, out.a);
        }
    }

    // Organic sliding active indicator with refined velocity elongation
    let stretch = slider.w * 0.62;
    let main_half = vec2<f32>(slider.z + abs(stretch) * 0.32, 10.5 * px - min(abs(stretch) * 0.10, 1.8 * px));
    let d_main = sd_round_box(p, slider.xy, main_half, 8.0 * px);
    let trail_c = vec2<f32>(slider.x - stretch * 0.85, slider.y);
    let d_trail = sd_circle(p, trail_c, (5.8 * px) * clamp(abs(stretch) / (7.5 * px), 0.0, 1.0));
    let d_slime = select(d_main, smin(d_main, d_trail, 5.0 * px), abs(stretch) > 0.55 * px);

    let smask = 1.0 - smoothstep(-0.48 * px, 0.48 * px, d_slime);
    if smask > 0.001 {
        let local_y = (p.y - slider.y) / max(main_half.y, 1.0);
        let top_f = clamp(0.5 - local_y * 0.5, 0.0, 1.0);
        let fill_col = mix(vec3<f32>(0.024, 0.025, 0.031), vec3<f32>(0.036, 0.038, 0.047), pow(top_f, 1.4));
        let rim = smoothstep(-1.1 * px, -0.15 * px, d_slime) * (1.0 - smoothstep(-0.15 * px, 0.32 * px, d_slime));
        // Subtle champagne-warm rim kiss on the active pill without flooding color
        let active_rim = mix(COOL_WHITE * 0.48, CHAMPAGNE * 0.80, 0.35);
        let col = mix(fill_col, active_rim, rim * 0.38);
        let a = smask * 0.96;
        out = vec4<f32>(out.rgb * (1.0 - a) + col * a, max(out.a, a));
    }

    // Minimalist crisp champagne underline micro-pill anchored softly to the active indicator
    let ind_c = vec2<f32>(slider.x, y_center + 8.6 * px);
    let d_ind = sd_round_box(p, ind_c, vec2<f32>(4.2 * px, 0.85 * px), 0.8 * px);
    let ind_m = 1.0 - smoothstep(-0.4 * px, 0.4 * px, d_ind);
    out = vec4<f32>(out.rgb + CHAMPAGNE * 0.88 * ind_m * out.a, out.a);
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = in.uv_px;
    let px = u.scale;
    let opacity = u.radii.w;
    let rms = clamp(u.audio_bands.x, 0.0, 1.0);
    let bass = clamp(u.audio_bands.y, 0.0, 1.0);
    let mids = clamp(u.audio_bands.z, 0.0, 1.0);
    let highs = clamp(u.audio_bands.w, 0.0, 1.0);
    let phase_b = u.audio_phases.x;
    let phase_m = u.audio_phases.y;
    let phase_h = u.audio_phases.z;
    let crest = clamp(u.audio_phases.w, 0.0, 1.0);

    let expand_t = u.flags.y;
    let is_secondary = u.anim.w > 0.5;
    let reduced_motion = u.misc_state.w > 0.5;

    // =========================================================================
    // SECONDARY MONITOR SURFACE: Clean centered smoked-glass Workspace Pill
    // =========================================================================
    if is_secondary {
        let d_sec = sd_round_box(p, u.left_rect.xy, u.left_rect.zw, u.radii.x);
        let d_sec_drop = sd_round_box(p - vec2<f32>(0.0, 2.0 * px), u.left_rect.xy, u.left_rect.zw, u.radii.x);
        var c_sec = shade_smoked_glass(p, d_sec, d_sec_drop, u.left_rect.xy, u.left_rect.zw, u.hover_l.z * 0.6, 0.0, 0.15, opacity);
        if c_sec.a > 0.001 && d_sec < 0.0 {
            let sub_fill = mix(GRAPHITE_INNER, vec3<f32>(0.025, 0.027, 0.034), u.hover_l.z);
            c_sec = overlay_pill(c_sec, p, u.layout_pill, 8.5 * px, sub_fill, HAIRLINE_COOL, 0.25 + u.hover_l.z * 0.22, 0.94);

            let s2_count = max(4, i32(u.link_pos.z + 0.5));
            let s2_first_x = u.layout_pill.x + u.layout_pill.z + 21.0 * px;
            c_sec = draw_workspace_track(c_sec, p, s2_first_x, u.left_rect.y, s2_count, u.ws_slider, u32(u.link_pos.w));

            let d_licon = sd_layout_morph(p, u.layout_pill.xy, px, u.flags2.x);
            let licon_m = 1.0 - smoothstep(-0.42 * px, 0.42 * px, d_licon);
            c_sec = vec4<f32>(c_sec.rgb + COOL_WHITE * (0.86 + u.hover_l.z * 0.14) * licon_m * c_sec.a, c_sec.a);
        }
        return c_sec;
    }

    // =========================================================================
    // 1. LEFT BAR: Star Identity + Hairline + Link + Layout + Workspace Track
    // =========================================================================
    let d_left = sd_round_box(p, u.left_rect.xy, u.left_rect.zw, u.radii.x);
    let d_left_drop = sd_round_box(p - vec2<f32>(0.0, 2.0 * px), u.left_rect.xy, u.left_rect.zw, u.radii.x);
    let left_hover = max(u.hover_l.x, max(u.hover_l.y, u.hover_l.z));
    var c_left = shade_smoked_glass(p, d_left, d_left_drop, u.left_rect.xy, u.left_rect.zw, left_hover * 0.45, 0.0, 0.18, opacity);

    if c_left.a > 0.001 && d_left < 0.0 {
        // Subtle recessed hover pill under Star & Link buttons
        if u.hover_l.x > 0.01 {
            c_left = overlay_pill(
                c_left,
                p,
                vec4<f32>(u.star_pos.x, u.left_rect.y, 12.5 * px, 11.5 * px),
                8.5 * px,
                vec3<f32>(0.018, 0.020, 0.026),
                COOL_WHITE * 0.4,
                0.24,
                u.hover_l.x * 0.90,
            );
        }
        if u.hover_l.y > 0.01 || u.flags2.y > 0.05 {
            let link_bg = mix(vec3<f32>(0.010, 0.011, 0.015), vec3<f32>(0.022, 0.023, 0.029), max(u.hover_l.y, u.flags2.y * 0.35));
            let link_rim = mix(HAIRLINE_COOL, CHAMPAGNE * 0.72, u.flags2.y * 0.55);
            c_left = overlay_pill(
                c_left,
                p,
                vec4<f32>(u.link_pos.x, u.left_rect.y, 10.5 * px, 11.5 * px),
                8.0 * px,
                link_bg,
                link_rim,
                0.15 + u.hover_l.y * 0.25 + u.flags2.y * 0.14,
                clamp(u.hover_l.y * 0.9 + u.flags2.y * 0.5, 0.0, 0.92),
            );
        }

        let lay_fill = mix(GRAPHITE_INNER, vec3<f32>(0.024, 0.025, 0.032), u.hover_l.z);
        let lay_rim = mix(HAIRLINE_COOL, COOL_WHITE * 0.48, u.hover_l.z);
        c_left = overlay_pill(c_left, p, u.layout_pill, 8.5 * px, lay_fill, lay_rim, 0.24 + u.hover_l.z * 0.22, 0.94);

        // Near-invisible separator between Star/Nav and Layout/Workspaces
        c_left = draw_hairline_sep(c_left, p, u.link_pos.x + 11.5 * px, u.left_rect.y, 7.0 * px);

        let pri_count = max(4, i32(u.link_pos.z + 0.5));
        let first_ws_x = u.layout_pill.x + u.layout_pill.z + 21.0 * px;
        c_left = draw_workspace_track(c_left, p, first_ws_x, u.left_rect.y, pri_count, u.ws_slider, u32(u.link_pos.w));

        // Star Logo: steady at silence, slow bass-driven viscous breath during audio, spins smoothly on load
        let audio_mod = select(1.0, 0.0, reduced_motion);
        let star_angle = u.anim.x + sin(phase_b * 0.85) * 0.14 * bass * audio_mod;
        let star_outer = u.star_pos.z + (bass * 0.85 + crest * 0.35) * px * audio_mod + u.hover_l.x * 0.35 * px;
        let star_inner = u.star_pos.w + bass * 0.30 * px * audio_mod;
        let d_star = sd_star4_rot(p, u.star_pos.xy, star_outer, star_inner, star_angle);
        let star_halo = exp(-max(d_star, 0.0) / (2.6 * px)) * (0.04 + 0.12 * rms + u.hover_l.x * 0.10);
        let star_fill = 1.0 - smoothstep(-0.45 * px, 0.45 * px, d_star);
        let star_col = mix(COOL_WHITE, CHAMPAGNE * 1.15, clamp(bass * 0.35 + u.hover_l.x * 0.20, 0.0, 0.45));
        c_left = vec4<f32>(c_left.rgb + star_col * (star_fill + star_halo) * c_left.a, c_left.a);

        // Link Dual-Monitor Icon
        let d_link = sd_link_icon(p, u.link_pos.xy, px);
        let link_m = 1.0 - smoothstep(-0.42 * px, 0.42 * px, d_link);
        let link_col = mix(vec3<f32>(0.38, 0.39, 0.44), mix(COOL_WHITE, CHAMPAGNE * 1.1, 0.42), clamp(u.flags2.y + u.hover_l.y * 0.35, 0.0, 1.0));
        c_left = vec4<f32>(c_left.rgb + link_col * link_m * c_left.a, c_left.a);

        // Morphed Layout Icon
        let d_licon = sd_layout_morph(p, u.layout_pill.xy, px, u.flags2.x);
        let licon_m = 1.0 - smoothstep(-0.42 * px, 0.42 * px, d_licon);
        c_left = vec4<f32>(c_left.rgb + COOL_WHITE * (0.84 + u.hover_l.z * 0.16) * licon_m * c_left.a, c_left.a);
    }

    // =========================================================================
    // 2. CENTER DYNAMIC ISLAND: Real FFT-Synchronized Organic Liquid Matter
    // =========================================================================
    let vel_stretch = u.anim.z;
    let imp = clamp(u.island_fx.x, 0.0, 1.5);
    let compact_w = 1.0 - smoothstep(0.0, 0.55, expand_t);
    let active_audio = select(max(max(rms, bass), max(mids, highs)), 0.0, reduced_motion);

    let audio_gate = smoothstep(0.004, 0.025, active_audio);
    let c_half = vec2<f32>(
        u.center_rect.z + vel_stretch * 0.22 + imp * 2.2 * px + (bass * 3.8 + crest * 2.2) * px * compact_w * audio_gate,
        u.center_rect.w - min(abs(vel_stretch) * 0.06, 2.5 * px) - imp * 0.65 * px + bass * 2.2 * px * compact_w * audio_gate,
    );
    var d_center = sd_round_box(p, u.center_rect.xy, c_half, u.radii.y);
    let d_center_drop = sd_round_box(p - vec2<f32>(0.0, 2.8 * px), u.center_rect.xy, c_half, u.radii.y);

    // Continuous multi-band physical liquid meniscus perturbation driven ONLY by real FFT bands.
    // When audio stops (bass=mids=highs=0), deformation converges cleanly to 0.0 (calm equilibrium).
    var wave_crest_rim = 0.0;
    if active_audio > 0.008 {
        let rel = p - u.center_rect.xy;
        let nx = clamp(rel.x / max(c_half.x, 1.0), -1.0, 1.0);
        let ny = rel.y / max(c_half.y, 1.0);
        let env_x = smoothstep(1.0, 0.34, abs(nx));
        let belly_bias = 0.50 + 0.50 * smoothstep(-0.65, 1.0, ny);
        let amp_scale = 0.32 + 0.68 * compact_w;

        // 1) Low frequency (20-180Hz): broad viscous mass wave / organic breathing
        let w_bass = sin(nx * 2.35 - phase_b) * 0.65 + cos(nx * 1.40 + phase_b * 0.58) * 0.35;
        // 2) Mid frequency (180-2200Hz): continuous intermediate harmonic fluid ripple
        let w_mids = sin(nx * 4.85 + phase_m) * cos(nx * 2.65 - phase_m * 0.65);
        // 3) High frequency (2.2-14kHz): fine delicate surface tension micro-undulation
        let w_high = sin(nx * 10.2 - phase_h) * 0.55 + cos(nx * 7.0 + phase_h * 0.8) * 0.45;

        let deform = env_x * belly_bias * amp_scale * (
            bass * 8.2 * px * (0.45 + 0.55 * w_bass)
            + mids * 3.8 * px * w_mids
            + highs * 1.3 * px * w_high
        );
        d_center = d_center - deform - bass * 1.15 * px * env_x * amp_scale;
        wave_crest_rim = clamp((0.5 + 0.5 * w_bass) * bass * 0.85 + (0.5 + 0.5 * w_mids) * mids * 0.45, 0.0, 1.0);
    }

    let greet_a = clamp(u.greeting_fx.y, 0.0, 1.0);
    let greet_glow = clamp(u.greeting_fx.w, 0.0, 1.0) * greet_a;
    let liq_champagne = clamp(bass * 0.50 + crest * 0.35 + wave_crest_rim * 0.30 + imp * 0.45 + greet_glow * 0.38, 0.0, 0.90);
    var c_center = shade_smoked_glass(
        p,
        d_center,
        d_center_drop,
        u.center_rect.xy,
        c_half,
        u.hover_l.w * 0.45 + imp * 0.55 + greet_glow * 0.25,
        rms * 0.55 + highs * 0.30 + wave_crest_rim * 0.25 + imp * 0.35 + greet_glow * 0.28,
        liq_champagne,
        0.95,
    );

    let has_art = u.flags3.x > 0.5;
    let call_active = u.flags3.y > 0.5;
    let media_playing = u.flags.w > 0.5;

    if c_center.a > 0.001 && d_center < -0.3 * px {
        // Apple connected cursive greeting / farewell calligraphy ("hello" / "goodbye")
        if greet_a > 0.005 && u.greeting_fx.x > 0.5 && expand_t < 0.35 {
            let is_goodbye = u.greeting_fx.x > 1.5;
            let g_res = eval_greeting_script(p, u.center_rect.xy, px, is_goodbye, u.greeting_fx.z);
            let g_fade = greet_a * (1.0 - smoothstep(0.04, 0.32, expand_t));
            let ink_col = mix(COOL_WHITE * 0.98, CHAMPAGNE * 1.25, g_res.y * 0.65);
            let g_energy = (g_res.x + g_res.z + g_res.y * 0.22) * g_fade;
            c_center = vec4<f32>(c_center.rgb + ink_col * g_energy * c_center.a, c_center.a);
        }

        // Fluid internal caustic refraction glow when real music plays or on interaction impulse
        if active_audio > 0.015 || imp > 0.02 {
            let local_c = (p - u.center_rect.xy) / max(c_half, vec2<f32>(1.0));
            let wave_caustic = 0.5 + 0.5 * sin(local_c.x * 3.1 - phase_m * 0.85 + local_c.y * 1.9);
            let caustic_mask = exp(-dot(local_c * vec2<f32>(0.78, 1.25), local_c * vec2<f32>(0.78, 1.25)) * 1.5);
            let caustic_tint = mix(COOL_WHITE * 0.16, CHAMPAGNE * 0.24, clamp(bass * 0.65 + crest * 0.35 + imp * 0.4, 0.0, 1.0));
            let c_amp = (bass * 0.70 + mids * 0.50) * step(0.015, active_audio) + imp * 0.35;
            c_center = vec4<f32>(
                c_center.rgb + caustic_tint * wave_caustic * caustic_mask * c_amp * c_center.a,
                c_center.a,
            );
        }

        let compact_fade = (1.0 - smoothstep(0.0, 0.24, expand_t)) * (1.0 - clamp(greet_a * 1.45, 0.0, 1.0));
        if compact_fade > 0.01 {
            let left_anchor = vec2<f32>(u.center_rect.x - u.center_rect.z + 18.0 * px, u.center_rect.y - u.center_rect.w + 17.0 * px);
            if has_art {
                let art_r = (9.2 + u.media_fx.x * 0.8) * px;
                let d_thumb = sd_round_box(p, left_anchor, vec2<f32>(art_r), 4.5 * px);
                let tm = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_thumb)) * compact_fade;
                if tm > 0.001 {
                    let tuv = (p - (left_anchor - vec2<f32>(art_r))) / (art_r * 2.0);
                    let tex_col = textureSampleLevel(art_tex, art_samp, clamp(tuv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
                    c_center = vec4<f32>(mix(c_center.rgb, tex_col * c_center.a, tm), c_center.a);
                }
            } else if call_active {
                let pulse_r = (3.0 + 1.4 * abs(sin(u.time * 3.2))) * px;
                let d_call = sd_ring(p, left_anchor, pulse_r, 0.9 * px);
                let cm = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_call)) * compact_fade;
                c_center = vec4<f32>(c_center.rgb + CHAMPAGNE * 1.15 * cm * c_center.a, c_center.a);
            }

            // Compact Continuous Organic Fluid Meniscus Filament (shows even without SMTC when ANY audio plays)
            if active_audio > 0.015 {
                let solo_mode = !has_art && !call_active && !media_playing;
                let wave_c = select(
                    vec2<f32>(u.center_rect.x + u.center_rect.z - 25.0 * px, u.center_rect.y - u.center_rect.w + 17.0 * px),
                    vec2<f32>(u.center_rect.x, u.center_rect.y),
                    solo_mode,
                );
                let wave_half_w = select(14.5 * px, min(c_half.x - 18.0 * px, 38.0 * px), solo_mode);
                let wx = (p.x - wave_c.x) / max(wave_half_w, 1.0);
                if abs(wx) <= 1.2 {
                    let win = smoothstep(1.02, 0.18, abs(wx));
                    let f_ribbon = (
                        sin(wx * 3.2 - phase_b) * bass * 5.6 * px
                        + cos(wx * 6.5 + phase_m) * mids * 3.4 * px
                        + sin(wx * 12.6 - phase_h) * highs * 1.6 * px
                    ) * win;
                    let half_thick = (1.2 + rms * 2.2 + bass * 0.9) * px * win;
                    let dy = abs(p.y - (wave_c.y - f_ribbon * 0.42));
                    let d_wave = max(dy - half_thick, abs(p.x - wave_c.x) - wave_half_w);
                    let wm = (1.0 - smoothstep(-0.55 * px, 0.55 * px, d_wave)) * compact_fade;
                    let halo = exp(-max(d_wave, 0.0) / (2.6 * px)) * 0.25 * rms * compact_fade;
                    if wm > 0.001 || halo > 0.001 {
                        let w_col = mix(COOL_WHITE * 0.90, CHAMPAGNE * 1.25, clamp(abs(wx) * 0.35 + crest * 0.55, 0.0, 0.85));
                        c_center = vec4<f32>(c_center.rgb + w_col * (wm + halo) * c_center.a, c_center.a);
                    }
                }
            }
        }

        // Expanded Modular Widget Deck
        let reveal = smoothstep(0.28, 0.90, expand_t);
        if reveal > 0.01 {
            let card_bg_base = vec3<f32>(0.0080, 0.0085, 0.0112);
            let card_rim_base = vec3<f32>(0.24, 0.25, 0.30);

            // Ghost dissolving card when user deletes a widget
            if u.ghost_fx.z > 0.01 && u.ghost_card.z > 2.0 {
                let g_a = reveal * u.ghost_fx.z * 0.88;
                c_center = overlay_pill(c_center, p, u.ghost_card, 13.0 * px * max(u.ghost_fx.y, 0.5), card_bg_base, CHAMPAGNE * 0.55, 0.22, g_a);
            }

            for (var s = 0; s < 4; s = s + 1) {
                let cr = u.card_rects[s];
                let kind = i32(u.card_kinds[s] + 0.5);
                if kind == 0 || cr.z <= 2.0 { continue; }

                let card_a = reveal * clamp(u.card_scale_alpha[s].y, 0.0, 1.0);
                let card_h = u.card_scale_alpha[s].z;
                let close_h = u.card_scale_alpha[s].w;
                if card_a <= 0.01 { continue; }

                let card_bg = mix(card_bg_base, GRAPHITE_INNER, card_h * 0.55);
                var card_rim = mix(card_rim_base, COOL_WHITE * 0.45, card_h * 0.45);
                if kind == 1 && u.timer_fx.w > 0.01 {
                    card_rim = mix(card_rim, CHAMPAGNE * 0.95, u.timer_fx.w);
                }
                c_center = overlay_pill(c_center, p, cr, 13.0 * px, card_bg, card_rim, 0.22 + card_h * 0.14 + select(0.0, u.timer_fx.w * 0.35, kind == 1), card_a * 0.96);

                if kind == 1 {
                    let ty = u.timer_btns.x;
                    let pill_bg = vec3<f32>(0.015, 0.016, 0.022);
                    let pill_rim = vec3<f32>(0.30, 0.31, 0.36);
                    for (var b = 0; b < 3; b = b + 1) {
                        var bcx = u.timer_btns.y;
                        var b_pop = u.timer_fx.x;
                        var b_hov = u.timer_hover.x;
                        if b == 1 { bcx = u.timer_btns.z; b_pop = u.timer_fx.y; b_hov = u.timer_hover.y; }
                        if b == 2 { bcx = u.timer_btns.w; b_pop = u.timer_fx.z; b_hov = u.timer_hover.z; }
                        let b_rect = vec4<f32>(bcx, ty, 13.0 * px * b_pop, 10.5 * px * b_pop);
                        let pbg = mix(pill_bg, vec3<f32>(0.026, 0.028, 0.036), max(b_hov * 0.75, abs(1.0 - b_pop) * 3.0));
                        let prim = mix(pill_rim, CHAMPAGNE * 0.95, clamp(b_hov * 0.5 + abs(1.0 - b_pop) * 2.5, 0.0, 1.0));
                        c_center = overlay_pill(c_center, p, b_rect, 9.0 * px * b_pop, pbg, prim, 0.28 + b_hov * 0.22, 0.95 * card_a);
                    }
                    let tp_s = u.timer_fx.x;
                    let tr_s = u.timer_fx.y;
                    let tplus_s = u.timer_fx.z;
                    let d_tp = sd_triangle_x(p, vec2<f32>(u.timer_btns.y + 0.8 * px, ty), 3.6 * px * tp_s, 1.0);
                    let d_tr = sd_ring(p, vec2<f32>(u.timer_btns.z, ty), 3.8 * px * tr_s, 0.8 * px);
                    let d_tplus = min(
                        sd_round_box(p, vec2<f32>(u.timer_btns.w, ty), vec2<f32>(4.0 * px * tplus_s, 0.8 * px), 0.4 * px),
                        sd_round_box(p, vec2<f32>(u.timer_btns.w, ty), vec2<f32>(0.8 * px, 4.0 * px * tplus_s), 0.4 * px),
                    );
                    let tm = max(1.0 - smoothstep(-0.45 * px, 0.45 * px, d_tp), max(1.0 - smoothstep(-0.45 * px, 0.45 * px, d_tr), 1.0 - smoothstep(-0.45 * px, 0.45 * px, d_tplus)));
                    c_center = vec4<f32>(c_center.rgb + COOL_WHITE * tm * card_a * c_center.a, c_center.a);
                } else if kind == 2 {
                    let d_cm = sd_round_box(p, cr.xy, cr.zw, 13.0 * px);
                    let cm_mask = (1.0 - smoothstep(-0.5 * px, 0.5 * px, d_cm)) * card_a;
                    let nudge_px = u.media_fx.y * 7.0 * px;
                    let play_t = clamp(u.media_fx.x, 0.0, 1.0);
                    if has_art && cm_mask > 0.01 {
                        let m_uv = (p - (cr.xy - cr.zw)) / (cr.zw * 2.0);
                        let blurred = sample_blurred_art(m_uv, 0.085);
                        let vignette = clamp(1.0 - length(m_uv - vec2<f32>(0.35, 0.35)) * 0.78, 0.22, 1.0);
                        c_center = vec4<f32>(c_center.rgb + blurred * 0.24 * vignette * cm_mask, c_center.a);

                        let cov_half = mix(18.0 * px, 20.4 * px, play_t);
                        let cover_c = vec2<f32>(cr.x - cr.z + 32.0 * px + nudge_px * 0.85, cr.y - cr.w + 35.0 * px);
                        let d_cov = sd_round_box(p, cover_c, vec2<f32>(cov_half), 7.0 * px);
                        let cov_m = (1.0 - smoothstep(-0.5 * px, 0.5 * px, d_cov)) * card_a;
                        if cov_m > 0.001 {
                            let cov_uv = (p - (cover_c - vec2<f32>(cov_half))) / (cov_half * 2.0);
                            let cov_rgb = textureSampleLevel(art_tex, art_samp, clamp(cov_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
                            c_center = vec4<f32>(mix(c_center.rgb, cov_rgb * c_center.a, cov_m), c_center.a);
                        }
                    }

                    let my = cr.y + 20.0 * px;
                    let mcx = cr.x;
                    let pill_col = vec3<f32>(0.016, 0.017, 0.023);
                    let pill_rim = vec3<f32>(0.30, 0.31, 0.37);
                    let s_prev = u.media_fx.z;
                    let s_play = u.media_fx.w;
                    let s_next = u.media_fx2.x;
                    let h_prev = u.media_fx2.y;
                    let h_play = u.media_fx2.z;
                    let h_next = u.media_fx2.w;

                    c_center = overlay_pill(c_center, p, vec4<f32>(mcx - 44.0 * px, my, 16.0 * px * s_prev, 11.5 * px * s_prev), 9.0 * px * s_prev, mix(pill_col, GRAPHITE_INNER, h_prev), mix(pill_rim, CHAMPAGNE * 0.85, max(h_prev * 0.4, abs(1.0 - s_prev) * 2.5)), 0.26 + h_prev * 0.22, 0.92 * card_a);
                    c_center = overlay_pill(c_center, p, vec4<f32>(mcx, my, 20.0 * px * s_play, 11.5 * px * s_play), 9.0 * px * s_play, mix(vec3<f32>(0.028, 0.029, 0.036), vec3<f32>(0.044, 0.046, 0.056), max(h_play, play_t * 0.35)), mix(COOL_WHITE * 0.5, CHAMPAGNE, 0.35 + h_play * 0.35), 0.34 + h_play * 0.22, 0.96 * card_a);
                    c_center = overlay_pill(c_center, p, vec4<f32>(mcx + 44.0 * px, my, 16.0 * px * s_next, 11.5 * px * s_next), 9.0 * px * s_next, mix(pill_col, GRAPHITE_INNER, h_next), mix(pill_rim, CHAMPAGNE * 0.85, max(h_next * 0.4, abs(1.0 - s_next) * 2.5)), 0.26 + h_next * 0.22, 0.92 * card_a);

                    let d_prev = min(sd_triangle_x(p, vec2<f32>(mcx - 42.5 * px, my), 3.8 * px * s_prev, -1.0), sd_round_box(p, vec2<f32>(mcx - 48.0 * px, my), vec2<f32>(1.0 * px, 3.6 * px * s_prev), 0.4 * px));
                    let d_next = min(sd_triangle_x(p, vec2<f32>(mcx + 42.5 * px, my), 3.8 * px * s_next, 1.0), sd_round_box(p, vec2<f32>(mcx + 48.0 * px, my), vec2<f32>(1.0 * px, 3.6 * px * s_next), 0.4 * px));
                    // Smooth cross-scale morph between Play Triangle (play_t=0) and Pause Bars (play_t=1)
                    let d_tri = sd_triangle_x(p, vec2<f32>(mcx + 0.8 * px, my), max(0.01, 4.2 * px * (1.0 - play_t) * s_play), 1.0);
                    let b_w = max(0.01, 1.15 * px * play_t * s_play);
                    let b_h = max(0.01, 3.85 * px * play_t * s_play);
                    let d_p1 = sd_round_box(p, vec2<f32>(mcx - 2.3 * px, my), vec2<f32>(b_w, b_h), 0.4 * px);
                    let d_p2 = sd_round_box(p, vec2<f32>(mcx + 2.3 * px, my), vec2<f32>(b_w, b_h), 0.4 * px);
                    let m_tri = select(0.0, (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_tri)) * (1.0 - play_t), play_t < 0.98);
                    let m_bars = select(0.0, (1.0 - smoothstep(-0.45 * px, 0.45 * px, min(d_p1, d_p2))) * play_t, play_t > 0.02);
                    let icon_m = max(1.0 - smoothstep(-0.45 * px, 0.45 * px, d_prev), max(1.0 - smoothstep(-0.45 * px, 0.45 * px, d_next), max(m_tri, m_bars)));
                    c_center = vec4<f32>(c_center.rgb + COOL_WHITE * icon_m * card_a * c_center.a, c_center.a);

                    let tl_y = cr.y + cr.w - 13.0 * px;
                    let bar_fill = mix(COOL_WHITE * 0.72, CHAMPAGNE, 0.42);
                    c_center = draw_glass_bar(c_center, p, vec2<f32>(mcx, tl_y), cr.z - 18.0 * px, 1.7 * px, u.flags2.z, bar_fill, card_a * 0.94);
                } else if kind == 3 {
                    let top_y = cr.y - cr.w;
                    let bw = cr.z - 14.0 * px;
                    c_center = draw_glass_bar(c_center, p, vec2<f32>(cr.x, top_y + 36.0 * px), bw, 2.0 * px, u.flags3.z, mix(COOL_WHITE * 0.65, CHAMPAGNE, smoothstep(0.55, 0.95, u.flags3.z)), card_a * 0.94);
                    c_center = draw_glass_bar(c_center, p, vec2<f32>(cr.x, top_y + 68.0 * px), bw, 2.0 * px, u.flags3.w, mix(vec3<f32>(0.42, 0.45, 0.52), CHAMPAGNE, smoothstep(0.65, 0.95, u.flags3.w)), card_a * 0.94);
                } else if kind == 4 {
                    let cx_box = cr.x - cr.z + 18.0 * px;
                    let top_y = cr.y - cr.w;
                    for (var i = 0; i < 4; i = i + 1) {
                        let cy_box = top_y + (38.0 + f32(i) * 20.5) * px;
                        var done_t = u.task_checks.x;
                        var flash_t = u.task_flash.x;
                        var hov_t = u.task_hover.x;
                        if i == 1 { done_t = u.task_checks.y; flash_t = u.task_flash.y; hov_t = u.task_hover.y; }
                        if i == 2 { done_t = u.task_checks.z; flash_t = u.task_flash.z; hov_t = u.task_hover.z; }
                        if i == 3 { done_t = u.task_checks.w; flash_t = u.task_flash.w; hov_t = u.task_hover.w; }

                        if hov_t > 0.01 || flash_t > 0.01 {
                            let row_rect = vec4<f32>(cr.x, cy_box, cr.z - 7.0 * px, 9.2 * px);
                            let r_col = mix(vec3<f32>(0.016, 0.017, 0.023), CHAMPAGNE * 0.055, flash_t);
                            let r_rim = mix(HAIRLINE_COOL, CHAMPAGNE * 0.85, flash_t);
                            c_center = overlay_pill(c_center, p, row_rect, 6.5 * px, r_col, r_rim, 0.22 + flash_t * 0.35, clamp(hov_t * 0.8 + flash_t * 0.95, 0.0, 1.0) * card_a);
                        }

                        let ring_r = (4.0 + abs(flash_t) * 0.65) * px;
                        let d_ring = sd_ring(p, vec2<f32>(cx_box, cy_box), ring_r, 0.72 * px);
                        let rm = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_ring)) * card_a;
                        let ring_col = mix(vec3<f32>(0.32, 0.34, 0.39), CHAMPAGNE, clamp(done_t, 0.0, 1.0));
                        c_center = vec4<f32>(c_center.rgb + ring_col * rm * c_center.a, c_center.a);
                        if done_t > 0.02 {
                            let dot_r = max(0.01, 2.15 * px * min(done_t, 1.25));
                            let d_dot = sd_circle(p, vec2<f32>(cx_box, cy_box), dot_r);
                            let dm = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_dot)) * clamp(done_t * 1.4, 0.0, 1.0) * card_a;
                            c_center = vec4<f32>(c_center.rgb + CHAMPAGNE * 1.20 * dm * c_center.a, c_center.a);
                        }
                    }
                } else if kind == 5 {
                    let ring_c = vec2<f32>(cr.x - cr.z + 24.0 * px, cr.y - 8.0 * px);
                    let pr = (6.0 + 1.5 * abs(sin(u.time * 3.2))) * px;
                    let d_r = sd_ring(p, ring_c, pr, 1.0 * px);
                    let rm = (1.0 - smoothstep(-0.45 * px, 0.45 * px, d_r)) * card_a;
                    c_center = vec4<f32>(c_center.rgb + CHAMPAGNE * 1.1 * rm * c_center.a, c_center.a);
                }

                // Close 'x' button with subtle hover lift
                let xb = u.card_close[s];
                if xb.w > 0.5 {
                    let d_xb = sd_circle(p, xb.xy, xb.z);
                    let xbm = (1.0 - smoothstep(-0.42 * px, 0.42 * px, d_xb)) * card_a;
                    if xbm > 0.001 {
                        let xb_col = mix(vec3<f32>(0.022, 0.024, 0.030), mix(vec3<f32>(0.045, 0.047, 0.056), CHAMPAGNE * 0.25, 0.35), close_h);
                        c_center = vec4<f32>(mix(c_center.rgb, xb_col, xbm), c_center.a);
                    }
                    let q = rotate2d(p - xb.xy, 0.785);
                    let dx1 = sd_round_box(q, vec2<f32>(0.0), vec2<f32>(2.9 * px, 0.62 * px), 0.3 * px);
                    let dx2 = sd_round_box(q, vec2<f32>(0.0), vec2<f32>(0.62 * px, 2.9 * px), 0.3 * px);
                    let xm = (1.0 - smoothstep(-0.4 * px, 0.4 * px, min(dx1, dx2))) * card_a;
                    c_center = vec4<f32>(c_center.rgb + mix(COOL_WHITE, CHAMPAGNE * 1.2, close_h * 0.55) * xm * c_center.a, c_center.a);
                }
            }

            if u.plus_btn_rect.z > 2.0 {
                let h_plus = u.island_fx.z;
                let plus_bg = mix(vec3<f32>(0.013, 0.014, 0.019), GRAPHITE_INNER, h_plus);
                let plus_rim = mix(HAIRLINE_COOL, mix(COOL_WHITE * 0.5, CHAMPAGNE * 0.85, 0.4), h_plus);
                c_center = overlay_pill(c_center, p, u.plus_btn_rect, 11.0 * px, plus_bg, plus_rim, 0.25 + h_plus * 0.22, 0.94 * reveal);
                let pc = u.plus_btn_rect.xy;
                let ps = 1.0 + h_plus * 0.12;
                let d_plus = min(
                    sd_round_box(p, pc, vec2<f32>(5.2 * px * ps, 0.88 * px), 0.4 * px),
                    sd_round_box(p, pc, vec2<f32>(0.88 * px, 5.2 * px * ps), 0.4 * px),
                );
                let pm = (1.0 - smoothstep(-0.42 * px, 0.42 * px, d_plus)) * reveal;
                c_center = vec4<f32>(c_center.rgb + COOL_WHITE * pm * c_center.a, c_center.a);
            }

            let pick_t = clamp(u.island_fx.y, 0.0, 1.15);
            if pick_t > 0.01 {
                let pick_scale = mix(0.88, 1.0, clamp(pick_t, 0.0, 1.0));
                let pick_a = reveal * clamp(pick_t, 0.0, 1.0);
                for (var i = 0; i < 4; i = i + 1) {
                    let pr = u.picker_rects[i];
                    if pr.z > 2.0 {
                        var h_pk = u.picker_hover.x;
                        if i == 1 { h_pk = u.picker_hover.y; }
                        if i == 2 { h_pk = u.picker_hover.z; }
                        if i == 3 { h_pk = u.picker_hover.w; }
                        let spr = vec4<f32>(pr.xy, pr.zw * pick_scale);
                        let pk_bg = mix(vec3<f32>(0.014, 0.015, 0.021), GRAPHITE_INNER, h_pk);
                        let pk_rim = mix(vec3<f32>(0.30, 0.32, 0.38), mix(COOL_WHITE * 0.48, CHAMPAGNE * 0.9, 0.45), h_pk);
                        c_center = overlay_pill(c_center, p, spr, 10.0 * px * pick_scale, pk_bg, pk_rim, 0.25 + h_pk * 0.24, 0.95 * pick_a);
                    }
                }
            }
        }
    }

    // =========================================================================
    // 3. RIGHT BAR: Apple Pure Capsule (Dual Activity Rings, Network, Power, Volume, Control Center, Clock)
    // =========================================================================
    let vol_pulse = u.anim.y;
    let vol_reveal = clamp(u.star_menu_fx.w, 0.0, 1.0);
    let h_tel = u.hover_r.x;
    let h_net = u.hover_r.y;
    let h_pwr = u.hover_r.z;
    let h_vol = u.hover_r.w;
    let h_ctrl = u.star_menu_fx.z;
    let h_clk = u.right_fx.x;
    let ctrl_open = clamp(u.ctrl_fx.x, 0.0, 1.0);
    let right_hover = max(max(max(h_tel, h_net), max(h_pwr, h_vol)), max(max(h_ctrl, h_clk), ctrl_open * 0.45));

    let d_right = sd_round_box(p, u.right_rect.xy, u.right_rect.zw + vec2<f32>(vol_pulse * 0.95 * px, vol_pulse * 0.40 * px), u.radii.z);
    let d_right_drop = sd_round_box(p - vec2<f32>(0.0, 2.0 * px), u.right_rect.xy, u.right_rect.zw, u.radii.z);
    var c_right = shade_smoked_glass(p, d_right, d_right_drop, u.right_rect.xy, u.right_rect.zw, right_hover * 0.45, vol_pulse * 0.30, vol_pulse * 0.42, opacity);

    if c_right.a > 0.001 && d_right < 0.0 {
        let cpu_norm = clamp(u.flags3.z, 0.0, 1.0);
        let ram_norm = clamp(u.flags3.w, 0.0, 1.0);
        let hover_glass = vec3<f32>(0.032, 0.034, 0.043);
        let hover_rim = COOL_WHITE * 0.36;

        // 1) Hover-only borderless soft pills (zero clutter boxes at rest!)
        if h_tel > 0.01 {
            c_right = overlay_pill(c_right, p, u.telemetry_pill, 8.5 * px, hover_glass, hover_rim, 0.22, h_tel * 0.78);
        }
        if h_net > 0.01 {
            c_right = overlay_pill(c_right, p, u.network_pill, 8.5 * px, hover_glass, hover_rim, 0.22, h_net * 0.78);
        }
        if h_pwr > 0.01 {
            let pwr_rim = mix(hover_rim, CHAMPAGNE * 0.75, clamp(u.misc_state.y, 0.0, 1.0) * 0.55);
            c_right = overlay_pill(c_right, p, u.power_pill, 8.5 * px, hover_glass, pwr_rim, 0.22, h_pwr * 0.78);
        }
        let vol_pill_a = max(h_vol, max(vol_reveal * 0.72, vol_pulse * 0.45));
        if vol_pill_a > 0.01 {
            let v_bg = mix(hover_glass, vec3<f32>(0.028, 0.029, 0.038), 1.0 - h_vol * 0.5);
            let v_rim = mix(hover_rim, CHAMPAGNE * 0.85, vol_pulse * 0.75);
            c_right = overlay_pill(c_right, p, u.volume_pill, 8.5 * px, v_bg, v_rim, 0.20 + vol_pulse * 0.22, vol_pill_a * 0.82);

            // Subtle fluid scrub tint inside expanded volume pill
            let d_vp = sd_round_box(p, u.volume_pill.xy, u.volume_pill.zw, 8.5 * px);
            let vp_m = 1.0 - smoothstep(-0.45 * px, 0.45 * px, d_vp);
            if vp_m > 0.01 && u.flags2.w > 0.01 && vol_reveal > 0.05 {
                let fill_x_max = (u.volume_pill.x - u.volume_pill.z) + (u.volume_pill.z * 2.0) * clamp(u.flags2.w, 0.0, 1.0);
                let fill_m = (1.0 - smoothstep(fill_x_max - 0.7 * px, fill_x_max + 0.7 * px, p.x)) * vp_m;
                let fill_tint = mix(vec3<f32>(0.012, 0.014, 0.018), CHAMPAGNE * 0.038, vol_pulse);
                c_right = vec4<f32>(c_right.rgb + fill_tint * fill_m * vol_reveal, c_right.a);
            }
        }
        let ctrl_pill_a = max(h_ctrl, ctrl_open * 0.88);
        if ctrl_pill_a > 0.01 {
            let c_rim = mix(hover_rim, CHAMPAGNE * 0.82, ctrl_open * 0.75);
            c_right = overlay_pill(c_right, p, u.controls_pill, 8.5 * px, hover_glass, c_rim, 0.24, ctrl_pill_a * 0.84);
        }
        if h_clk > 0.01 {
            c_right = overlay_pill(c_right, p, u.clock_rect, 8.5 * px, hover_glass, hover_rim, 0.18, h_clk * 0.68);
        }

        // 2) Dual Concentric Apple Activity Rings (Outer = CPU %, Inner = RAM %)
        let tel_c = u.telemetry_pill.xy;
        let track_col = vec3<f32>(0.058, 0.060, 0.072);
        let d_outer_trk = sd_ring(p, tel_c, 7.1 * px, 0.76 * px);
        let d_inner_trk = sd_ring(p, tel_c, 4.0 * px, 0.66 * px);
        let m_outer_trk = 1.0 - smoothstep(-0.38 * px, 0.38 * px, d_outer_trk);
        let m_inner_trk = 1.0 - smoothstep(-0.38 * px, 0.38 * px, d_inner_trk);
        c_right = vec4<f32>(c_right.rgb + track_col * max(m_outer_trk, m_inner_trk) * c_right.a, c_right.a);

        let d_cpu_arc = sd_arc_cw(p, tel_c, 7.1 * px, 0.76 * px, cpu_norm);
        let m_cpu_arc = 1.0 - smoothstep(-0.38 * px, 0.38 * px, d_cpu_arc);
        let cpu_arc_col = mix(COOL_WHITE * 0.90, CHAMPAGNE * 1.15, smoothstep(0.62, 0.92, cpu_norm));
        c_right = vec4<f32>(c_right.rgb + cpu_arc_col * (0.85 + h_tel * 0.15) * m_cpu_arc * c_right.a, c_right.a);

        let d_ram_arc = sd_arc_cw(p, tel_c, 4.0 * px, 0.66 * px, ram_norm);
        let m_ram_arc = 1.0 - smoothstep(-0.38 * px, 0.38 * px, d_ram_arc);
        let ram_arc_col = mix(vec3<f32>(0.50, 0.52, 0.58), CHAMPAGNE * 1.10, smoothstep(0.76, 0.95, ram_norm));
        c_right = vec4<f32>(c_right.rgb + ram_arc_col * (0.88 + h_tel * 0.12) * m_ram_arc * c_right.a, c_right.a);

        // 3) Network Status Glyph (Apple Wi-Fi arcs or Wired Globe)
        let net_c = u.network_pill.xy;
        let is_net_up = u.ctrl_fx.y > 0.5;
        let is_wifi = u.right_fx.y > 0.5;
        let d_net = select(sd_globe_icon(p, net_c, px), sd_wifi_icon(p, net_c, px), is_wifi);
        let m_net = 1.0 - smoothstep(-0.40 * px, 0.40 * px, d_net);
        let net_col = select(vec3<f32>(0.24, 0.25, 0.29), COOL_WHITE * (0.86 + h_net * 0.14), is_net_up);
        c_right = vec4<f32>(c_right.rgb + net_col * m_net * c_right.a, c_right.a);
        if !is_net_up {
            let d_off = sd_round_box(rotate2d(p - net_c, -0.785), vec2<f32>(0.0), vec2<f32>(5.5 * px, 0.52 * px), 0.26 * px);
            let m_off = 1.0 - smoothstep(-0.38 * px, 0.38 * px, d_off);
            c_right = vec4<f32>(c_right.rgb + vec3<f32>(0.36, 0.37, 0.42) * m_off * c_right.a, c_right.a);
        }

        // 4) Power Profile Glyph (Eco Leaf / Balanced Gauge / Performance Bolt)
        let pwr_c = u.power_pill.xy;
        let pwr_mode = u.ctrl_fx.w;
        let d_pwr = sd_power_icon(p, pwr_c, px, pwr_mode);
        let m_pwr = 1.0 - smoothstep(-0.40 * px, 0.40 * px, d_pwr);
        let pwr_col = select(
            select(vec3<f32>(0.42, 0.58, 0.48), COOL_WHITE * 0.86, pwr_mode > 0.5),
            CHAMPAGNE * 1.15,
            pwr_mode > 1.5,
        ) * (0.88 + h_pwr * 0.14);
        c_right = vec4<f32>(c_right.rgb + pwr_col * m_pwr * c_right.a, c_right.a);

        // 5) Volume Apple SF-Symbol Speaker (smoothly slides left inside expanding pill)
        let spk_c = vec2<f32>(u.volume_pill.x - u.volume_pill.z + 13.0 * px, u.volume_pill.y);
        let d_spk = sd_speaker_icon(p, spk_c, px, u.flags2.w, u.ws_flags.x > 0.5);
        let spk_m = 1.0 - smoothstep(-0.40 * px, 0.40 * px, d_spk);
        let spk_col = mix(COOL_WHITE * (0.86 + h_vol * 0.14), CHAMPAGNE * 1.15, vol_pulse * 0.55);
        c_right = vec4<f32>(c_right.rgb + spk_col * spk_m * c_right.a, c_right.a);

        // 6) Control Center Dual Toggle Sliders (clean macOS proportions)
        let cc = u.controls_pill.xy;
        let sl_top = min(
            sd_round_box(p, cc + vec2<f32>(0.0, -2.6 * px), vec2<f32>(4.9 * px, 0.58 * px), 0.4 * px),
            sd_circle(p, cc + vec2<f32>(-2.1 * px, -2.6 * px), 1.42 * px),
        );
        let sl_bot = min(
            sd_round_box(p, cc + vec2<f32>(0.0, 2.6 * px), vec2<f32>(4.9 * px, 0.58 * px), 0.4 * px),
            sd_circle(p, cc + vec2<f32>(2.1 * px, 2.6 * px), 1.42 * px),
        );
        let sl_m = 1.0 - smoothstep(-0.40 * px, 0.40 * px, min(sl_top, sl_bot));
        let sl_col = mix(COOL_WHITE * (0.86 + h_ctrl * 0.14), CHAMPAGNE * 1.15, ctrl_open * 0.65);
        c_right = vec4<f32>(c_right.rgb + sl_col * sl_m * c_right.a, c_right.a);

        // 7) Whisper-soft hairline before Clock
        c_right = draw_hairline_sep(c_right, p, u.controls_pill.x + u.controls_pill.z + 5.0 * px, u.right_rect.y, 6.5 * px);
    }

    // =========================================================================
    // 4. SPOTLIGHT COMMAND PALETTE
    // =========================================================================
    var c_palette = vec4<f32>(0.0);
    let pal_t = u.flags.z;
    if pal_t > 0.01 && u.palette_rect.z > 4.0 {
        let d_pal = sd_round_box(p, u.palette_rect.xy, u.palette_rect.zw, 16.0 * px);
        let d_pal_drop = sd_round_box(p - vec2<f32>(0.0, 4.0 * px), u.palette_rect.xy, u.palette_rect.zw, 16.0 * px);
        c_palette = shade_smoked_glass(p, d_pal, d_pal_drop, u.palette_rect.xy, u.palette_rect.zw, 0.12, 0.0, 0.16, 0.96 * pal_t);
        if c_palette.a > 0.001 && d_pal < 0.0 {
            let search_y = u.palette_rect.y - u.palette_rect.w + 46.0 * px;
            c_palette = draw_hairline_sep(c_palette, p, u.palette_rect.x, search_y, 0.5 * px);
            let d_pdiv = sd_round_box(p, vec2<f32>(u.palette_rect.x, search_y), vec2<f32>(u.palette_rect.z - 16.0 * px, 0.5 * px), 0.5 * px);
            let dm = 1.0 - smoothstep(-0.45 * px, 0.45 * px, d_pdiv);
            c_palette = vec4<f32>(c_palette.rgb + vec3<f32>(0.075, 0.078, 0.092) * dm * c_palette.a, c_palette.a);

            let sel_rect = vec4<f32>(u.palette_sel_rect.x, u.ws_flags.z, u.palette_sel_rect.z, u.palette_sel_rect.w + abs(u.ws_flags.w) * 0.25);
            c_palette = overlay_pill(
                c_palette,
                p,
                sel_rect,
                9.5 * px,
                vec3<f32>(0.022, 0.023, 0.030),
                mix(COOL_WHITE * 0.42, CHAMPAGNE * 0.85, 0.35),
                0.35,
                0.96 * pal_t,
            );
        }
    }

    // =========================================================================
    // 5. APPLE STAR POPOVER MENU (Power, Spotlight, Explorer, Terminal, Wallpaper)
    // =========================================================================
    var c_star_menu = vec4<f32>(0.0);
    let star_t = clamp(u.star_menu_fx.x, 0.0, 1.0);
    if star_t > 0.01 && u.star_menu_rect.z > 4.0 {
        let sm_scale = 0.92 + 0.08 * star_t;
        let sm_half = u.star_menu_rect.zw * sm_scale;
        let sm_c = vec2<f32>(
            u.star_menu_rect.x - (u.star_menu_rect.z - sm_half.x) * 0.5,
            u.star_menu_rect.y - (u.star_menu_rect.w - sm_half.y),
        );
        let d_sm = sd_round_box(p, sm_c, sm_half, 13.0 * px);
        let d_sm_drop = sd_round_box(p - vec2<f32>(0.0, 4.0 * px), sm_c, sm_half, 13.0 * px);
        c_star_menu = shade_smoked_glass(p, d_sm, d_sm_drop, sm_c, sm_half, 0.08, 0.0, 0.20, 0.96 * star_t);
        if c_star_menu.a > 0.001 && d_sm < 0.0 {
            if u.star_menu_fx.y > 0.5 && u.star_sel_rect.z > 2.0 {
                c_star_menu = overlay_pill(
                    c_star_menu,
                    p,
                    u.star_sel_rect,
                    7.5 * px,
                    vec3<f32>(0.022, 0.023, 0.030),
                    mix(COOL_WHITE * 0.45, CHAMPAGNE * 0.9, 0.38),
                    0.28,
                    0.95 * star_t,
                );
            }
            // Hairline dividers after row 1 (Spotlight) and row 5 (Wallpaper)
            let s_top = sm_c.y - sm_half.y + 8.0 * px * sm_scale;
            let rh = 28.0 * px * sm_scale;
            let sep1_y = s_top + rh * 2.0 + 4.5 * px;
            let sep2_y = s_top + rh * 6.0 + 9.0 * px + 4.5 * px;
            let d_s1 = sd_round_box(p, vec2<f32>(sm_c.x, sep1_y), vec2<f32>(sm_half.x - 12.0 * px, 0.42 * px), 0.3 * px);
            let d_s2 = sd_round_box(p, vec2<f32>(sm_c.x, sep2_y), vec2<f32>(sm_half.x - 12.0 * px, 0.42 * px), 0.3 * px);
            let sm_sep = (1.0 - smoothstep(-0.4 * px, 0.4 * px, min(d_s1, d_s2))) * star_t;
            c_star_menu = vec4<f32>(c_star_menu.rgb + vec3<f32>(0.072, 0.074, 0.086) * sm_sep * c_star_menu.a, c_star_menu.a);
        }
    }

    // =========================================================================
    // 6. APPLE CONTROL CENTER (Network, Bluetooth, Power Segs, Audio Endpoints)
    // =========================================================================
    var c_ctrl = vec4<f32>(0.0);
    let ctrl_t = clamp(u.ctrl_fx.x, 0.0, 1.0);
    if ctrl_t > 0.01 && u.ctrl_rect.z > 4.0 {
        let cc_scale = 0.92 + 0.08 * ctrl_t;
        let cc_half = u.ctrl_rect.zw * cc_scale;
        let cc_c = vec2<f32>(
            u.ctrl_rect.x + (u.ctrl_rect.z - cc_half.x) * 0.5,
            u.ctrl_rect.y - (u.ctrl_rect.w - cc_half.y),
        );
        let d_cc = sd_round_box(p, cc_c, cc_half, 15.0 * px);
        let d_cc_drop = sd_round_box(p - vec2<f32>(0.0, 4.0 * px), cc_c, cc_half, 15.0 * px);
        c_ctrl = shade_smoked_glass(p, d_cc, d_cc_drop, cc_c, cc_half, 0.08, 0.0, 0.18, 0.96 * ctrl_t);
        if c_ctrl.a > 0.001 && d_cc < 0.0 {
            let tile_base = vec3<f32>(0.011, 0.012, 0.016);
            // 4 Tiles: [0] Net, [1] BT, [2] Wallpaper, [3] Display
            let hovers = array<f32, 4>(u.ctrl_hover.x, u.ctrl_hover.y, u.ctrl_hover.z, u.ctrl_hover.w);
            for (var i = 0; i < 4; i = i + 1) {
                let tr = u.ctrl_tiles[i];
                if tr.z > 2.0 {
                    let h = hovers[i];
                    let is_net_on = (i == 0 && u.ctrl_fx.y > 0.5);
                    let bg = mix(tile_base, GRAPHITE_INNER, max(h * 0.85, select(0.0, 0.35, is_net_on)));
                    let rim = mix(HAIRLINE_COOL, mix(COOL_WHITE * 0.45, CHAMPAGNE * 0.85, select(0.35, 0.75, is_net_on)), max(h, select(0.0, 0.45, is_net_on)));
                    c_ctrl = overlay_pill(c_ctrl, p, tr, 10.5 * px, bg, rim, 0.24 + h * 0.20, 0.95 * ctrl_t);
                }
            }

            // Network status dot on Tile 0
            if u.ctrl_tiles[0].z > 2.0 {
                let nc = vec2<f32>(u.ctrl_tiles[0].x - u.ctrl_tiles[0].z + 14.0 * px, u.ctrl_tiles[0].y - 6.0 * px);
                let d_nd = sd_circle(p, nc, 3.2 * px);
                let nd_m = (1.0 - smoothstep(-0.4 * px, 0.4 * px, d_nd)) * ctrl_t;
                let nd_col = select(vec3<f32>(0.34, 0.35, 0.40), CHAMPAGNE * 1.15, u.ctrl_fx.y > 0.5);
                c_ctrl = vec4<f32>(c_ctrl.rgb + nd_col * nd_m * c_ctrl.a, c_ctrl.a);
            }

            // Power 3-Segment Track & Sliding Active Pill
            let pwr_hovs = array<f32, 3>(u.ctrl_hover2.x, u.ctrl_hover2.y, u.ctrl_hover2.z);
            for (var s = 0; s < 3; s = s + 1) {
                let pr = u.ctrl_pwr_rects[s];
                if pr.z > 2.0 {
                    let bg = mix(tile_base, GRAPHITE_INNER, pwr_hovs[s] * 0.8);
                    c_ctrl = overlay_pill(c_ctrl, p, pr, 8.5 * px, bg, HAIRLINE_COOL, 0.16 + pwr_hovs[s] * 0.18, 0.94 * ctrl_t);
                }
            }
            if u.ctrl_pwr_rects[0].z > 2.0 {
                let slider_r = vec4<f32>(u.ctrl_fx.z, u.ctrl_pwr_rects[0].y, u.ctrl_pwr_rects[0].z - 1.5 * px, u.ctrl_pwr_rects[0].w - 1.5 * px);
                c_ctrl = overlay_pill(c_ctrl, p, slider_r, 8.0 * px, vec3<f32>(0.025, 0.026, 0.033), mix(COOL_WHITE * 0.48, CHAMPAGNE * 0.95, 0.55), 0.40, 0.96 * ctrl_t);
            }

            // Audio Section Card + Live Volume Track
            if u.ctrl_audio_rect.z > 4.0 {
                let ah = u.ctrl_hover2.w;
                c_ctrl = overlay_pill(c_ctrl, p, u.ctrl_audio_rect, 11.0 * px, mix(tile_base, GRAPHITE_INNER, ah * 0.65), HAIRLINE_COOL, 0.20 + ah * 0.18, 0.95 * ctrl_t);
                let bar_y = u.ctrl_audio_rect.y - u.ctrl_audio_rect.w + 26.0 * px;
                let bar_hw = u.ctrl_audio_rect.z - 14.0 * px;
                c_ctrl = draw_glass_bar(c_ctrl, p, vec2<f32>(u.ctrl_audio_rect.x, bar_y), bar_hw, 2.4 * px, u.flags2.w, mix(COOL_WHITE * 0.72, CHAMPAGNE, vol_pulse * 0.65), 0.95 * ctrl_t);
            }
        }
    }

    var out = c_left;
    out = out + c_center * (1.0 - out.a);
    out = out + c_right * (1.0 - out.a);
    out = out + c_palette * (1.0 - out.a);
    out = out + c_star_menu * (1.0 - out.a);
    out = out + c_ctrl * (1.0 - out.a);
    return out;
}
