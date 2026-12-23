// Horizon des événements de la porte des étoiles (`src/stargate.rs`), sans éclairage.
//
// `state` : x = temps (s), y = opacité (0..1), z = intensité (1 au repos, plus pendant
// les éclats), w = forme : 0 pour le disque (uv centré sur 0,5), 1 pour le jet (u autour
// de l'axe, v de la base à la pointe).
//
// Shader autonome (pas d'import) : on ne relit que les sorties du vertex shader de Bevy
// dont on a besoin, à leurs emplacements.

struct FragmentInput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> state: vec4<f32>;

const TAU: f32 = 6.2831853;
const DEEP: vec3<f32> = vec3<f32>(0.005, 0.05, 0.40);
const MID: vec3<f32> = vec3<f32>(0.05, 0.32, 0.95);
const LIGHT: vec3<f32> = vec3<f32>(0.50, 0.85, 1.00);

fn shade(level: f32) -> vec3<f32> {
    let l = clamp(level, 0.0, 1.0);
    if l < 0.5 {
        return mix(DEEP, MID, l * 2.0);
    }
    return mix(MID, LIGHT, (l - 0.5) * 2.0);
}

fn disc(uv: vec2<f32>, t: f32) -> vec4<f32> {
    let p = (uv - vec2<f32>(0.5)) * 2.0;
    let r = length(p);
    // Le remous tourne plus vite au centre ; les angles se tordent avec le rayon.
    let swirl = atan2(p.y, p.x) + 0.9 * (1.0 - r) * (1.0 - r) + t * 0.35
        + 0.25 * sin(r * 7.0 - t * 1.6);
    // Vagues concentriques qui partent du centre, déformées par le remous.
    let waves = sin(r * 26.0 - t * 4.2 + 1.3 * sin(swirl * 3.0 + t * 0.8));
    // Reflets mouvants (motif d'interférence).
    let glints = sin(swirl * 5.0 + r * 13.0 - t * 1.9) * sin(swirl * 7.0 - r * 19.0 + t * 2.6);
    var level = 0.34 + 0.2 * waves + 0.24 * glints * glints;
    // Cœur clair, bord vif qui pulse doucement.
    level += 0.45 * pow(max(1.0 - r, 0.0), 3.0);
    level += smoothstep(0.82, 0.98, r) * (0.55 + 0.15 * sin(t * 3.0 + swirl * 2.0));
    // Opaque : ce qui est derrière la porte (lueurs des pylônes) ne doit pas transparaître.
    let alpha = 1.0 - smoothstep(0.96, 1.0, r);
    return vec4<f32>(shade(level), alpha);
}

fn jet(uv: vec2<f32>, t: f32) -> vec4<f32> {
    let around = uv.x * TAU;
    let along = uv.y;
    // Filets qui filent vers la pointe, en spirale.
    let streaks = 0.5 + 0.5 * sin(around * 9.0 + along * 6.0 - t * 14.0);
    let foam = 0.5 + 0.5 * sin(around * 23.0 - along * 11.0 - t * 21.0);
    let level = 0.22 + 0.55 * streaks + 0.2 * foam * streaks + 0.25 * (1.0 - along);
    // Filets nets, plus transparents vers la pointe.
    let alpha = (1.0 - 0.5 * along * along * along) * (0.5 + 0.5 * streaks);
    return vec4<f32>(shade(level), alpha);
}

@fragment
fn fragment(in: FragmentInput) -> @location(0) vec4<f32> {
    var color: vec4<f32>;
    if state.w < 0.5 {
        color = disc(in.uv, state.x);
    } else {
        color = jet(in.uv, state.x);
    }
    return vec4<f32>(color.rgb * state.z, clamp(color.a * state.y, 0.0, 1.0));
}
