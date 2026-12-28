// The octopus: one shape of a head and eight arms, found along the line of sight of each
// pixel. Colours come out multiplied by their opacity.
//
// It is a compute program and not the usual triangles, and it looks only at what `tiles` in
// `paint.rs` names for the place: both keep the memory and the time of the graphics card small.
#include <metal_stdlib>
using namespace metal;

struct Body {
    float4 at;     // pixels of the picture, then where it sits in it
    float4 state;  // pixels in a unit, how high it flies, squash, eyelids
    float4 more;   // mouth, ball, shadow
    float4 look;
    float4 turn[3];
    float4 color, pale, dark;
    float4 arms[8];
    float4 joints[72];
};
struct Sign {
    float4 at;     // place in pixels, size, turn
    float4 color;
    float4 more;   // what it is, age, stroke in pixels
};
// what can be seen in a square of the picture, a bit for each part
struct Tile {
    uint2 arms, shade;
    uint signs[3];
    uint body;     // 1 the head, 2 the shadow of it
    float near, far;
};

constant float CA = 0.8870, SA = 0.4618;
constant float3 F = float3(0, -SA, -CA), EYE = float3(.56, .3, .82);
constant uint HEAD = 64, EYES = 65;

static float2 pr(float3 p) { return float2(p.x, p.y * CA - p.z * SA); }
static float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
static float3 local(constant Body& u, float3 p) {
    float3 d = p - float3(0, .55 + u.state.y, 0);
    float3 q = u.turn[0].xyz * d.x + u.turn[1].xyz * d.y + u.turn[2].xyz * d.z;
    float s = u.state.z, w = sqrt(s);
    return float3(q.x * w, (q.y + .5) / s - .5, q.z * w);
}
// how far along a piece of an arm the point is: 0 at the body, 1 at the tip
static float along(constant Body& u, uint n, float3 p) {
    float3 a = u.joints[(n >> 3) + n].xyz, e = u.joints[(n >> 3) + n + 1].xyz - a;
    return (float(n & 7) + clamp(dot(p - a, e) / max(dot(e, e), 1e-5), 0., 1.)) / 8.;
}
// how far, and what is nearest: a piece of an arm, the head or the eyes
static float shape(constant Body& u, uint2 mask, bool head, float3 p, thread uint& who) {
    float ball = u.more.y, d = 1e3, ed = 1e3, ad = 1e3;
    who = HEAD;
    if (head) {
        float3 q = local(u, p), c = q - float3(0, .06, -.02);
        float m = min(u.state.z, 1.) * .92;
        // a cone with round ends
        float2 r = float2(length(c.xz), c.y);
        float k = dot(r, float2(.181818, .983332));
        float cone = k < 0. ? length(r) - .8 : k > 1.081665 ? length(r - float2(0, 1.1)) - 1. : dot(r, float2(.983332, -.181818)) - .8;
        d = mix(cone, length(q - float3(0, .45, 0)) - .96, ball) * m;
        if (ball < .5) ed = (length(float3(abs(q.x), q.yz) - EYE) - .33) * m;
    }
    for (uint w = 0; w < 2; w++) {
        for (uint b = mask[w]; b != 0; b &= b - 1) {
            uint n = ctz(b) + w * 32;
            float3 a = u.joints[(n >> 3) + n].xyz, e = u.joints[(n >> 3) + n + 1].xyz - a;
            a = p - a;
            float h = clamp(dot(a, e) / max(dot(e, e), 1e-5), 0., 1.);
            float f = length(a - e * h) - mix(u.arms[n >> 3].x, u.arms[n >> 3].y, pow((float(n & 7) + h) / 8., .8));
            if (f < ad) {
                ad = f;
                if (f < d) who = n;
            }
        }
    }
    d = smin(d, ad, .26 * (1. - ball * .8));
    if (ed < d) {
        d = ed;
        who = EYES;
    }
    return d;
}
static float line(float2 p, float2 a, float2 b) { float2 c = p - a, d = b - a; return length(c - d * clamp(dot(c, d) / max(dot(d, d), 1e-5), 0., 1.)); }
static float box(float2 p, float2 b, float r) { float2 d = abs(p) - b + r; return length(max(d, 0.)) - r; }

