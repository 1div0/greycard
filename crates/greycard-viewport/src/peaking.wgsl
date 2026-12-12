// Focus peaking over the viewport's target, after its draw: the map
// of `greycard_core::sharpness` on the pixels as displayed, their log
// luminance smoothed first, and the paint where it reaches a fixed
// level. `peaking.rs` is the reference, and every constant comes from
// it through `P`.
//
// The passes, in order: `smooth_rows` and `smooth_columns` (the log
// luminance under the binomial 1 2 1, its taps clamped to the pixel's
// rectangle), `energy` (the squared Laplacian of that, clamped
// alike), `blur_rows` and `blur_columns` (the mean over a 2r+1 window
// cut at the rectangle's edge), then the render pass
// `vs_paint`/`fs_paint`, which paints where the map's bin reaches the
// rectangle's level.

struct P {
    size: vec2<u32>,
    radius: u32,
    rects: u32,
    // The bins: the first's log2, steps an octave, how many.
    low: f32,
    steps: f32,
    bins: u32,
    // The light added under the log, linear.
    shadow: f32,
    color: vec4<f32>,
    // Each rectangle: x0, y0, x1, y1, the far edges outside.
    rect: array<vec4<u32>, 4>,
    // Each rectangle's level, a bin: what reaches it paints.
    floor: vec4<u32>,
}

@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var shown: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> a: array<f32>;
@group(0) @binding(3) var<storage, read_write> b: array<f32>;

// The rectangle holding a pixel, or 4 for none.
fn rect_of(x: u32, y: u32) -> u32 {
    for (var k = 0u; k < min(p.rects, 4u); k = k + 1u) {
        let r = p.rect[k];
        if (x >= r.x && x < r.z && y >= r.y && y < r.w) {
            return k;
        }
    }
    return 4u;
}

fn linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn log_lum(x: u32, y: u32) -> f32 {
    let c = textureLoad(shown, vec2<i32>(i32(x), i32(y)), 0).rgb;
    // The target holds eight bits; read them as the CPU does.
    let v = round(c * 255.0) / 255.0;
    let lum = 0.2126 * linear(v.r) + 0.7152 * linear(v.g) + 0.0722 * linear(v.b);
    return log2(lum + p.shadow);
}

// The binomial's three taps, as `peaking::smooth` sums them.
fn binomial(l: f32, m: f32, r: f32) -> f32 {
    return (l + 2.0 * m + r) * 0.25;
}

@compute @workgroup_size(16, 16)
fn smooth_rows(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size.x || id.y >= p.size.y) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let k = rect_of(id.x, id.y);
    if (k == 4u) {
        a[i] = 0.0;
        return;
    }
    let r = p.rect[k];
    let left = log_lum(max(id.x, r.x + 1u) - 1u, id.y);
    let right = log_lum(min(id.x + 1u, r.z - 1u), id.y);
    a[i] = binomial(left, log_lum(id.x, id.y), right);
}

@compute @workgroup_size(16, 16)
fn smooth_columns(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size.x || id.y >= p.size.y) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let k = rect_of(id.x, id.y);
    if (k == 4u) {
        b[i] = 0.0;
        return;
    }
    let r = p.rect[k];
    let up = a[(max(id.y, r.y + 1u) - 1u) * p.size.x + id.x];
    let down = a[min(id.y + 1u, r.w - 1u) * p.size.x + id.x];
    b[i] = binomial(up, a[i], down);
}

// The smoothed log luminance at a pixel, from `smooth_columns`.
fn smoothed(x: u32, y: u32) -> f32 {
    return b[y * p.size.x + x];
}

@compute @workgroup_size(16, 16)
fn energy(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size.x || id.y >= p.size.y) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let k = rect_of(id.x, id.y);
    if (k == 4u) {
        a[i] = 0.0;
        return;
    }
    let r = p.rect[k];
    let mid = smoothed(id.x, id.y);
    let left = smoothed(max(id.x, r.x + 1u) - 1u, id.y);
    let right = smoothed(min(id.x + 1u, r.z - 1u), id.y);
    let up = smoothed(id.x, max(id.y, r.y + 1u) - 1u);
    let down = smoothed(id.x, min(id.y + 1u, r.w - 1u));
    let lap = 4.0 * mid - left - right - up - down;
    a[i] = lap * lap;
}

@compute @workgroup_size(16, 16)
fn blur_rows(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size.x || id.y >= p.size.y) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let k = rect_of(id.x, id.y);
    if (k == 4u) {
        b[i] = 0.0;
        return;
    }
    let r = p.rect[k];
    let lo = max(id.x, r.x + p.radius) - p.radius;
    let hi = min(id.x + p.radius, r.z - 1u);
    var sum = 0.0;
    for (var x = lo; x <= hi; x = x + 1u) {
        sum = sum + a[id.y * p.size.x + x];
    }
    b[i] = sum / f32(hi - lo + 1u);
}

@compute @workgroup_size(16, 16)
fn blur_columns(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size.x || id.y >= p.size.y) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let k = rect_of(id.x, id.y);
    if (k == 4u) {
        a[i] = 0.0;
        return;
    }
    let r = p.rect[k];
    let lo = max(id.y, r.y + p.radius) - p.radius;
    let hi = min(id.y + p.radius, r.w - 1u);
    var sum = 0.0;
    for (var y = lo; y <= hi; y = y + 1u) {
        sum = sum + b[y * p.size.x + id.x];
    }
    a[i] = sum / f32(hi - lo + 1u);
}

fn bin(e: f32) -> u32 {
    if (!(e > 0.0)) {
        return 0u;
    }
    let v = floor((log2(e) - p.low) * p.steps);
    return u32(clamp(v, 0.0, f32(p.bins - 1u)));
}

// The paint: one triangle over the target, each pixel the color where
// it peaks and left as it is elsewhere. Its pipeline's layout has the
// uniform and the map alone, since the target is what it draws into
// and cannot be read in the same pass, and the map read only, as every
// backend takes it in a fragment shader: the same binding as `a`,
// which no entry point uses beside these.
@group(0) @binding(2) var<storage, read> peaks: array<f32>;

@vertex
fn vs_paint(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_paint(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let x = u32(pos.x);
    let y = u32(pos.y);
    let r = rect_of(x, y);
    if (r == 4u || bin(peaks[y * p.size.x + x]) < p.floor[r]) {
        discard;
    }
    return vec4<f32>(p.color.rgb, 1.0);
}
