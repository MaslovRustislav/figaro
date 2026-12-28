// The octopus on Windows, the same as `octo.metal`: one shape of a head and eight arms, found
// along the line of sight of each pixel. Colours come out multiplied by their opacity.

struct Body {
    at: vec4f,     // pixels of the picture, then where it sits in it
    state: vec4f,  // pixels in a unit, how high it flies, squash, eyelids
    more: vec4f,   // mouth, ball, shadow
    look: vec4f,
    turn: array<vec4f, 3>,
    color: vec4f,
    pale: vec4f,
    dark: vec4f,
    arms: array<vec4f, 8>,
    joints: array<vec4f, 72>,
}
struct Sign {
    at: vec4f,     // place in pixels, size, turn
    color: vec4f,
    more: vec4f,   // what it is, age, stroke in pixels
}

@group(0) @binding(0) var<uniform> u: Body;
@group(0) @binding(1) var<uniform> signs: array<Sign, 80>;

const CA = 0.8870;
const SA = 0.4618;
const F = vec3f(0., -SA, -CA);
const UP = vec3f(0., CA, -SA);
const EYE = vec3f(.56, .3, .82);

// the arms near this pixel, and the middle the body turns round
var<private> mask: u32;
var<private> piv: vec3f;

fn pr(p: vec3f) -> vec2f { return vec2f(p.x, p.y * CA - p.z * SA); }
fn smin(a: f32, b: f32, k: f32) -> f32 { let h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
fn cone(p: vec3f, r1: f32, r2: f32, h: f32) -> f32 {
    let b = (r1 - r2) / h;
    let a = sqrt(1. - b * b);
    let q = vec2f(length(p.xz), p.y);
    let k = dot(q, vec2f(-b, a));
    if (k < 0.) { return length(q) - r1; }
    if (k > a * h) { return length(q - vec2f(0., h)) - r2; }
    return dot(q, vec2f(a, b)) - r1;
}
fn local(p: vec3f) -> vec3f {
    let d = p - piv;
    let q = u.turn[0].xyz * d.x + u.turn[1].xyz * d.y + u.turn[2].xyz * d.z;
    let s = u.state.z;
    let w = inverseSqrt(s);
    return vec3f(q.x / w, (q.y + .5) / s - .5, q.z / w);
}
fn body(q: vec3f, ball: f32) -> f32 {
    return mix(cone(q - vec3f(0., .06, -.02), .8, 1., 1.1), length(q - vec3f(0., .45, 0.)) - .96, ball);
}
// how far, what (0 body, 1 arm, 2 eye), where along the arm, which arm or side
fn shape(p: vec3f) -> vec4f {
    let q = local(p);
    let ball = u.more.y;
    let m = min(u.state.z, 1.) * .92;
    let d = body(q, ball) * m;
    var ad = 1e3;
    var along = 0.;
    var id = 0.;
    for (var i = 0u; i < 8u; i++) {
        if ((mask & (1u << i)) == 0u) { continue; }
        let A = u.arms[i];
        for (var j = 0u; j < 8u; j++) {
            let a = u.joints[i * 9u + j].xyz;
            let b = u.joints[i * 9u + j + 1u].xyz - a;
            let v = p - a;
            let h = clamp(dot(v, b) / max(dot(b, b), 1e-5), 0., 1.);
            let s = (f32(j) + h) / 8.;
            let e = length(v - b * h) - mix(A.x, A.y, pow(s, .8));
            if (e < ad) { ad = e; along = s; id = f32(i); }
        }
    }
    let o = vec4f(smin(d, ad, .26 * (1. - ball * .8)), select(0., 1., ad < d), along, id);
    let ed = (length(vec3f(abs(q.x), q.yz) - EYE) - .33) * m;
    if (ball < .5 && ed < o.x) { return vec4f(ed, 2., 0., sign(q.x)); }
    return o;
}
fn line(p: vec2f, a: vec2f, b: vec2f) -> f32 { let c = p - a; let d = b - a; return length(c - d * clamp(dot(c, d) / max(dot(d, d), 1e-5), 0., 1.)); }
fn box(p: vec2f, b: vec2f, r: f32) -> f32 { let d = abs(p) - b + r; return length(max(d, vec2f(0.))) - r; }

@vertex fn body_v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(select(-1., 3., i == 1u), select(-1., 3., i == 2u), 0., 1.);
}