static float4 octopus(constant Body& u, constant Tile& tile, float2 at) {
    float unit = u.state.x, lift = u.state.y, lids = u.state.w, mouth = u.more.x, ball = u.more.y;
    float2 s = float2(at.x - u.at.z, u.at.w - at.y) / unit;
    float px = 1. / unit;
    float2 so = s - float2(.42 + lift * .35, -.3 - lift * .75);
    float sh = 1e3;
    for (uint w = 0; w < 2; w++) {
        for (uint b = tile.shade[w]; b != 0; b &= b - 1) {
            uint n = ctz(b) + w * 32, j = (n >> 3) + n;
            sh = min(sh, line(so, pr(u.joints[j].xyz), pr(u.joints[j + 1].xyz)) - mix(u.arms[n >> 3].x, u.arms[n >> 3].y, float(n & 7) / 8.));
        }
    }
    float sb = tile.body & 2 ? (length((so - float2(0, .12)) / float2(1.25, .72)) - 1.) * .8 : 1e3;
    float al = (1. - smoothstep(-.32, .5 + lift * .35, min(sh + .12, sb))) * u.more.z / (1. + lift * .6);
    float4 col = float4(0, 0, 0, al);
    bool head = tile.body & 1;
    if (!head && all(tile.arms == 0)) return col;

    float3 ro = float3(s.x, CA * s.y, -SA * s.y);
    float t = tile.near, best = 1e3, bt = t;
    bool hit = false;
    uint who;
    for (int i = 0; i < 64; i++) {
        float d = shape(u, tile.arms, head, ro + F * t, who);
        if (d < best) { best = d; bt = t; }
        if (d < .004) { hit = true; break; }
        t += d * .9;
        if (t > tile.far) break;
    }
    float cov = hit ? 1. : 1. - smoothstep(0., px * 1.3, best);
    if (cov <= 0.) return col;
    float3 p = ro + F * bt;
    shape(u, tile.arms, head, p, who);
    uint no;
    float2 e = float2(1, -1) * .006;
    float3 n = normalize(e.xyy * shape(u, tile.arms, head, p + e.xyy, no) + e.yyx * shape(u, tile.arms, head, p + e.yyx, no) + e.yxy * shape(u, tile.arms, head, p + e.yxy, no) + e.xxx * shape(u, tile.arms, head, p + e.xxx, no));
    float3 q = local(u, p), v = -F, L = normalize(float3(-.45, .85, .62));
    float3 base = u.color.rgb, pale = u.pale.rgb, dark = u.dark.rgb, c = base;
    float gloss = 1.;
    bool arm = who < HEAD, eye = who == EYES;
    if (!eye) {
        c = mix(base * 1.03, dark, smoothstep(1.2, -.1, p.y - lift) * .22);
        if (arm) {
            float hz = along(u, who, p);
            float4 A = u.arms[who >> 3];
            float un = dot(n, normalize(float3(p.x, .001, p.z)));
            float tip = smoothstep(.74, .84, hz) * smoothstep(.05, .35, un) * (1. - ball);
            float holds = A.z * smoothstep(.3, .6, hz) * smoothstep(-.75, -.2, n.y + .35);
            float pal = max(tip, holds * .75);
            c = mix(c, pale, pal);
            float k = fract(hz * A.w * 3.2) - .5;
            float cup = 1. - smoothstep(.2, .32, length(float2(k, (A.z > .5 ? n.x - .1 * n.y : un - .75) * 1.3)));
            c = mix(c, mix(pale, float3(1), .75), cup * pal * .8);
            if (ball > .5) c = mix(c, pale, .62);
        } else if (ball < .5 && q.z > 0.) {
            float2 w = float2(abs(q.x), q.y);
            float fr = min(min(length(w - float2(.2, .74)) - .085, length(w - float2(.44, .8)) - .055), length(w - float2(.68, .92)) - .075);
            c = mix(c, dark, (1. - smoothstep(0., .03, fr)) * .55);
            float2 mo = q.xy - float2(0, .1);
            if (mouth < .15) {
                float smile = max(abs(length(mo - float2(0, .12)) - .17) - .018, mo.y);
                c = mix(c, dark * .45, 1. - smoothstep(0., .02, smile));
            } else {
                float op = length(mo / float2(.15 + .09 * max(mouth - 1., 0.), .02 + .13 * mouth)) - 1.;
                c = mix(c, float3(.32, .06, .07), 1. - smoothstep(0., .12, op));
                float to = length((mo + float2(0, .07 * mouth)) / float2(.09, .05 * mouth + .01)) - 1.;
                c = mix(c, float3(.95, .45, .45), (1. - smoothstep(0., .15, to)) * step(op, 0.));
            }
        }
    } else {
        float side = sign(q.x);
        float3 en = normalize(float3(q.x - side * EYE.x, q.y - EYE.y, q.z - EYE.z));
        float3 ax = normalize(float3(u.look.x + side * .04, u.look.y, 1.));
        float3 rx = normalize(cross(float3(0, 1, 0), ax)), ry = cross(ax, rx);
        float2 w = float2(dot(en, rx), dot(en, ry));
        c = float3(.985, .98, .96);
        if (dot(en, ax) > 0.) {
            float r = length(w);
            c = mix(c, float3(.25, .16, .05), 1. - smoothstep(.68, .72, r));
            c = mix(c, mix(float3(1., .83, .3), float3(.88, .6, .13), smoothstep(.2, .6, r)), 1. - smoothstep(.62, .66, r));
            c = mix(c, float3(.06), 1. - smoothstep(0., .04, box(w, float2(.34, .19), .1)));
            c = mix(c, float3(1), 1. - smoothstep(.09, .13, length(w - float2(-.17, .2))));
        }
        float lid = mix(1.15, -.62, lids), li = en.y + .15 * en.x * side;
        if (li > lid) { c = mix(dark * .7, base, smoothstep(0., .1, li - lid)); gloss = .7; } else gloss = 1.2;
    }
    float df = dot(n, L) * .5 + .5, ao = clamp(shape(u, tile.arms, head, p + n * .3, no) / .3, 0., 1.), sky = n.y * .5 + .5;
    if (eye) { ao = mix(ao, 1., .65); df = mix(df, 1., .35); }
    float3 lit = c * (mix(.5, 1.03, df * df) * mix(.72, 1., ao) + .13 * sky);
    lit = mix(lit, lit * dark / max(max3(dark.r, dark.g, dark.b), .01), (1. - df) * .4);
    float3 rf = reflect(F, n), lx = normalize(cross(float3(0, 1, 0), L)), ly = cross(L, lx);
    float up = dot(rf, L);
    float pane = up > 0. ? 1. - smoothstep(0., .07, box(float2(dot(rf, lx) + .05, dot(rf, ly)), float2(.17, .14), .05)) : 0.;
    lit += float3(1., .96, .9) * pane * (!arm && !eye ? .5 : .16) * gloss;
    float edge = pow(1. - max(dot(n, v), 0.), 3.);
    lit += mix(base, float3(1), .45) * edge * max(dot(n, normalize(float3(.9, .25, .25))), 0.) * .45;
    lit += pow(max(up, 0.), 18.) * .07 * gloss;
    return float4(min(lit, 1.) * cov, cov + col.a * (1. - cov));
}

