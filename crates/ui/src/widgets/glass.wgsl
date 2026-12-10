// Liquid glass: a dual-Kawase blur of the backdrop, and a fragment shader that
// draws smooth-unioned rounded rects as lenses over it.

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One triangle that covers the whole viewport.
@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> VertexOut {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    var out: VertexOut;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

// ---- Blur -------------------------------------------------------------------

struct BlurUniforms {
    // Half a texel of the source texture, in uv.
    half_texel: vec2<f32>,
    // x: 1 when the source holds sRGB-encoded colour, decoded here so the
    // blur adds light up (the first pass over a copy of a frame that
    // isn't sRGB); y unused.
    encoded: vec2<f32>,
}

@group(0) @binding(0) var blur_src: texture_2d<f32>;
@group(0) @binding(1) var blur_sampler: sampler;
@group(0) @binding(2) var<uniform> blur: BlurUniforms;

// The source at `uv`, as light adds up.
fn source(uv: vec2<f32>) -> vec4<f32> {
    let c = textureSample(blur_src, blur_sampler, uv);
    if blur.encoded.x > 0.5 {
        return vec4<f32>(from_srgb(c.rgb), c.a);
    }
    return c;
}

@fragment
fn fs_down(in: VertexOut) -> @location(0) vec4<f32> {
    let o = blur.half_texel;
    var sum = source(in.uv) * 4.0;
    sum += source(in.uv + vec2<f32>(-o.x, -o.y));
    sum += source(in.uv + vec2<f32>(o.x, -o.y));
    sum += source(in.uv + vec2<f32>(-o.x, o.y));
    sum += source(in.uv + vec2<f32>(o.x, o.y));
    return sum / 8.0;
}

@fragment
fn fs_up(in: VertexOut) -> @location(0) vec4<f32> {
    let o = blur.half_texel;
    var sum = textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(-o.x * 2.0, 0.0));
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(o.x * 2.0, 0.0));
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(0.0, -o.y * 2.0));
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(0.0, o.y * 2.0));
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(-o.x, -o.y)) * 2.0;
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(o.x, -o.y)) * 2.0;
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(-o.x, o.y)) * 2.0;
    sum += textureSample(blur_src, blur_sampler, in.uv + vec2<f32>(o.x, o.y)) * 2.0;
    return sum / 12.0;
}

// ---- Glass ------------------------------------------------------------------

const MAX_SHAPES: u32 = 8u;

struct Glass {
    // Where the backdrop texture lies on the framebuffer, in physical pixels.
    backdrop: vec4<f32>,
    // Each shape's rect (x, y, w, h) on the framebuffer, in physical pixels.
    shapes: array<vec4<f32>, 8>,
    // Each shape's corner radius, four per vec4.
    radii: array<vec4<f32>, 2>,
    // Linear rgb and how much of it covers the backdrop.
    tint: vec4<f32>,
    // refraction (px), bezel (px), dispersion (0..1), frost (0..1)
    lens: vec4<f32>,
    // highlight (0..1), light angle (rad), shadow (0..1), merge (px)
    light: vec4<f32>,
    // shape count, scale factor, 1 when the target wants sRGB written by hand,
    // 1 when a screen copy holds sRGB-encoded colour to decode
    misc: vec4<f32>,
    // Linear rgb seen past the backdrop's edges; alpha 0 stretches its edge.
    outside: vec4<f32>,
}

@group(0) @binding(0) var<uniform> glass: Glass;
@group(1) @binding(0) var sharp: texture_2d<f32>;
@group(1) @binding(1) var frosted: texture_2d<f32>;
@group(1) @binding(2) var glass_sampler: sampler;

fn radius(i: u32) -> f32 {
    return glass.radii[i / 4u][i % 4u];
}

fn round_rect(p: vec2<f32>, rect: vec4<f32>, r: f32) -> f32 {
    let half = rect.zw * 0.5;
    let rr = min(r, min(half.x, half.y));
    let q = abs(p - (rect.xy + half)) - half + rr;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - rr;
}