@fragment fn body_f(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let unit = u.state.x;
    let lift = u.state.y;
    let lids = u.state.w;
    let mouth = u.more.x;
    let ball = u.more.y;
    let s = vec2f(pos.x - u.at.z, u.at.w - pos.y) / unit;
    let px = 1. / unit;
    piv = vec3f(0., .55 + lift, 0.);
    mask = 0u;
    let so = s - vec2f(.42 + lift * .35, -.3 - lift * .75);
    var sh = 1e3;
    for (var i = 0u; i < 8u; i++) {
        var m = 1e3;
        for (var j = 0u; j < 8u; j++) {
            let a = pr(u.joints[i * 9u + j].xyz);
            let b = pr(u.joints[i * 9u + j + 1u].xyz);
            let r = mix(u.arms[i].x, u.arms[i].y, f32(j) / 8.);
            m = min(m, line(s, a, b) - r);
            sh = min(sh, line(so, a, b) - r);
        }
        if (m < .32) { mask |= 1u << i; }
    }
    let sb = (length((so - vec2f(0., .12)) / vec2f(1.25, .72)) - 1.) * .8;
    let al = (1. - smoothstep(-.32, .5 + lift * .35, min(sh + .12, sb))) * u.more.z / (1. + lift * .6);
    let col = vec4f(0., 0., 0., al);
    let mid = vec3f(u.turn[0].y, u.turn[1].y, u.turn[2].y) * .65 + piv;
    if (mask == 0u && length(s - pr(mid)) > 2.) { return col; }

    let ro = vec3f(s.x, 0., 0.) + UP * s.y;
    var t = -4.5;
    var best = 1e3;
    var bt = 0.;
    var hit = false;
    for (var i = 0; i < 64; i++) {
        let d = shape(ro + F * t).x;
        if (d < best) { best = d; bt = t; }
        if (d < .004) { hit = true; break; }
        t += d * .9;
        if (t > 5.5) { break; }
    }
    let cov = select(1. - smoothstep(0., px * 1.3, best), 1., hit);
    if (cov <= 0.) { return col; }
    if (!hit) { t = bt; }
    let p = ro + F * t;
    let h = shape(p);
    let e = vec2f(1., -1.) * .006;
    let n = normalize(e.xyy * shape(p + e.xyy).x + e.yyx * shape(p + e.yyx).x + e.yxy * shape(p + e.yxy).x + e.xxx * shape(p + e.xxx).x);
    let q = local(p);
    let v = -F;
    let L = normalize(vec3f(-.45, .85, .62));
    let base = u.color.rgb;
    let pale = u.pale.rgb;
    let dark = u.dark.rgb;
    var c = base;
    var gloss = 1.;
    if (h.y < 1.5) {
        c = mix(base * 1.03, dark, (1. - smoothstep(-.1, 1.2, p.y - lift)) * .22);
        if (h.y > .5) {
            let A = u.arms[u32(h.w)];
            let un = dot(n, normalize(vec3f(p.x, .001, p.z)));
            let tip = smoothstep(.74, .84, h.z) * smoothstep(.05, .35, un) * (1. - ball);
            let holds = A.z * smoothstep(.3, .6, h.z) * smoothstep(-.75, -.2, n.y + .35);
            let pal = max(tip, holds * .75);
            c = mix(c, pale, pal);
            let k = fract(h.z * A.w * 3.2) - .5;
            let cup = 1. - smoothstep(.2, .32, length(vec2f(k, select(un - .75, n.x - .1 * n.y, A.z > .5) * 1.3)));
            c = mix(c, mix(pale, vec3f(1.), .75), cup * pal * .8);
            if (ball > .5) { c = mix(c, pale, .62); }
        } else if (ball < .5 && q.z > 0.) {
            let w = vec2f(abs(q.x), q.y);
            let fr = min(min(length(w - vec2f(.2, .74)) - .085, length(w - vec2f(.44, .8)) - .055), length(w - vec2f(.68, .92)) - .075);
            c = mix(c, dark, (1. - smoothstep(0., .03, fr)) * .55);
            let mo = q.xy - vec2f(0., .1);
            if (mouth < .15) {
                let smile = max(abs(length(mo - vec2f(0., .12)) - .17) - .018, mo.y);
                c = mix(c, dark * .45, 1. - smoothstep(0., .02, smile));
            } else {
                let op = length(mo / vec2f(.15 + .09 * max(mouth - 1., 0.), .02 + .13 * mouth)) - 1.;
                c = mix(c, vec3f(.32, .06, .07), 1. - smoothstep(0., .12, op));
                let to = length((mo + vec2f(0., .07 * mouth)) / vec2f(.09, .05 * mouth + .01)) - 1.;
                c = mix(c, vec3f(.95, .45, .45), (1. - smoothstep(0., .15, to)) * step(op, 0.));
            }
        }
    } else {
        let en = normalize(vec3f(q.x - h.w * EYE.x, q.y - EYE.y, q.z - EYE.z));
        let ax = normalize(vec3f(u.look.x + h.w * .04, u.look.y, 1.));
        let rx = normalize(cross(vec3f(0., 1., 0.), ax));
        let ry = cross(ax, rx);
        let w = vec2f(dot(en, rx), dot(en, ry));
        c = vec3f(.985, .98, .96);
        if (dot(en, ax) > 0.) {
            let r = length(w);
            c = mix(c, vec3f(.25, .16, .05), 1. - smoothstep(.68, .72, r));
            c = mix(c, mix(vec3f(1., .83, .3), vec3f(.88, .6, .13), smoothstep(.2, .6, r)), 1. - smoothstep(.62, .66, r));
            c = mix(c, vec3f(.06), 1. - smoothstep(0., .04, box(w, vec2f(.34, .19), .1)));
            c = mix(c, vec3f(1.), 1. - smoothstep(.09, .13, length(w - vec2f(-.17, .2))));
        }
        let lid = mix(1.15, -.62, lids);
        let li = en.y + .15 * en.x * h.w;
        if (li > lid) { c = mix(dark * .7, base, smoothstep(0., .1, li - lid)); gloss = .7; } else { gloss = 1.2; }
    }
    var df = dot(n, L) * .5 + .5;
    var ao = clamp(shape(p + n * .3).x / .3, 0., 1.);
    let sky = n.y * .5 + .5;
    if (h.y > 1.5) { ao = mix(ao, 1., .65); df = mix(df, 1., .35); }
    var lit = c * (mix(.5, 1.03, df * df) * mix(.72, 1., ao) + .13 * sky);
    lit = mix(lit, lit * dark / max(max(dark.r, max(dark.g, dark.b)), .01), (1. - df) * .4);
    let rf = reflect(F, n);
    let lx = normalize(cross(vec3f(0., 1., 0.), L));
    let ly = cross(L, lx);
    let up = dot(rf, L);
    let pane = select(0., 1. - smoothstep(0., .07, box(vec2f(dot(rf, lx) + .05, dot(rf, ly)), vec2f(.17, .14), .05)), up > 0.);
    lit += vec3f(1., .96, .9) * pane * select(.16, .5, h.y < .5) * gloss;
    let edge = pow(1. - clamp(dot(n, v), 0., 1.), 3.);
    lit += mix(base, vec3f(1.), .45) * edge * max(dot(n, normalize(vec3f(.9, .25, .25))), 0.) * .45;
    lit += pow(max(up, 0.), 18.) * .07 * gloss;
    return vec4f(min(lit, vec3f(1.)) * cov, cov + col.a * (1. - cov));
}