static float4 sign_at(constant Sign& s, float2 at) {
    float2 uv = float2(at.x - s.at.x, s.at.y - at.y) / s.at.z;
    if (max(abs(uv.x), abs(uv.y)) > 1.) return float4(0);
    float c = cos(s.at.w), n = sin(s.at.w);
    float2 p = float2(uv.x * c + uv.y * n, uv.y * c - uv.x * n) * 1.15;
    int kind = int(s.more.x);
    float px = 1.15 / s.at.z, d;
    if (kind == 0) { // heart
        float2 q = float2(abs(p.x), p.y + .62) / 1.05;
        d = q.y + q.x > 1. ? length(q - float2(.25, .75)) - .3536 : min(length(q - float2(0, 1)), length(q - .5 * max(q.x + q.y, 0.))) * sign(q.x - q.y);
    } else if (kind == 1) { // star
        float a = atan2(p.x, p.y), k = 6.2832 / 5.;
        a = abs(fract(a / k + .5) - .5) * k;
        float2 q = length(p) * float2(sin(a), cos(a)), t = float2(0, .85), w = .42 * float2(sin(k / 2.), cos(k / 2.)), g = w - t;
        d = (q.x * g.y - q.y * g.x + t.y * g.x) / -length(g) - .06;
    } else if (kind == 2) { // Z
        d = min(min(line(p, float2(-.5, .55), float2(.5, .55)), line(p, float2(.5, .55), float2(-.5, -.55))), line(p, float2(-.5, -.55), float2(.5, -.55))) - .13;
    } else if (kind == 3) { // dash
        d = line(p, float2(-.7, 0), float2(.7, 0)) - .16;
    } else if (kind == 4) { // ring, it grows
        d = abs(length(p) - mix(.25, .95, 1. - pow(1. - s.more.y, 2.))) - s.more.z * px * .5;
    } else if (kind == 6) { // sheet
        float2 q = abs(p) - float2(.58, .78);
        d = length(max(q, 0.)) + min(max(q.x, q.y), 0.) - .1;
    } else { // dot
        d = length(p) - .8;
    }
    float a = (1. - smoothstep(-px, px, d)) * s.color.a;
    return float4(s.color.rgb * a, a);
}

kernel void draw(uint2 g [[thread_position_in_grid]], constant Body& u [[buffer(0)]], constant Tile* tiles [[buffer(1)]], constant Sign* signs [[buffer(2)]], texture2d<float, access::write> to [[texture(0)]]) {
    if (float(g.x) >= u.at.x || float(g.y) >= u.at.y) return;
    constant Tile& tile = tiles[g.y / 16 * ((uint(u.at.x) + 15) / 16) + g.x / 16];
    float2 at = float2(g) + .5;
    float4 c = float4(0);
    if (any(tile.arms != 0) || any(tile.shade != 0) || tile.body != 0) c = octopus(u, tile, at);
    for (uint w = 0; w < 3; w++) {
        for (uint b = tile.signs[w]; b != 0; b &= b - 1) {
            float4 o = sign_at(signs[ctz(b) + w * 32], at);
            c = o + c * (1. - o.a);
        }
    }
    to.write(c, g);
}