// Polynomial smooth minimum: shapes closer than `k` melt into one.
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn scene(p: vec2<f32>) -> f32 {
    let count = min(u32(glass.misc.x), MAX_SHAPES);
    var d = 1e9;
    for (var i = 0u; i < count; i++) {
        d = smooth_min(d, round_rect(p, glass.shapes[i], radius(i)), glass.light.w);
    }
    return d;
}

fn backdrop(p: vec2<f32>) -> vec3<f32> {
    let uv = (p - glass.backdrop.xy) / glass.backdrop.zw;
    var clear = textureSampleLevel(sharp, glass_sampler, uv, 0.0).rgb;
    let frost = textureSampleLevel(frosted, glass_sampler, uv, 0.0).rgb;
    // A copy of a frame that isn't sRGB holds encoded colour; its blur
    // was decoded as it was made.
    if glass.misc.w > 0.5 {
        clear = from_srgb(clear);
    }
    let seen = mix(clear, frost, glass.lens.w);
    // How far past the edge, in pixels, softened over the blur's reach.
    let past = max(max(glass.backdrop.xy - p, p - glass.backdrop.xy - glass.backdrop.zw), vec2<f32>(0.0));
    let soft = mix(1.0, 24.0 * glass.misc.y, glass.lens.w);
    let away = clamp(max(past.x, past.y) / soft, 0.0, 1.0) * glass.outside.a;
    return mix(seen, glass.outside.rgb, away);
}

fn from_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_glass(in: VertexOut) -> @location(0) vec4<f32> {
    let p = in.position.xy;
    let scale = glass.misc.y;
    let d = scene(p);

    // Soft drop shadow, a little below the glass.
    let shadow_d = scene(p - vec2<f32>(0.0, 6.0 * scale));
    let shadow = glass.light.z * exp(-max(shadow_d, 0.0) / (14.0 * scale)) * 0.45;

    let coverage = clamp(0.5 - d, 0.0, 1.0);
    if coverage <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, shadow);
    }

    // The outward normal of the surface, from the gradient of the distance.
    let e = 0.75;
    let grad = vec2<f32>(
        scene(p + vec2<f32>(e, 0.0)) - scene(p - vec2<f32>(e, 0.0)),
        scene(p + vec2<f32>(0.0, e)) - scene(p - vec2<f32>(0.0, e)),
    );
    let n = grad / max(length(grad), 1e-4);

    // 0 in the flat middle, 1 at the rim. The bezel is a quarter circle in
    // profile, so the bend steepens towards the edge like a thick lens.
    let bezel = max(glass.lens.y, 1.0);
    let t = clamp(1.0 + d / bezel, 0.0, 1.0);
    let bend = glass.lens.x * (1.0 - sqrt(max(1.0 - t * t, 0.0)));
    let offset = -n * bend;

    // Each channel bends a little differently at the rim.
    let spread = glass.lens.z;
    var color = vec3<f32>(
        backdrop(p + offset * (1.0 + spread)).r,
        backdrop(p + offset).g,
        backdrop(p + offset * (1.0 - spread)).b,
    );

    color = mix(color, glass.tint.rgb, glass.tint.a);

    // Light catches the rim facing it, and more faintly the rim opposite.
    let to_light = vec2<f32>(cos(glass.light.y), sin(glass.light.y));
    let facing = max(dot(n, to_light), 0.0) + 0.4 * max(dot(n, -to_light), 0.0);
    let rim = clamp(1.0 + d / (1.5 * scale), 0.0, 1.0);
    let glow = pow(t, 3.0) * 0.35;
    color += glass.light.x * facing * (rim * 0.85 + glow);

    if glass.misc.z > 0.5 {
        color = to_srgb(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    }

    // The glass over its own shadow, premultiplied.
    let alpha = coverage + shadow * (1.0 - coverage);
    return vec4<f32>(color * coverage, alpha);
}