struct Out {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) n: u32,
}

@vertex fn sign_v(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Out {
    let uv = vec2f(f32(i & 1u), f32(i >> 1u)) * 2. - 1.;
    let p = signs[n].at.xy + uv * signs[n].at.z;
    var o: Out;
    o.pos = vec4f(p.x / u.at.x * 2. - 1., 1. - p.y / u.at.y * 2., 0., 1.);
    o.uv = vec2f(uv.x, -uv.y);
    o.n = n;
    return o;
}

@fragment fn sign_f(in: Out) -> @location(0) vec4f {
    let s = signs[in.n];
    let c = cos(s.at.w);
    let n = sin(s.at.w);
    let p = vec2f(in.uv.x * c + in.uv.y * n, in.uv.y * c - in.uv.x * n) * 1.15;
    let kind = i32(s.more.x);
    let px = 1.15 / s.at.z;
    var d: f32;
    if (kind == 0) { // heart
        let q = vec2f(abs(p.x), p.y + .62) / 1.05;
        if (q.y + q.x > 1.) {
            d = length(q - vec2f(.25, .75)) - .3536;
        } else {
            d = min(length(q - vec2f(0., 1.)), length(q - vec2f(.5 * max(q.x + q.y, 0.)))) * sign(q.x - q.y);
        }
    } else if (kind == 1) { // star
        let k = 6.2832 / 5.;
        let a = abs(fract(atan2(p.x, p.y) / k + .5) - .5) * k;
        let q = length(p) * vec2f(sin(a), cos(a));
        let t = vec2f(0., .85);
        let g = .42 * vec2f(sin(k / 2.), cos(k / 2.)) - t;
        d = (q.x * g.y - q.y * g.x + t.y * g.x) / -length(g) - .06;
    } else if (kind == 2) { // Z
        d = min(min(line(p, vec2f(-.5, .55), vec2f(.5, .55)), line(p, vec2f(.5, .55), vec2f(-.5, -.55))), line(p, vec2f(-.5, -.55), vec2f(.5, -.55))) - .13;
    } else if (kind == 3) { // dash
        d = line(p, vec2f(-.7, 0.), vec2f(.7, 0.)) - .16;
    } else if (kind == 4) { // ring, it grows
        d = abs(length(p) - mix(.25, .95, 1. - pow(1. - s.more.y, 2.))) - s.more.z * px * .5;
    } else if (kind == 6) { // sheet
        let q = abs(p) - vec2f(.58, .78);
        d = length(max(q, vec2f(0.))) + min(max(q.x, q.y), 0.) - .1;
    } else { // dot
        d = length(p) - .8;
    }
    let a = (1. - smoothstep(-px, px, d)) * s.color.a;
    return vec4f(s.color.rgb * a, a);
}
