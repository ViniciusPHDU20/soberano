use std::f64::consts::PI;

pub const RATE: usize = 48_000;
const RATE_F: f64 = RATE as f64;

pub const EVENTS: &[&str] = &[
    "theme",
    "open",
    "close",
    "workspace",
    "notify",
    "error",
    "volume",
    "mute",
    "shot",
    "lock",
    "key",
];

pub const THEME_SLUGS: &[&str] = &[
    "nordic-slate",
    "cyberpunk-glow",
    "catppuccin-velvet",
    "japanese-minimalist",
    "everforest-mist",
    "crimson-eclipse",
    "aurora-soundstage",
    "tokyo-sakura",
    "glassmorphism-frost",
    "rog-cyber-hud",
    "swiss-editorial",
    "retro-terminal",
    "archipelago-float",
    "macos-dock",
    "stealth-dark",
    "blueprint-cyanotype",
    "portal-c137",
    "baphomet-sigil",
    "chronos-astrolabe",
    "radar-sonar",
    "origami-paper",
    "synthwave-tape",
    "biolum-reef",
];

/// Deterministic SplitMix64 PRNG for noise transients and Karplus-Strong excitation.
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9e37_79b9_7f4a_7c15),
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform float in [-1.0, 1.0].
    fn uniform_bipolar(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
        u * 2.0 - 1.0
    }
}

fn env_ad(n: usize, atk_s: f64, dec_curve: f64) -> Vec<f64> {
    let a = ((atk_s * RATE_F) as usize).max(16).min((n / 3).max(16)).min(n);
    let mut env = vec![0.0; n];
    if a > 1 {
        let denom = (a - 1) as f64;
        for (i, slot) in env.iter_mut().take(a).enumerate() {
            *slot = ((i as f64 / denom) * (PI * 0.5)).sin();
        }
    } else if a == 1 {
        env[0] = 1.0;
    }
    let rem = n - a;
    if rem > 0 {
        let denom = (rem.saturating_sub(1)).max(1) as f64;
        for (i, slot) in env.iter_mut().skip(a).enumerate() {
            let t = i as f64 / denom;
            *slot = (-dec_curve * t).exp() * (1.0 - t * 0.15);
        }
    }
    let tail = ((0.008 * RATE_F) as usize).max(64).min(n / 4).min(n);
    if tail > 1 {
        let start = n - tail;
        let denom = (tail - 1) as f64;
        for i in 0..tail {
            let fade = 1.0 - (i as f64 / denom);
            env[start + i] *= fade;
        }
    }
    env
}

fn lp1(sig: &[f64], cutoff_hz: f64) -> Vec<f64> {
    if cutoff_hz >= RATE_F * 0.45 {
        return sig.to_vec();
    }
    let rc = 1.0 / (2.0 * PI * cutoff_hz.max(40.0));
    let dt = 1.0 / RATE_F;
    let a = dt / (rc + dt);
    let b = 1.0 - a;
    let mut out = Vec::with_capacity(sig.len());
    let mut y = 0.0;
    for &x in sig {
        y = a * x + b * y;
        out.push(y);
    }
    out
}

fn hp1(sig: &[f64], cutoff_hz: f64) -> Vec<f64> {
    if cutoff_hz <= 20.0 {
        return sig.to_vec();
    }
    let low = lp1(sig, cutoff_hz);
    sig.iter().zip(&low).map(|(s, l)| s - l).collect()
}

fn reverb(sig: &[f64], wet: f64, room_scale: f64) -> Vec<f64> {
    if wet <= 0.01 {
        return sig.to_vec();
    }
    let pad = (0.18 * room_scale * RATE_F) as usize;
    let len = sig.len() + pad;
    let mut buf = vec![0.0; len];
    buf[..sig.len()].copy_from_slice(sig);

    let taps = [
        ((0.019 * room_scale * RATE_F) as usize, 0.52),
        ((0.031 * room_scale * RATE_F) as usize, 0.38),
        ((0.053 * room_scale * RATE_F) as usize, 0.27),
        ((0.089 * room_scale * RATE_F) as usize, 0.18),
        ((0.137 * room_scale * RATE_F) as usize, 0.11),
    ];
    let mut acc = vec![0.0; len];
    for (d, g) in taps {
        if d > 0 && d < len {
            for i in d..len {
                acc[i] += buf[i - d] * g;
            }
        }
    }
    let acc_lp = lp1(&acc, 5500.0);
    let dry_gain = 1.0 - wet * 0.4;
    let mut mix: Vec<f64> = buf
        .iter()
        .zip(&acc_lp)
        .map(|(b, a)| b * dry_gain + a * wet)
        .collect();
    let tail = ((0.025 * RATE_F) as usize).min(len / 4);
    if tail > 1 {
        let start = len - tail;
        let denom = (tail - 1) as f64;
        for i in 0..tail {
            mix[start + i] *= 1.0 - (i as f64 / denom);
        }
    }
    mix
}

fn noise_burst(dur: f64, lp_hz: f64, hp_hz: f64, seed: u64) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(64);
    let mut rng = Rng::new(seed);
    let raw: Vec<f64> = (0..n).map(|_| rng.uniform_bipolar()).collect();
    let x = hp1(&lp1(&raw, lp_hz), hp_hz);
    let env = env_ad(n, 0.0015, 7.0);
    x.into_iter().zip(env).map(|(v, e)| v * e).collect()
}

fn karplus(freq: f64, dur: f64, bright: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(128);
    let delay = ((RATE_F / freq.max(40.0)).round() as usize).max(4);
    let mut rng = Rng::new(seed);
    let exc: Vec<f64> = (0..delay).map(|_| rng.uniform_bipolar()).collect();
    let mut ring = lp1(&exc, freq * (3.0 + bright * 8.0));
    let mut out = Vec::with_capacity(n);
    let mut idx = 0usize;
    let mut prev = ring[delay - 1];
    let c = 0.5 * (0.45 + 0.5 * bright);
    for _ in 0..n {
        let cur = ring[idx];
        out.push(cur);
        let flt = damp * (c * cur + (1.0 - c) * prev);
        prev = cur;
        ring[idx] = flt;
        idx = (idx + 1) % delay;
    }
    let tail = ((0.015 * RATE_F) as usize).min(n / 4);
    if tail > 1 {
        let start = n - tail;
        let denom = (tail - 1) as f64;
        for i in 0..tail {
            out[start + i] *= 1.0 - (i as f64 / denom);
        }
    }
    out
}

fn modal(freq: f64, partials: &[(f64, f64, f64)], dur: f64, atk: f64) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(128);
    let mut out = vec![0.0; n];
    for &(ratio, amp, decay) in partials {
        let f = freq * ratio;
        if f >= RATE_F * 0.45 {
            continue;
        }
        let w = 2.0 * PI * f / RATE_F;
        let d = decay / RATE_F;
        for (i, slot) in out.iter_mut().enumerate() {
            let fi = i as f64;
            *slot += amp * (w * fi).sin() * (-d * fi).exp();
        }
    }
    let env = env_ad(n, atk, 0.6);
    for (s, e) in out.iter_mut().zip(env) {
        *s *= e;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn fm_tone(
    f0: f64,
    f1: f64,
    mod_ratio: f64,
    idx0: f64,
    idx1: f64,
    dur: f64,
    atk: f64,
    dec: f64,
    crush_bits: u32,
) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(128);
    let env = env_ad(n, atk, dec);
    let mut out = Vec::with_capacity(n);
    let mut c_phase = 0.0;
    let mut m_phase = 0.0;
    let ratio = f1 / f0.max(20.0);
    let inv_n = 1.0 / (n as f64);
    let levels = if crush_bits > 0 {
        (1u64 << crush_bits) as f64
    } else {
        0.0
    };

    for (i, e) in env.into_iter().enumerate() {
        let frac = (i as f64) * inv_n;
        let freq = f0 * ratio.powf(frac);
        let idx = idx0 + (idx1 - idx0) * frac;
        c_phase += 2.0 * PI * freq / RATE_F;
        m_phase += 2.0 * PI * (freq * mod_ratio) / RATE_F;
        let mut s = (c_phase + idx * m_phase.sin()).sin() * e;
        if crush_bits > 0 {
            s = (s * levels).round() / levels;
        }
        out.push(s);
    }
    out
}

fn pulse_arp(freqs: &[f64], step_s: f64, duty: f64, glide_end: bool) -> Vec<f64> {
    let step_n = ((step_s * RATE_F) as usize).max(64);
    let mut out = Vec::with_capacity(freqs.len() * step_n);
    for (i, &f) in freqs.iter().enumerate() {
        let dec = if glide_end && i + 1 == freqs.len() {
            5.5
        } else {
            2.2
        };
        let env = env_ad(step_n, 0.001, dec);
        for (j, e) in env.into_iter().enumerate() {
            let ph = ((f * (j as f64) / RATE_F) % 1.0 + 1.0) % 1.0;
            let w = if ph < duty { 0.85 } else { -0.85 };
            out.push(w * e);
        }
    }
    lp1(&out, 9200.0)
}

fn shimmer_chord(
    root: f64,
    ratios: &[f64],
    dur: f64,
    atk: f64,
    detune_cents: f64,
    warm_drive: f64,
) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(128);
    let mut out = vec![0.0; n];
    let detune = 2.0_f64.powf(detune_cents / 1200.0);
    for (idx, &r) in ratios.iter().enumerate() {
        let f = root * r;
        let amp = 1.0 / (1.0 + (idx as f64) * 0.45);
        let w0 = 2.0 * PI * f / RATE_F;
        let w_up = 2.0 * PI * (f * detune) / RATE_F;
        let w_dn = 2.0 * PI * (f / detune) / RATE_F;
        for (i, slot) in out.iter_mut().enumerate() {
            let fi = i as f64;
            *slot += amp * (w0 * fi).sin();
            *slot += amp * 0.55 * (w_up * fi + 0.7).sin();
            *slot += amp * 0.55 * (w_dn * fi + 1.4).sin();
        }
    }
    if warm_drive > 0.0 {
        let drive = 1.0 + warm_drive;
        for s in &mut out {
            *s = (*s * drive).tanh();
        }
    }
    let env = env_ad(n, atk, 2.8);
    for (s, e) in out.iter_mut().zip(env) {
        *s *= e;
    }
    out
}

fn wood_hit(f_start: f64, f_end: f64, dur: f64, pitch_tau: f64, harmonic: f64) -> Vec<f64> {
    let n = ((dur * RATE_F) as usize).max(96);
    let env = env_ad(n, 0.0012, 8.0);
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0;
    for (i, e) in env.into_iter().enumerate() {
        let t = (i as f64) / RATE_F;
        let f = f_end + (f_start - f_end) * (-t / pitch_tau).exp();
        ph += 2.0 * PI * f / RATE_F;
        let s = 0.78 * ph.sin() + 0.25 * (ph * harmonic).sin() * (-t * 45.0).exp();
        out.push(s * e);
    }
    out
}

fn scale(mut v: Vec<f64>, g: f64) -> Vec<f64> {
    for s in &mut v {
        *s *= g;
    }
    v
}

fn concat_gaps(parts: &[Vec<f64>], gap_s: f64) -> Vec<f64> {
    let gap = ((gap_s * RATE_F) as usize).max(1);
    let total: usize = parts.iter().map(Vec::len).sum::<usize>()
        + parts.len().saturating_sub(1) * gap;
    let mut out = Vec::with_capacity(total);
    for (idx, p) in parts.iter().enumerate() {
        if idx > 0 {
            out.resize(out.len() + gap, 0.0);
        }
        out.extend_from_slice(p);
    }
    out
}

fn mix(a: &[f64], b: &[f64], delay_s: f64, b_gain: f64) -> Vec<f64> {
    let d = (delay_s * RATE_F) as usize;
    let total = a.len().max(d + b.len());
    let mut out = vec![0.0; total];
    for (i, &v) in a.iter().enumerate() {
        out[i] += v;
    }
    for (i, &v) in b.iter().enumerate() {
        out[d + i] += v * b_gain;
    }
    out
}

pub fn synthesize(slug: &str, event: &str) -> Vec<f64> {
    match slug {
        "nordic-slate" => {
            let base = 392.0;
            match event {
                "theme" => {
                    let s = shimmer_chord(base * 0.5, &[1.0, 1.5, 2.0, 3.0], 0.72, 0.025, 3.5, 0.0);
                    reverb(&lp1(&s, 9000.0), 0.26, 1.3)
                }
                "open" => reverb(&modal(base, &[(1.0, 0.8, 12.0), (2.0, 0.35, 16.0)], 0.14, 0.004), 0.16, 0.9),
                "close" => reverb(&modal(base * 0.75, &[(1.0, 0.8, 14.0), (1.5, 0.25, 18.0)], 0.14, 0.003), 0.14, 0.8),
                "workspace" => reverb(
                    &concat_gaps(
                        &[
                            modal(base * 1.5, &[(1.0, 0.8, 22.0)], 0.07, 0.002),
                            modal(base * 2.0, &[(1.0, 0.7, 18.0)], 0.09, 0.002),
                        ],
                        0.022,
                    ),
                    0.18,
                    0.9,
                ),
                "notify" => reverb(
                    &modal(base * 2.0, &[(1.0, 0.9, 5.0), (1.5, 0.5, 7.0), (3.0, 0.25, 10.0)], 0.52, 0.008),
                    0.28,
                    1.2,
                ),
                "error" => reverb(
                    &concat_gaps(
                        &[
                            fm_tone(220.0, 196.0, 1.0, 0.6, 0.2, 0.10, 0.002, 4.5, 0),
                            fm_tone(196.0, 147.0, 1.0, 0.6, 0.2, 0.14, 0.002, 4.5, 0),
                        ],
                        0.03,
                    ),
                    0.15,
                    1.0,
                ),
                "volume" => modal(base * 2.5, &[(1.0, 0.9, 55.0)], 0.042, 0.001),
                "key" => modal(1174.66, &[(1.0, 0.9, 72.0), (2.0, 0.28, 95.0)], 0.036, 0.001),
                "mute" => mix(
                    &noise_burst(0.08, 1600.0, 180.0, 7),
                    &fm_tone(392.0, 220.0, 1.0, 0.2, 0.0, 0.09, 0.002, 4.5, 0),
                    0.0,
                    0.4,
                ),
                "shot" => reverb(
                    &concat_gaps(
                        &[
                            noise_burst(0.015, 7000.0, 1200.0, 7),
                            modal(base * 2.0, &[(1.0, 0.9, 26.0)], 0.08, 0.002),
                        ],
                        0.02,
                    ),
                    0.16,
                    1.0,
                ),
                _ => reverb(&fm_tone(base * 1.5, base * 0.5, 1.5, 0.4, 0.0, 0.48, 0.01, 4.0, 0), 0.26, 1.2),
            }
        }
        "cyberpunk-glow" => match event {
            "theme" => {
                let s1 = fm_tone(110.0, 440.0, 2.0, 4.5, 0.8, 0.34, 0.002, 3.2, 5);
                let s2 = fm_tone(330.0, 660.0, 1.5, 2.2, 0.3, 0.44, 0.003, 3.8, 6);
                reverb(&mix(&s1, &s2, 0.11, 0.85), 0.22, 0.85)
            }
            "open" => reverb(&fm_tone(260.0, 780.0, 2.0, 3.2, 0.4, 0.11, 0.001, 6.0, 5), 0.14, 1.0),
            "close" => reverb(&fm_tone(640.0, 190.0, 2.0, 2.8, 0.5, 0.11, 0.001, 6.5, 5), 0.14, 1.0),
            "workspace" => concat_gaps(
                &[
                    fm_tone(440.0, 520.0, 1.5, 2.5, 0.5, 0.055, 0.002, 4.5, 5),
                    fm_tone(660.0, 880.0, 1.5, 2.0, 0.2, 0.065, 0.002, 4.5, 6),
                ],
                0.016,
            ),
            "notify" => reverb(
                &concat_gaps(
                    &[
                        fm_tone(587.0, 587.0, 2.5, 2.2, 0.1, 0.09, 0.002, 4.5, 6),
                        fm_tone(880.0, 880.0, 2.0, 1.2, 0.1, 0.26, 0.002, 4.5, 0),
                    ],
                    0.02,
                ),
                0.20,
                1.0,
            ),
            "error" => concat_gaps(
                &[
                    fm_tone(180.0, 140.0, 1.41, 4.0, 1.5, 0.09, 0.002, 4.5, 4),
                    fm_tone(140.0, 95.0, 1.41, 4.5, 2.0, 0.13, 0.002, 4.5, 4),
                ],
                0.025,
            ),
            "volume" => fm_tone(780.0, 920.0, 2.0, 2.2, 0.2, 0.036, 0.002, 4.5, 5),
            "key" => mix(
                &noise_burst(0.007, 8200.0, 2200.0, 102),
                &fm_tone(960.0, 620.0, 2.0, 2.4, 0.2, 0.032, 0.001, 7.5, 5),
                0.002,
                0.85,
            ),
            "mute" => mix(
                &noise_burst(0.06, 4800.0, 900.0, 7),
                &fm_tone(420.0, 120.0, 3.0, 3.0, 0.5, 0.09, 0.002, 4.5, 4),
                0.0,
                0.7,
            ),
            "shot" => concat_gaps(
                &[
                    noise_burst(0.014, 9500.0, 2000.0, 7),
                    fm_tone(920.0, 1440.0, 2.0, 3.0, 0.3, 0.065, 0.002, 4.5, 5),
                ],
                0.016,
            ),
            _ => reverb(&fm_tone(520.0, 95.0, 2.0, 3.5, 0.6, 0.44, 0.002, 4.2, 5), 0.24, 1.0),
        },
        "catppuccin-velvet" => {
            let base = 261.63;
            match event {
                "theme" => {
                    let s = shimmer_chord(base, &[1.0, 1.25, 1.5, 1.875, 2.25], 0.78, 0.045, 5.0, 0.6);
                    reverb(&lp1(&s, 2600.0), 0.30, 1.1)
                }
                "open" => reverb(&lp1(&shimmer_chord(base * 1.25, &[1.0, 1.5], 0.15, 0.018, 4.0, 0.3), 2400.0), 0.20, 1.0),
                "close" => reverb(&lp1(&shimmer_chord(base, &[1.5, 1.0], 0.15, 0.018, 4.0, 0.3), 2100.0), 0.18, 1.0),
                "workspace" => reverb(
                    &lp1(
                        &concat_gaps(
                            &[
                                modal(349.2, &[(1.0, 0.9, 18.0), (2.0, 0.2, 24.0)], 0.08, 0.006),
                                modal(440.0, &[(1.0, 0.85, 16.0)], 0.09, 0.006),
                            ],
                            0.018,
                        ),
                        2600.0,
                    ),
                    0.20,
                    1.0,
                ),
                "notify" => {
                    let s = mix(
                        &modal(523.25, &[(1.0, 0.8, 6.0), (2.0, 0.2, 10.0)], 0.45, 0.015),
                        &modal(659.25, &[(1.0, 0.7, 5.5)], 0.45, 0.015),
                        0.06,
                        0.85,
                    );
                    reverb(&lp1(&s, 2900.0), 0.28, 1.0)
                }
                "error" => lp1(
                    &concat_gaps(
                        &[wood_hit(185.0, 150.0, 0.09, 0.012, 2.98), wood_hit(155.0, 118.0, 0.12, 0.012, 2.98)],
                        0.03,
                    ),
                    1800.0,
                ),
                "volume" => lp1(&wood_hit(440.0, 415.0, 0.042, 0.008, 2.0), 2500.0),
                "key" => lp1(&wood_hit(360.0, 290.0, 0.038, 0.007, 1.8), 2100.0),
                "mute" => lp1(&noise_burst(0.09, 1400.0, 140.0, 7), 1400.0),
                "shot" => lp1(
                    &concat_gaps(
                        &[
                            noise_burst(0.012, 3200.0, 400.0, 7),
                            modal(587.3, &[(1.0, 0.8, 20.0)], 0.08, 0.004),
                        ],
                        0.02,
                    ),
                    2800.0,
                ),
                _ => reverb(&lp1(&shimmer_chord(base * 0.75, &[1.5, 1.0, 0.5], 0.52, 0.025, 4.0, 0.4), 1900.0), 0.30, 1.0),
            }
        }
        "japanese-minimalist" => match event {
            "theme" => {
                let bamboo = wood_hit(290.0, 145.0, 0.14, 0.014, 2.76);
                let bell = modal(587.3, &[(1.0, 0.9, 3.2), (2.756, 0.45, 5.0), (5.404, 0.22, 8.5)], 0.82, 0.003);
                let koto = karplus(440.0, 0.52, 0.45, 0.996, 11);
                reverb(&mix(&mix(&bamboo, &bell, 0.10, 0.95), &koto, 0.18, 0.55), 0.34, 1.25)
            }
            "open" => reverb(
                &mix(&wood_hit(340.0, 210.0, 0.09, 0.012, 2.98), &karplus(587.3, 0.14, 0.5, 0.994, 11), 0.02, 0.65),
                0.24,
                1.0,
            ),
            "close" => reverb(&wood_hit(240.0, 125.0, 0.10, 0.015, 2.76), 0.26, 1.0),
            "workspace" => reverb(
                &concat_gaps(&[karplus(587.3, 0.10, 0.45, 0.994, 1), karplus(784.0, 0.13, 0.50, 0.994, 2)], 0.025),
                0.26,
                1.0,
            ),
            "notify" => reverb(
                &modal(622.25, &[(1.0, 0.9, 3.0), (2.756, 0.42, 4.8), (5.404, 0.18, 8.0)], 0.78, 0.002),
                0.38,
                1.3,
            ),
            "error" => reverb(
                &concat_gaps(
                    &[wood_hit(165.0, 110.0, 0.10, 0.012, 2.98), wood_hit(130.0, 88.0, 0.12, 0.012, 2.98)],
                    0.045,
                ),
                0.22,
                1.0,
            ),
            "volume" => wood_hit(620.0, 480.0, 0.038, 0.006, 2.76),
            "key" => wood_hit(740.0, 520.0, 0.034, 0.005, 2.76),
            "mute" => reverb(
                &mix(&noise_burst(0.08, 2200.0, 350.0, 7), &wood_hit(190.0, 100.0, 0.08, 0.012, 2.98), 0.0, 0.55),
                0.22,
                1.0,
            ),
            "shot" => reverb(
                &concat_gaps(
                    &[
                        wood_hit(540.0, 320.0, 0.025, 0.012, 2.98),
                        modal(880.0, &[(1.0, 0.8, 14.0), (2.76, 0.3, 20.0)], 0.14, 0.002),
                    ],
                    0.018,
                ),
                0.24,
                1.0,
            ),
            _ => reverb(
                &mix(
                    &karplus(587.3, 0.45, 0.4, 0.995, 11),
                    &modal(293.66, &[(1.0, 0.9, 3.5), (2.756, 0.3, 6.0)], 0.65, 0.005),
                    0.08,
                    0.8,
                ),
                0.36,
                1.3,
            ),
        },
        "everforest-mist" => match event {
            "theme" => {
                let breath = scale(noise_burst(0.24, 1600.0, 260.0, 19), 0.32);
                let m1 = wood_hit(330.0, 329.0, 0.26, 0.004, 3.98);
                let m2 = wood_hit(392.0, 391.0, 0.28, 0.004, 3.98);
                let m3 = wood_hit(493.88, 492.0, 0.36, 0.004, 3.98);
                let mel = mix(&mix(&m1, &m2, 0.09, 0.9), &m3, 0.18, 0.95);
                reverb(&mix(&breath, &mel, 0.02, 1.0), 0.24, 1.1)
            }
            "open" => reverb(
                &mix(&noise_burst(0.05, 1900.0, 350.0, 7), &wood_hit(392.0, 392.0, 0.11, 0.004, 3.98), 0.01, 0.9),
                0.18,
                1.0,
            ),
            "close" => reverb(&wood_hit(330.0, 294.0, 0.11, 0.006, 3.98), 0.16, 1.0),
            "workspace" => reverb(
                &concat_gaps(
                    &[wood_hit(392.0, 390.0, 0.065, 0.004, 3.98), wood_hit(493.88, 492.0, 0.08, 0.004, 3.98)],
                    0.018,
                ),
                0.18,
                1.0,
            ),
            "notify" => reverb(
                &mix(&wood_hit(493.88, 492.0, 0.24, 0.004, 3.98), &wood_hit(659.25, 657.0, 0.34, 0.004, 3.98), 0.08, 0.85),
                0.26,
                1.0,
            ),
            "error" => concat_gaps(
                &[wood_hit(185.0, 150.0, 0.09, 0.012, 2.98), wood_hit(146.0, 118.0, 0.12, 0.012, 2.98)],
                0.035,
            ),
            "volume" => wood_hit(523.25, 520.0, 0.04, 0.004, 3.98),
            "key" => wood_hit(440.0, 434.0, 0.040, 0.004, 3.98),
            "mute" => noise_burst(0.11, 1800.0, 240.0, 21),
            "shot" => concat_gaps(
                &[noise_burst(0.014, 2800.0, 450.0, 7), wood_hit(587.3, 585.0, 0.075, 0.004, 3.98)],
                0.018,
            ),
            _ => reverb(
                &mix(&wood_hit(392.0, 390.0, 0.25, 0.012, 2.98), &wood_hit(293.66, 292.0, 0.38, 0.012, 2.98), 0.10, 0.9),
                0.28,
                1.0,
            ),
        },
        "crimson-eclipse" => match event {
            "theme" => {
                let sub = fm_tone(92.0, 46.0, 1.0, 0.8, 0.0, 0.36, 0.002, 5.2, 0);
                let ping = modal(1318.5, &[(1.0, 0.85, 5.5), (2.0, 0.3, 11.0)], 0.56, 0.002);
                reverb(&mix(&sub, &ping, 0.05, 0.78), 0.28, 1.15)
            }
            "open" => reverb(
                &mix(
                    &fm_tone(120.0, 65.0, 1.0, 0.4, 0.0, 0.09, 0.002, 4.5, 0),
                    &modal(1174.0, &[(1.0, 0.75, 18.0)], 0.11, 0.001),
                    0.01,
                    0.75,
                ),
                0.18,
                1.0,
            ),
            "close" => reverb(&fm_tone(480.0, 62.0, 1.5, 0.9, 0.0, 0.13, 0.001, 6.5, 0), 0.18, 1.0),
            "workspace" => concat_gaps(
                &[
                    modal(987.8, &[(1.0, 0.8, 28.0)], 0.05, 0.002),
                    modal(1318.5, &[(1.0, 0.8, 22.0)], 0.07, 0.002),
                ],
                0.02,
            ),
            "notify" => {
                let p1 = modal(1480.0, &[(1.0, 0.9, 6.0)], 0.32, 0.001);
                let p2 = scale(p1.clone(), 0.42);
                reverb(&mix(&p1, &p2, 0.17, 1.0), 0.26, 1.0)
            }
            "error" => concat_gaps(
                &[
                    fm_tone(110.0, 72.0, 1.41, 2.2, 0.5, 0.11, 0.002, 4.5, 0),
                    fm_tone(92.0, 55.0, 1.41, 2.5, 0.8, 0.14, 0.002, 4.5, 0),
                ],
                0.03,
            ),
            "volume" => modal(1180.0, &[(1.0, 0.85, 58.0)], 0.038, 0.001),
            "key" => mix(
                &fm_tone(150.0, 72.0, 1.0, 0.5, 0.0, 0.044, 0.001, 7.5, 0),
                &modal(1480.0, &[(1.0, 0.55, 82.0)], 0.032, 0.001),
                0.0,
                0.7,
            ),
            "mute" => mix(
                &noise_burst(0.07, 1600.0, 120.0, 7),
                &fm_tone(160.0, 48.0, 1.0, 0.5, 0.0, 0.11, 0.002, 4.5, 0),
                0.0,
                0.8,
            ),
            "shot" => reverb(
                &concat_gaps(
                    &[
                        noise_burst(0.014, 5200.0, 700.0, 7),
                        modal(1568.0, &[(1.0, 0.8, 24.0)], 0.09, 0.002),
                    ],
                    0.018,
                ),
                0.20,
                1.0,
            ),
            _ => reverb(
                &mix(
                    &fm_tone(140.0, 42.0, 1.0, 0.8, 0.0, 0.48, 0.002, 4.5, 0),
                    &modal(987.8, &[(1.0, 0.55, 6.0)], 0.44, 0.002),
                    0.04,
                    0.7,
                ),
                0.30,
                1.2,
            ),
        },
        "aurora-soundstage" => {
            let base = 293.66;
            match event {
                "theme" => {
                    let s = shimmer_chord(base, &[1.0, 1.5, 2.0, 2.5, 3.0], 0.85, 0.045, 7.5, 0.0);
                    let m = modal(1174.66, &[(1.0, 0.45, 3.0), (1.5, 0.3, 4.0)], 0.65, 0.03);
                    reverb(&mix(&s, &m, 0.12, 0.7), 0.40, 1.4)
                }
                "open" => reverb(&shimmer_chord(base * 1.5, &[1.0, 1.5, 2.0], 0.18, 0.015, 7.0, 0.0), 0.28, 1.1),
                "close" => reverb(&shimmer_chord(base, &[2.0, 1.5, 1.0], 0.18, 0.015, 6.5, 0.0), 0.26, 1.1),
                "workspace" => reverb(
                    &concat_gaps(
                        &[
                            modal(587.3, &[(1.0, 0.7, 14.0), (2.0, 0.3, 18.0)], 0.09, 0.008),
                            modal(880.0, &[(1.0, 0.7, 12.0), (2.0, 0.35, 16.0)], 0.11, 0.008),
                        ],
                        0.02,
                    ),
                    0.28,
                    1.0,
                ),
                "notify" => reverb(&shimmer_chord(base * 2.0, &[1.0, 1.25, 1.5], 0.58, 0.022, 8.0, 0.0), 0.38, 1.3),
                "error" => reverb(
                    &concat_gaps(
                        &[
                            fm_tone(246.9, 220.0, 1.5, 0.6, 0.1, 0.11, 0.002, 4.5, 0),
                            fm_tone(220.0, 164.8, 1.5, 0.6, 0.1, 0.15, 0.002, 4.5, 0),
                        ],
                        0.025,
                    ),
                    0.24,
                    1.0,
                ),
                "volume" => reverb(&modal(880.0, &[(1.0, 0.8, 45.0), (1.5, 0.35, 55.0)], 0.048, 0.002), 0.18, 1.0),
                "key" => reverb(&modal(1046.5, &[(1.0, 0.85, 58.0), (1.5, 0.40, 72.0)], 0.044, 0.002), 0.14, 0.8),
                "mute" => reverb(
                    &mix(&noise_burst(0.09, 3200.0, 450.0, 7), &shimmer_chord(base, &[1.0], 0.11, 0.01, 5.0, 0.0), 0.0, 0.5),
                    0.28,
                    1.0,
                ),
                "shot" => reverb(
                    &concat_gaps(
                        &[
                            noise_burst(0.014, 7200.0, 1400.0, 7),
                            shimmer_chord(base * 2.0, &[1.0, 1.5], 0.11, 0.004, 6.0, 0.0),
                        ],
                        0.016,
                    ),
                    0.28,
                    1.0,
                ),
                _ => reverb(&shimmer_chord(base * 0.75, &[2.0, 1.5, 1.0, 0.5], 0.62, 0.03, 7.5, 0.0), 0.42, 1.4),
            }
        }
        "tokyo-sakura" => match event {
            "theme" => {
                let notes = [659.25, 739.99, 783.99, 987.77, 1046.50];
                let mut out = karplus(notes[0], 0.34, 0.68, 0.995, 30);
                for (i, &f) in notes.iter().enumerate().skip(1) {
                    let p = karplus(f, 0.34, 0.68, 0.995, 30 + i as u64);
                    out = mix(&out, &p, (i as f64) * 0.055, 0.92);
                }
                reverb(&out, 0.22, 0.95)
            }
            "open" => reverb(&mix(&karplus(659.25, 0.13, 0.68, 0.994, 35), &karplus(987.77, 0.15, 0.72, 0.994, 36), 0.032, 0.9), 0.18, 1.0),
            "close" => reverb(&mix(&karplus(987.77, 0.12, 0.55, 0.993, 37), &karplus(659.25, 0.14, 0.48, 0.993, 38), 0.032, 0.9), 0.16, 1.0),
            "workspace" => reverb(&concat_gaps(&[karplus(783.99, 0.08, 0.65, 0.992, 39), karplus(1046.5, 0.10, 0.72, 0.992, 40)], 0.016), 0.16, 1.0),
            "notify" => reverb(&mix(&karplus(987.77, 0.35, 0.7, 0.995, 41), &karplus(1318.5, 0.42, 0.75, 0.995, 42), 0.075, 0.95), 0.24, 1.0),
            "error" => concat_gaps(&[karplus(329.6, 0.09, 0.35, 0.990, 43), karplus(261.6, 0.12, 0.30, 0.990, 44)], 0.03),
            "volume" => karplus(1046.5, 0.044, 0.65, 0.988, 45),
            "key" => karplus(1174.66, 0.046, 0.72, 0.982, 108),
            "mute" => mix(&noise_burst(0.06, 4200.0, 900.0, 7), &karplus(523.25, 0.08, 0.35, 0.985, 46), 0.0, 0.45),
            "shot" => reverb(&concat_gaps(&[noise_burst(0.012, 6500.0, 1400.0, 7), karplus(1318.5, 0.14, 0.75, 0.993, 47)], 0.015), 0.18, 1.0),
            _ => reverb(
                &mix(
                    &mix(&karplus(1046.5, 0.32, 0.65, 0.995, 48), &karplus(783.99, 0.35, 0.55, 0.995, 49), 0.08, 0.9),
                    &karplus(659.25, 0.44, 0.45, 0.995, 50),
                    0.16,
                    0.85,
                ),
                0.24,
                1.0,
            ),
        },
        "glassmorphism-frost" => {
            let partials = [(1.0, 0.9, 6.5), (2.51, 0.55, 11.0), (3.87, 0.28, 16.0)];
            match event {
                "theme" => {
                    let c1 = modal(987.77, &partials, 0.45, 0.001);
                    let c2 = modal(1480.0, &partials, 0.50, 0.001);
                    let c3 = modal(1975.5, &partials, 0.58, 0.001);
                    reverb(&hp1(&mix(&mix(&c1, &c2, 0.06, 0.85), &c3, 0.13, 0.80), 420.0), 0.28, 1.1)
                }
                "open" => reverb(&hp1(&modal(1480.0, &[(1.0, 0.85, 18.0), (2.51, 0.4, 28.0)], 0.11, 0.001), 650.0), 0.16, 1.0),
                "close" => reverb(&hp1(&modal(1174.7, &[(1.0, 0.85, 22.0), (2.51, 0.35, 32.0)], 0.10, 0.001), 650.0), 0.14, 1.0),
                "workspace" => concat_gaps(
                    &[
                        modal(1318.5, &[(1.0, 0.9, 36.0), (2.51, 0.35, 50.0)], 0.05, 0.002),
                        modal(1760.0, &[(1.0, 0.9, 32.0), (2.51, 0.35, 45.0)], 0.06, 0.002),
                    ],
                    0.016,
                ),
                "notify" => reverb(&hp1(&mix(&modal(1760.0, &partials, 0.42, 0.001), &modal(2349.3, &partials, 0.48, 0.001), 0.055, 0.78), 550.0), 0.30, 1.0),
                "error" => concat_gaps(
                    &[
                        modal(523.25, &[(1.0, 0.8, 22.0), (2.11, 0.45, 28.0)], 0.08, 0.002),
                        modal(415.3, &[(1.0, 0.8, 22.0), (2.11, 0.45, 28.0)], 0.10, 0.002),
                    ],
                    0.025,
                ),
                "volume" => hp1(&modal(2093.0, &[(1.0, 0.9, 68.0), (2.51, 0.3, 85.0)], 0.036, 0.001), 800.0),
                "key" => hp1(&modal(2489.0, &[(1.0, 0.9, 85.0), (2.51, 0.35, 110.0)], 0.030, 0.001), 950.0),
                "mute" => hp1(&noise_burst(0.065, 8500.0, 1800.0, 55), 1400.0),
                "shot" => reverb(
                    &concat_gaps(
                        &[
                            noise_burst(0.010, 12000.0, 3200.0, 7),
                            modal(2217.5, &[(1.0, 0.9, 28.0), (2.51, 0.4, 40.0)], 0.08, 0.002),
                        ],
                        0.015,
                    ),
                    0.22,
                    1.0,
                ),
                _ => reverb(&hp1(&mix(&modal(1975.5, &partials, 0.36, 0.001), &modal(987.77, &partials, 0.50, 0.001), 0.09, 0.9), 480.0), 0.30, 1.0),
            }
        }
        "rog-cyber-hud" => match event {
            "theme" => {
                let relay = concat_gaps(&[noise_burst(0.012, 6500.0, 1200.0, 7), noise_burst(0.012, 7200.0, 1500.0, 7)], 0.022);
                let servo = fm_tone(160.0, 540.0, 2.0, 3.2, 0.4, 0.24, 0.001, 5.0, 0);
                let drop = fm_tone(480.0, 196.0, 1.5, 2.4, 0.2, 0.22, 0.002, 5.5, 0);
                mix(&relay, &mix(&servo, &drop, 0.14, 0.85), 0.04, 1.0)
            }
            "open" => mix(&noise_burst(0.010, 6500.0, 1500.0, 7), &fm_tone(280.0, 720.0, 2.0, 2.4, 0.2, 0.08, 0.001, 7.0, 0), 0.008, 0.9),
            "close" => mix(&noise_burst(0.010, 5200.0, 1000.0, 7), &fm_tone(620.0, 220.0, 2.0, 2.4, 0.2, 0.08, 0.001, 7.5, 0), 0.008, 0.9),
            "workspace" => concat_gaps(&[noise_burst(0.010, 6800.0, 1400.0, 7), fm_tone(540.0, 620.0, 1.5, 1.6, 0.2, 0.042, 0.002, 4.5, 0)], 0.012),
            "notify" => concat_gaps(
                &[
                    fm_tone(780.0, 780.0, 2.0, 1.8, 0.2, 0.065, 0.002, 4.5, 0),
                    fm_tone(1046.0, 1046.0, 2.0, 1.4, 0.1, 0.11, 0.002, 4.5, 0),
                ],
                0.02,
            ),
            "error" => concat_gaps(
                &[
                    fm_tone(160.0, 130.0, 1.41, 4.2, 1.5, 0.075, 0.002, 4.5, 0),
                    fm_tone(140.0, 95.0, 1.41, 4.5, 2.0, 0.095, 0.002, 4.5, 0),
                ],
                0.022,
            ),
            "volume" => mix(&noise_burst(0.009, 7500.0, 1800.0, 7), &fm_tone(640.0, 680.0, 1.5, 1.2, 0.1, 0.026, 0.002, 4.5, 0), 0.004, 0.7),
            "key" => mix(
                &noise_burst(0.008, 9200.0, 2400.0, 110),
                &fm_tone(720.0, 480.0, 1.5, 1.8, 0.1, 0.026, 0.001, 8.5, 0),
                0.002,
                0.75,
            ),
            "mute" => concat_gaps(&[noise_burst(0.012, 4000.0, 500.0, 7), fm_tone(240.0, 90.0, 2.0, 2.5, 0.5, 0.07, 0.002, 4.5, 0)], 0.012),
            "shot" => concat_gaps(&[noise_burst(0.014, 9000.0, 1800.0, 7), fm_tone(1240.0, 1480.0, 1.5, 1.8, 0.2, 0.055, 0.002, 4.5, 0)], 0.014),
            _ => mix(&noise_burst(0.012, 6000.0, 1000.0, 7), &fm_tone(520.0, 88.0, 2.0, 3.0, 0.4, 0.36, 0.002, 4.5, 0), 0.02, 0.95),
        },
        "swiss-editorial" => match event {
            "theme" => {
                let t1 = modal(1200.0, &[(1.0, 0.9, 65.0), (2.0, 0.45, 95.0)], 0.032, 0.001);
                let t2 = modal(1800.0, &[(1.0, 0.9, 65.0), (2.0, 0.45, 95.0)], 0.032, 0.001);
                let t3 = modal(900.0, &[(1.0, 0.85, 22.0), (1.5, 0.35, 32.0)], 0.14, 0.001);
                concat_gaps(&[t1, t2, t3], 0.055)
            }
            "open" => concat_gaps(&[noise_burst(0.008, 7000.0, 2200.0, 7), modal(1100.0, &[(1.0, 0.9, 45.0)], 0.045, 0.001)], 0.01),
            "close" => concat_gaps(&[noise_burst(0.008, 5200.0, 1500.0, 7), modal(780.0, &[(1.0, 0.9, 48.0)], 0.045, 0.001)], 0.01),
            "workspace" => concat_gaps(&[modal(1320.0, &[(1.0, 0.9, 75.0)], 0.024, 0.001), modal(1760.0, &[(1.0, 0.9, 70.0)], 0.026, 0.001)], 0.022),
            "notify" => concat_gaps(&[modal(1046.5, &[(1.0, 0.9, 30.0)], 0.07, 0.002), modal(1568.0, &[(1.0, 0.9, 22.0)], 0.11, 0.002)], 0.035),
            "error" => concat_gaps(&[wood_hit(240.0, 210.0, 0.05, 0.012, 2.98), wood_hit(185.0, 155.0, 0.07, 0.012, 2.98)], 0.03),
            "volume" => modal(1480.0, &[(1.0, 0.95, 110.0), (2.4, 0.3, 140.0)], 0.020, 0.001),
            "key" => concat_gaps(
                &[
                    noise_burst(0.005, 8800.0, 2800.0, 111),
                    modal(1680.0, &[(1.0, 0.9, 130.0)], 0.018, 0.001),
                ],
                0.004,
            ),
            "mute" => noise_burst(0.045, 3800.0, 900.0, 7),
            "shot" => concat_gaps(
                &[
                    noise_burst(0.010, 9000.0, 2400.0, 7),
                    modal(1600.0, &[(1.0, 0.85, 85.0)], 0.022, 0.002),
                    noise_burst(0.009, 6500.0, 1800.0, 7),
                ],
                0.018,
            ),
            _ => concat_gaps(
                &[
                    modal(1200.0, &[(1.0, 0.9, 65.0)], 0.028, 0.002),
                    modal(880.0, &[(1.0, 0.9, 45.0)], 0.05, 0.002),
                    modal(440.0, &[(1.0, 0.85, 14.0)], 0.18, 0.002),
                ],
                0.035,
            ),
        },
        "retro-terminal" => match event {
            "theme" => pulse_arp(&[261.63, 329.63, 392.00, 523.25, 659.25], 0.068, 0.25, true),
            "open" => pulse_arp(&[440.0, 659.25, 880.0], 0.032, 0.25, false),
            "close" => pulse_arp(&[880.0, 587.3, 392.0], 0.032, 0.25, false),
            "workspace" => pulse_arp(&[523.25, 783.99], 0.038, 0.18, false),
            "notify" => pulse_arp(&[659.25, 880.0, 1318.5, 880.0], 0.052, 0.25, true),
            "error" => pulse_arp(&[220.0, 155.56, 110.0], 0.065, 0.50, true),
            "volume" => pulse_arp(&[987.77], 0.032, 0.20, false),
            "key" => mix(
                &noise_burst(0.007, 5400.0, 1100.0, 112),
                &pulse_arp(&[880.0], 0.024, 0.22, false),
                0.001,
                0.85,
            ),
            "mute" => pulse_arp(&[330.0, 220.0, 130.8], 0.026, 0.50, false),
            "shot" => concat_gaps(&[noise_burst(0.015, 4800.0, 800.0, 7), pulse_arp(&[1046.5, 1568.0], 0.028, 0.25, false)], 0.01),
            _ => pulse_arp(&[659.25, 523.25, 392.0, 261.63, 196.0], 0.065, 0.25, true),
        },
        "archipelago-float" => {
            let hp = [(1.0, 0.95, 3.8), (2.0, 0.55, 6.2), (3.0, 0.25, 10.5)];
            match event {
                "theme" => {
                    let n1 = modal(392.0, &hp, 0.52, 0.004);
                    let n2 = modal(493.88, &hp, 0.52, 0.004);
                    let n3 = modal(587.33, &hp, 0.62, 0.004);
                    let drop = fm_tone(420.0, 960.0, 1.0, 0.0, 0.0, 0.045, 0.002, 5.0, 0);
                    reverb(&mix(&mix(&mix(&n1, &n2, 0.11, 0.9), &n3, 0.22, 0.9), &drop, 0.30, 0.55), 0.32, 1.2)
                }
                "open" => reverb(&fm_tone(380.0, 860.0, 1.0, 0.0, 0.0, 0.065, 0.002, 6.0, 0), 0.26, 1.0),
                "close" => reverb(&fm_tone(780.0, 340.0, 1.0, 0.0, 0.0, 0.075, 0.002, 6.5, 0), 0.24, 1.0),
                "workspace" => reverb(&concat_gaps(&[modal(493.88, &hp, 0.09, 0.003), modal(659.25, &hp, 0.11, 0.003)], 0.018), 0.24, 1.0),
                "notify" => reverb(&mix(&modal(587.33, &hp, 0.45, 0.003), &modal(783.99, &hp, 0.50, 0.003), 0.10, 0.85), 0.32, 1.0),
                "error" => reverb(&concat_gaps(&[modal(246.94, &hp, 0.10, 0.002), modal(220.0, &hp, 0.13, 0.002)], 0.03), 0.20, 1.0),
                "volume" => reverb(&fm_tone(520.0, 840.0, 1.0, 0.0, 0.0, 0.038, 0.002, 7.0, 0), 0.18, 1.0),
                "key" => reverb(&fm_tone(460.0, 920.0, 1.0, 0.0, 0.0, 0.036, 0.001, 8.0, 0), 0.14, 0.8),
                "mute" => reverb(&mix(&noise_burst(0.08, 1800.0, 220.0, 7), &fm_tone(420.0, 190.0, 1.0, 0.0, 0.0, 0.09, 0.002, 4.5, 0), 0.0, 0.6), 0.22, 1.0),
                "shot" => reverb(&concat_gaps(&[noise_burst(0.012, 4200.0, 700.0, 7), modal(880.0, &hp, 0.14, 0.002)], 0.018), 0.24, 1.0),
                _ => reverb(&mix(&modal(587.33, &hp, 0.38, 0.004), &modal(392.0, &hp, 0.54, 0.004), 0.12, 0.9), 0.34, 1.2),
            }
        }
        "macos-dock" => match event {
            "theme" => {
                let c1 = modal(523.25, &[(1.0, 0.9, 10.0), (2.0, 0.35, 16.0)], 0.22, 0.003);
                let c2 = modal(659.25, &[(1.0, 0.9, 9.0), (2.0, 0.35, 15.0)], 0.25, 0.003);
                let c3 = modal(783.99, &[(1.0, 0.95, 7.5), (2.0, 0.4, 14.0)], 0.38, 0.003);
                reverb(&mix(&mix(&c1, &c2, 0.075, 0.9), &c3, 0.15, 0.95), 0.16, 0.85)
            }
            "open" => reverb(&wood_hit(440.0, 660.0, 0.068, 0.010, 2.0), 0.12, 1.0),
            "close" => reverb(&wood_hit(620.0, 392.0, 0.068, 0.010, 2.0), 0.10, 1.0),
            "workspace" => concat_gaps(&[modal(659.25, &[(1.0, 0.85, 32.0)], 0.045, 0.002), modal(880.0, &[(1.0, 0.85, 28.0)], 0.055, 0.002)], 0.015),
            "notify" => reverb(
                &mix(
                    &modal(783.99, &[(1.0, 0.9, 10.0), (2.0, 0.35, 16.0)], 0.22, 0.002),
                    &modal(1046.5, &[(1.0, 0.9, 8.0), (2.0, 0.35, 14.0)], 0.28, 0.002),
                    0.085,
                    0.9,
                ),
                0.18,
                1.0,
            ),
            "error" => concat_gaps(&[wood_hit(240.0, 196.0, 0.07, 0.012, 2.98), wood_hit(196.0, 155.0, 0.09, 0.012, 2.98)], 0.025),
            "volume" => wood_hit(580.0, 620.0, 0.034, 0.006, 2.0),
            "key" => wood_hit(640.0, 560.0, 0.028, 0.004, 1.9),
            "mute" => lp1(&noise_burst(0.055, 2600.0, 400.0, 7), 2600.0),
            "shot" => concat_gaps(&[noise_burst(0.012, 8500.0, 1800.0, 7), modal(1046.5, &[(1.0, 0.8, 35.0)], 0.045, 0.002)], 0.014),
            _ => reverb(&mix(&modal(783.99, &[(1.0, 0.85, 12.0)], 0.18, 0.002), &modal(523.25, &[(1.0, 0.9, 8.0)], 0.30, 0.002), 0.09, 0.9), 0.16, 1.0),
        },
        "stealth-dark" => match event {
            "theme" => {
                let s = lp1(
                    &mix(
                        &fm_tone(110.0, 58.0, 1.0, 0.4, 0.0, 0.34, 0.004, 6.0, 0),
                        &fm_tone(164.8, 82.4, 1.0, 0.3, 0.0, 0.44, 0.006, 5.0, 0),
                        0.09,
                        0.8,
                    ),
                    950.0,
                );
                reverb(&s, 0.18, 0.9)
            }
            "open" => lp1(&wood_hit(180.0, 115.0, 0.065, 0.008, 1.5), 900.0),
            "close" => lp1(&wood_hit(130.0, 75.0, 0.070, 0.009, 1.5), 800.0),
            "workspace" => lp1(&concat_gaps(&[wood_hit(196.0, 147.0, 0.045, 0.012, 2.98), wood_hit(246.0, 185.0, 0.055, 0.012, 2.98)], 0.018), 950.0),
            "notify" => reverb(
                &lp1(&concat_gaps(&[modal(293.66, &[(1.0, 0.9, 14.0)], 0.10, 0.002), modal(440.0, &[(1.0, 0.75, 10.0)], 0.18, 0.002)], 0.03), 1100.0),
                0.18,
                1.0,
            ),
            "error" => lp1(&concat_gaps(&[wood_hit(98.0, 65.0, 0.085, 0.012, 2.98), wood_hit(82.0, 52.0, 0.11, 0.012, 2.98)], 0.03), 750.0),
            "volume" => lp1(&wood_hit(220.0, 165.0, 0.032, 0.005, 1.2), 850.0),
            "key" => lp1(&wood_hit(175.0, 118.0, 0.032, 0.006, 1.15), 780.0),
            "mute" => lp1(&noise_burst(0.06, 950.0, 90.0, 7), 950.0),
            "shot" => lp1(&concat_gaps(&[noise_burst(0.012, 1600.0, 220.0, 7), wood_hit(260.0, 140.0, 0.05, 0.012, 2.98)], 0.015), 1400.0),
            _ => reverb(&lp1(&fm_tone(180.0, 55.0, 1.0, 0.4, 0.0, 0.40, 0.004, 5.0, 0), 850.0), 0.22, 1.0),
        },
        "portal-c137" => match event {
            "theme" => {
                let chirp = fm_tone(290.0, 1520.0, 2.41, 3.2, 0.35, 0.14, 0.002, 4.2, 0);
                let vortex = shimmer_chord(369.99, &[1.0, 1.414, 1.5, 2.0], 0.44, 0.025, 11.0, 0.45);
                let drop = fm_tone(1240.0, 440.0, 1.62, 1.8, 0.2, 0.12, 0.003, 5.5, 0);
                reverb(&mix(&mix(&chirp, &vortex, 0.05, 0.78), &drop, 0.24, 0.55), 0.28, 1.15)
            }
            "open" => reverb(&fm_tone(260.0, 1180.0, 2.41, 2.6, 0.25, 0.082, 0.002, 5.2, 0), 0.20, 1.0),
            "close" => reverb(&fm_tone(1040.0, 185.0, 2.41, 1.9, 0.15, 0.092, 0.002, 5.6, 0), 0.18, 1.0),
            "workspace" => {
                let s1 = fm_tone(480.0, 920.0, 2.14, 1.8, 0.2, 0.044, 0.0015, 6.0, 0);
                let s2 = fm_tone(720.0, 1360.0, 2.14, 1.6, 0.2, 0.052, 0.0015, 5.8, 0);
                reverb(&concat_gaps(&[s1, s2], 0.014), 0.18, 1.0)
            }
            "notify" => {
                let b1 = fm_tone(740.0, 1108.7, 1.62, 1.5, 0.2, 0.085, 0.002, 5.0, 0);
                let b2 = fm_tone(1108.7, 1480.0, 1.62, 1.3, 0.15, 0.13, 0.002, 4.5, 0);
                reverb(&concat_gaps(&[b1, b2], 0.022), 0.24, 1.0)
            }
            "error" => {
                let e1 = fm_tone(310.0, 155.0, 2.76, 3.8, 1.2, 0.085, 0.001, 4.5, 0);
                let e2 = fm_tone(220.0, 108.0, 2.76, 4.2, 1.4, 0.115, 0.001, 4.2, 0);
                concat_gaps(&[e1, e2], 0.025)
            }
            "volume" => fm_tone(640.0, 1080.0, 2.14, 1.4, 0.1, 0.032, 0.001, 7.5, 0),
            "key" => fm_tone(540.0, 1380.0, 2.41, 2.0, 0.15, 0.032, 0.001, 8.0, 0),
            "mute" => reverb(&mix(&noise_burst(0.06, 2800.0, 320.0, 137), &fm_tone(520.0, 160.0, 2.41, 2.2, 0.3, 0.075, 0.002, 4.5, 0), 0.0, 0.75), 0.16, 1.0),
            "shot" => reverb(&concat_gaps(&[noise_burst(0.012, 6800.0, 1200.0, 137), fm_tone(620.0, 1680.0, 2.14, 2.0, 0.2, 0.065, 0.002, 4.5, 0)], 0.012), 0.20, 1.0),
            _ => reverb(
                &mix(
                    &fm_tone(960.0, 240.0, 2.41, 2.4, 0.2, 0.22, 0.003, 4.8, 0),
                    &shimmer_chord(246.94, &[1.0, 1.5], 0.34, 0.02, 8.0, 0.3),
                    0.05,
                    0.7,
                ),
                0.26,
                1.0,
            ),
        },
        "baphomet-sigil" => {
            let bell_p = [(1.0, 0.95, 2.6), (std::f64::consts::SQRT_2, 0.44, 3.8), (2.0, 0.60, 4.8), (2.98, 0.26, 7.5)];
            match event {
                "theme" => {
                    let b_low = modal(146.83, &bell_p, 0.62, 0.004);
                    let b_tri = modal(207.65, &bell_p, 0.56, 0.006);
                    let drone = shimmer_chord(73.42, &[1.0, 1.5, 2.0], 0.66, 0.05, 8.0, 0.35);
                    reverb(&mix(&mix(&drone, &b_low, 0.02, 0.85), &b_tri, 0.14, 0.72), 0.38, 1.45)
                }
                "open" => reverb(&mix(&modal(220.0, &bell_p, 0.14, 0.002), &fm_tone(110.0, 220.0, 1.414, 1.4, 0.2, 0.10, 0.002, 4.5, 0), 0.0, 0.6), 0.28, 1.2),
                "close" => reverb(&mix(&modal(155.56, &bell_p, 0.16, 0.002), &fm_tone(220.0, 98.0, 1.414, 1.5, 0.2, 0.11, 0.002, 4.5, 0), 0.0, 0.65), 0.28, 1.2),
                "workspace" => reverb(&concat_gaps(&[modal(196.0, &bell_p, 0.06, 0.002), modal(277.18, &bell_p, 0.08, 0.002)], 0.016), 0.24, 1.0),
                "notify" => reverb(&mix(&modal(293.66, &bell_p, 0.28, 0.003), &modal(415.30, &bell_p, 0.34, 0.003), 0.11, 0.82), 0.34, 1.3),
                "error" => reverb(
                    &concat_gaps(
                        &[
                            fm_tone(130.8, 92.5, 1.414, 2.8, 0.9, 0.10, 0.002, 4.5, 0),
                            fm_tone(98.0, 65.4, 1.414, 3.2, 1.0, 0.14, 0.002, 4.5, 0),
                        ],
                        0.028,
                    ),
                    0.22,
                    1.0,
                ),
                "volume" => reverb(&modal(329.63, &[(1.0, 0.9, 28.0), (std::f64::consts::SQRT_2, 0.38, 36.0)], 0.042, 0.0015), 0.16, 1.0),
                "key" => reverb(&modal(277.18, &[(1.0, 0.9, 44.0), (std::f64::consts::SQRT_2, 0.42, 56.0)], 0.044, 0.001), 0.14, 0.9),
                "mute" => reverb(
                    &lp1(&mix(&noise_burst(0.07, 1400.0, 120.0, 18), &fm_tone(164.8, 73.4, 1.414, 1.6, 0.2, 0.09, 0.002, 4.5, 0), 0.0, 0.75), 1400.0),
                    0.24,
                    1.0,
                ),
                "shot" => reverb(&concat_gaps(&[noise_burst(0.014, 3400.0, 420.0, 18), modal(440.0, &bell_p, 0.13, 0.002)], 0.014), 0.26, 1.0),
                _ => reverb(&mix(&modal(207.65, &bell_p, 0.34, 0.004), &modal(146.83, &bell_p, 0.52, 0.004), 0.12, 0.92), 0.36, 1.4),
            }
        }
        "chronos-astrolabe" => {
            let brass_p = [(1.0, 0.95, 5.2), (2.0, 0.55, 8.0), (2.76, 0.35, 13.0), (4.05, 0.18, 22.0)];
            match event {
                "theme" => {
                    let t1 = wood_hit(2400.0, 1800.0, 0.022, 0.002, 1.8);
                    let t2 = wood_hit(2900.0, 2100.0, 0.022, 0.002, 1.8);
                    let chime = mix(&modal(523.25, &brass_p, 0.44, 0.002), &modal(783.99, &brass_p, 0.48, 0.002), 0.09, 0.85);
                    reverb(&mix(&concat_gaps(&[t1, t2], 0.065), &chime, 0.12, 0.92), 0.24, 1.05)
                }
                "open" => reverb(&mix(&wood_hit(2600.0, 1900.0, 0.018, 0.012, 2.98), &modal(659.25, &brass_p, 0.11, 0.001), 0.012, 0.85), 0.16, 1.0),
                "close" => reverb(&mix(&wood_hit(1900.0, 1400.0, 0.018, 0.012, 2.98), &modal(493.88, &brass_p, 0.11, 0.001), 0.012, 0.85), 0.15, 1.0),
                "workspace" => concat_gaps(&[wood_hit(2400.0, 1800.0, 0.016, 0.012, 2.98), modal(880.0, &brass_p, 0.055, 0.001)], 0.018),
                "notify" => reverb(&mix(&modal(783.99, &brass_p, 0.22, 0.002), &modal(1046.5, &brass_p, 0.28, 0.002), 0.085, 0.85), 0.22, 1.0),
                "error" => concat_gaps(&[modal(261.6, &brass_p, 0.08, 0.002), modal(207.6, &brass_p, 0.11, 0.002)], 0.026),
                "volume" => wood_hit(3100.0, 2300.0, 0.016, 0.002, 1.5),
                "key" => mix(
                    &wood_hit(3400.0, 2400.0, 0.015, 0.002, 1.6),
                    &modal(1174.66, &[(1.0, 0.55, 88.0)], 0.026, 0.001),
                    0.002,
                    0.65,
                ),
                "mute" => lp1(&mix(&noise_burst(0.04, 3400.0, 700.0, 19), &wood_hit(1200.0, 750.0, 0.03, 0.012, 2.98), 0.0, 0.7), 3200.0),
                "shot" => concat_gaps(&[wood_hit(3400.0, 2600.0, 0.012, 0.012, 2.98), modal(1318.5, &brass_p, 0.075, 0.002)], 0.014),
                _ => reverb(&mix(&modal(783.99, &brass_p, 0.24, 0.002), &modal(523.25, &brass_p, 0.38, 0.002), 0.10, 0.90), 0.26, 1.0),
            }
        }
        "radar-sonar" => {
            let ping_p = [(1.0, 1.0, 3.8), (1.004, 0.42, 4.2), (2.0, 0.22, 9.5)];
            match event {
                "theme" => {
                    let p1 = modal(1174.66, &ping_p, 0.42, 0.003);
                    let p2 = modal(1760.0, &ping_p, 0.38, 0.004);
                    let sub = fm_tone(180.0, 110.0, 1.0, 0.3, 0.0, 0.35, 0.01, 5.0, 0);
                    reverb(&mix(&mix(&sub, &p1, 0.03, 0.95), &p2, 0.16, 0.65), 0.44, 1.45)
                }
                "open" => reverb(&modal(1318.5, &ping_p, 0.14, 0.002), 0.34, 1.2),
                "close" => reverb(&modal(880.0, &ping_p, 0.14, 0.002), 0.32, 1.1),
                "workspace" => reverb(&concat_gaps(&[modal(1046.5, &ping_p, 0.055, 0.002), modal(1480.0, &ping_p, 0.075, 0.002)], 0.018), 0.28, 1.0),
                "notify" => reverb(&concat_gaps(&[modal(1396.9, &ping_p, 0.11, 0.002), modal(1396.9, &ping_p, 0.18, 0.002)], 0.075), 0.40, 1.35),
                "error" => reverb(
                    &concat_gaps(
                        &[
                            fm_tone(340.0, 210.0, 1.5, 2.2, 0.4, 0.085, 0.002, 4.5, 0),
                            fm_tone(240.0, 150.0, 1.5, 2.4, 0.5, 0.11, 0.002, 4.5, 0),
                        ],
                        0.03,
                    ),
                    0.24,
                    1.0,
                ),
                "volume" => reverb(&modal(1568.0, &[(1.0, 0.95, 24.0)], 0.038, 0.001), 0.18, 1.0),
                "key" => reverb(&modal(1760.0, &[(1.0, 0.95, 52.0), (1.004, 0.35, 58.0)], 0.036, 0.001), 0.16, 0.9),
                "mute" => lp1(&noise_burst(0.065, 2200.0, 180.0, 20), 1900.0),
                "shot" => reverb(&concat_gaps(&[noise_burst(0.010, 5600.0, 1200.0, 20), modal(1975.5, &ping_p, 0.11, 0.002)], 0.014), 0.30, 1.0),
                _ => reverb(&mix(&modal(1174.66, &ping_p, 0.26, 0.002), &modal(587.33, &ping_p, 0.42, 0.002), 0.11, 0.85), 0.42, 1.4),
            }
        }
        "origami-paper" => match event {
            "theme" => {
                let fold = scale(lp1(&noise_burst(0.065, 6400.0, 1100.0, 21), 5800.0), 0.55);
                let w1 = wood_hit(660.0, 480.0, 0.055, 0.004, 1.6);
                let w2 = wood_hit(880.0, 620.0, 0.065, 0.004, 1.6);
                let w3 = wood_hit(1174.0, 840.0, 0.075, 0.004, 1.6);
                reverb(&mix(&fold, &concat_gaps(&[w1, w2, w3], 0.032), 0.02, 0.95), 0.08, 0.65)
            }
            "open" => mix(&scale(noise_burst(0.028, 5200.0, 1400.0, 21), 0.48), &wood_hit(880.0, 660.0, 0.045, 0.012, 2.98), 0.008, 0.92),
            "close" => mix(&scale(noise_burst(0.026, 4200.0, 1000.0, 21), 0.45), &wood_hit(587.0, 420.0, 0.048, 0.012, 2.98), 0.008, 0.92),
            "workspace" => concat_gaps(&[wood_hit(740.0, 560.0, 0.032, 0.012, 2.98), wood_hit(988.0, 740.0, 0.038, 0.012, 2.98)], 0.016),
            "notify" => reverb(&concat_gaps(&[wood_hit(880.0, 660.0, 0.048, 0.012, 2.98), wood_hit(1318.0, 988.0, 0.065, 0.012, 2.98)], 0.028), 0.10, 1.0),
            "error" => concat_gaps(&[wood_hit(310.0, 220.0, 0.065, 0.012, 2.98), wood_hit(240.0, 170.0, 0.082, 0.012, 2.98)], 0.028),
            "volume" => wood_hit(1046.0, 820.0, 0.024, 0.003, 1.5),
            "key" => mix(
                &scale(noise_burst(0.018, 6800.0, 1800.0, 121), 0.65),
                &wood_hit(1120.0, 840.0, 0.022, 0.003, 1.5),
                0.002,
                0.85,
            ),
            "mute" => lp1(&noise_burst(0.052, 4600.0, 900.0, 21), 4400.0),
            "shot" => concat_gaps(&[noise_burst(0.015, 7200.0, 1800.0, 21), wood_hit(1396.0, 1046.0, 0.042, 0.012, 2.98)], 0.012),
            _ => reverb(&mix(&wood_hit(880.0, 620.0, 0.06, 0.012, 2.98), &wood_hit(523.0, 360.0, 0.09, 0.012, 2.98), 0.055, 0.95), 0.10, 1.0),
        },
        "synthwave-tape" => match event {
            "theme" => {
                let clack = wood_hit(980.0, 420.0, 0.034, 0.003, 2.2);
                let pad = shimmer_chord(220.0, &[1.0, 1.25, 1.5, 2.005], 0.56, 0.035, 5.5, 0.42);
                reverb(&lp1(&mix(&clack, &pad, 0.035, 0.92), 4600.0), 0.32, 1.25)
            }
            "open" => reverb(
                &lp1(&mix(&wood_hit(860.0, 440.0, 0.024, 0.012, 2.98), &fm_tone(330.0, 440.0, 2.0, 1.1, 0.1, 0.11, 0.005, 5.5, 0), 0.012, 0.85), 4200.0),
                0.22,
                1.0,
            ),
            "close" => reverb(
                &lp1(&mix(&wood_hit(640.0, 310.0, 0.026, 0.012, 2.98), &fm_tone(392.0, 261.6, 2.0, 1.0, 0.1, 0.11, 0.005, 5.5, 0), 0.012, 0.85), 3800.0),
                0.22,
                1.0,
            ),
            "workspace" => reverb(
                &lp1(
                    &concat_gaps(
                        &[
                            fm_tone(330.0, 440.0, 1.5, 0.9, 0.05, 0.048, 0.002, 4.5, 0),
                            fm_tone(440.0, 554.4, 1.5, 0.8, 0.05, 0.058, 0.002, 4.5, 0),
                        ],
                        0.015,
                    ),
                    4400.0,
                ),
                0.20,
                1.0,
            ),
            "notify" => reverb(&lp1(&shimmer_chord(440.0, &[1.0, 1.25, 1.5], 0.26, 0.015, 7.0, 0.35), 4800.0), 0.28, 1.0),
            "error" => lp1(
                &concat_gaps(
                    &[
                        fm_tone(220.0, 147.0, 2.0, 2.4, 0.6, 0.09, 0.002, 4.5, 0),
                        fm_tone(164.8, 110.0, 2.0, 2.8, 0.7, 0.12, 0.002, 4.5, 0),
                    ],
                    0.025,
                ),
                2600.0,
            ),
            "volume" => lp1(&wood_hit(920.0, 620.0, 0.022, 0.003, 1.8), 3800.0),
            "key" => lp1(
                &mix(
                    &wood_hit(1040.0, 520.0, 0.020, 0.003, 2.0),
                    &fm_tone(440.0, 523.25, 1.5, 0.9, 0.05, 0.034, 0.001, 7.5, 0),
                    0.004,
                    0.72,
                ),
                4200.0,
            ),
            "mute" => lp1(&mix(&noise_burst(0.06, 2600.0, 220.0, 22), &wood_hit(420.0, 210.0, 0.045, 0.012, 2.98), 0.0, 0.8), 2400.0),
            "shot" => reverb(
                &lp1(
                    &concat_gaps(
                        &[
                            wood_hit(1100.0, 520.0, 0.018, 0.012, 2.98),
                            shimmer_chord(659.25, &[1.0, 1.5], 0.12, 0.006, 9.0, 0.3),
                        ],
                        0.014,
                    ),
                    5200.0,
                ),
                0.22,
                1.0,
            ),
            _ => reverb(
                &lp1(&mix(&wood_hit(720.0, 320.0, 0.03, 0.012, 2.98), &shimmer_chord(196.0, &[1.0, 1.5, 2.0], 0.44, 0.025, 5.5, 0.38), 0.025, 0.92), 3600.0),
                0.32,
                1.2,
            ),
        },
        "biolum-reef" => {
            let bio_p = [(1.0, 0.95, 2.8), (1.5, 0.48, 3.6), (2.003, 0.40, 4.4), (3.0, 0.20, 6.2)];
            match event {
                "theme" => {
                    let sw = shimmer_chord(293.66, &[1.0, 1.25, 1.5, 2.25], 0.62, 0.065, 5.0, 0.55);
                    let drop = modal(587.33, &bio_p, 0.44, 0.018);
                    reverb(&mix(&sw, &drop, 0.14, 0.72), 0.48, 1.55)
                }
                "open" => reverb(&modal(523.25, &bio_p, 0.18, 0.014), 0.38, 1.3),
                "close" => reverb(&modal(392.0, &bio_p, 0.18, 0.014), 0.36, 1.25),
                "workspace" => reverb(&mix(&modal(440.0, &bio_p, 0.09, 0.010), &modal(659.25, &bio_p, 0.12, 0.010), 0.035, 0.85), 0.34, 1.0),
                "notify" => reverb(&shimmer_chord(523.25, &[1.0, 1.5, 2.0], 0.34, 0.028, 6.0, 0.48), 0.44, 1.45),
                "error" => reverb(&lp1(&concat_gaps(&[modal(246.9, &bio_p, 0.11, 0.008), modal(196.0, &bio_p, 0.15, 0.008)], 0.03), 1800.0), 0.32, 1.0),
                "volume" => reverb(&modal(698.46, &[(1.0, 0.9, 18.0), (2.0, 0.3, 28.0)], 0.048, 0.006), 0.24, 1.0),
                "key" => reverb(&modal(783.99, &[(1.0, 0.9, 36.0), (1.5, 0.35, 48.0), (2.003, 0.25, 58.0)], 0.046, 0.004), 0.20, 1.0),
                "mute" => reverb(&lp1(&noise_burst(0.08, 1500.0, 140.0, 23), 1400.0), 0.30, 1.0),
                "shot" => reverb(&mix(&modal(783.99, &bio_p, 0.10, 0.005), &modal(1174.66, &bio_p, 0.16, 0.008), 0.025, 0.8), 0.38, 1.0),
                _ => reverb(&mix(&modal(440.0, &bio_p, 0.28, 0.018), &modal(293.66, &bio_p, 0.46, 0.022), 0.12, 0.90), 0.46, 1.5),
            }
        }
        "seraphim-ophanim" => {
            // Celestial cathedral bronze carillon + luminous golden harp + radiant fifth/octave choir shimmer
            let bell_p = [
                (1.0, 1.0, 3.2),
                (1.5, 0.56, 4.1),
                (2.0, 0.52, 4.8),
                (2.998, 0.30, 6.4),
                (4.01, 0.18, 8.6),
            ];
            match event {
                "theme" => {
                    let choir = shimmer_chord(293.66, &[1.0, 1.5, 2.0, 2.5, 3.0], 0.72, 0.055, 4.4, 0.52);
                    let harp1 = karplus(587.33, 0.42, 0.48, 0.996, 149);
                    let harp2 = karplus(880.00, 0.46, 0.44, 0.996, 151);
                    let bell = modal(1174.66, &bell_p, 0.54, 0.006);
                    let arp = mix(&mix(&harp1, &harp2, 0.065, 0.92), &bell, 0.135, 0.84);
                    reverb(&mix(&choir, &arp, 0.04, 0.88), 0.52, 1.65)
                }
                "open" => reverb(
                    &mix(
                        &karplus(587.33, 0.18, 0.46, 0.994, 49),
                        &modal(880.00, &bell_p, 0.20, 0.005),
                        0.028,
                        0.76,
                    ),
                    0.36,
                    1.25,
                ),
                "close" => reverb(
                    &mix(
                        &modal(659.25, &bell_p, 0.16, 0.005),
                        &karplus(440.00, 0.20, 0.44, 0.993, 53),
                        0.030,
                        0.78,
                    ),
                    0.34,
                    1.20,
                ),
                "workspace" => reverb(
                    &mix(
                        &karplus(523.25, 0.11, 0.42, 0.994, 59),
                        &karplus(783.99, 0.15, 0.42, 0.995, 61),
                        0.032,
                        0.86,
                    ),
                    0.30,
                    1.10,
                ),
                "notify" => reverb(
                    &mix(
                        &shimmer_chord(587.33, &[1.0, 1.5, 2.0], 0.34, 0.020, 5.8, 0.44),
                        &modal(1174.66, &bell_p, 0.28, 0.004),
                        0.045,
                        0.78,
                    ),
                    0.46,
                    1.50,
                ),
                "error" => reverb(
                    &lp1(
                        &concat_gaps(
                            &[
                                modal(277.18, &bell_p, 0.13, 0.004),
                                modal(220.00, &bell_p, 0.18, 0.004),
                            ],
                            0.034,
                        ),
                        2400.0,
                    ),
                    0.34,
                    1.15,
                ),
                "volume" => reverb(
                    &modal(1046.50, &[(1.0, 0.92, 20.0), (1.5, 0.44, 28.0), (2.0, 0.26, 36.0)], 0.052, 0.002),
                    0.24,
                    1.0,
                ),
                "key" => reverb(
                    &modal(1318.51, &[(1.0, 0.88, 38.0), (1.5, 0.42, 52.0), (2.0, 0.28, 66.0)], 0.044, 0.002),
                    0.18,
                    1.0,
                ),
                "mute" => reverb(
                    &lp1(&mix(&noise_burst(0.065, 2200.0, 260.0, 49), &karplus(392.0, 0.09, 0.30, 0.988, 67), 0.0, 0.45), 1800.0),
                    0.28,
                    1.05,
                ),
                "shot" => reverb(
                    &mix(
                        &modal(1174.66, &bell_p, 0.11, 0.003),
                        &modal(1760.00, &bell_p, 0.19, 0.005),
                        0.026,
                        0.82,
                    ),
                    0.38,
                    1.25,
                ),
                _ => reverb(
                    &mix(
                        &shimmer_chord(392.00, &[1.0, 1.5, 2.0], 0.48, 0.032, 4.8, 0.46),
                        &modal(587.33, &bell_p, 0.44, 0.008),
                        0.095,
                        0.84,
                    ),
                    0.50,
                    1.60,
                ),
            }
        }
        // Default / 16: blueprint-cyanotype — Drafting pen stroke + crisp steel scale resonance
        _ => {
            let bp = [(1.0, 0.9, 20.0), (2.76, 0.45, 28.0), (4.14, 0.22, 36.0)];
            match event {
                "theme" => {
                    let pen = scale(noise_burst(0.055, 5800.0, 1600.0, 71), 0.45);
                    let t1 = modal(587.33, &bp, 0.16, 0.001);
                    let t2 = modal(880.00, &bp, 0.20, 0.001);
                    let t3 = modal(1174.66, &bp, 0.26, 0.001);
                    reverb(&mix(&pen, &mix(&mix(&t1, &t2, 0.05, 0.9), &t3, 0.11, 0.95), 0.02, 1.0), 0.08, 0.7)
                }
                "open" => mix(&noise_burst(0.022, 6200.0, 1800.0, 7), &modal(880.0, &bp, 0.085, 0.001), 0.012, 0.9),
                "close" => mix(&noise_burst(0.020, 4800.0, 1200.0, 7), &modal(587.33, &bp, 0.085, 0.001), 0.010, 0.9),
                "workspace" => concat_gaps(&[modal(784.0, &bp, 0.042, 0.002), modal(1174.66, &bp, 0.052, 0.002)], 0.015),
                "notify" => reverb(&concat_gaps(&[modal(1174.66, &bp, 0.09, 0.002), modal(1760.0, &bp, 0.14, 0.002)], 0.025), 0.10, 1.0),
                "error" => concat_gaps(&[modal(329.6, &bp, 0.07, 0.002), modal(246.9, &bp, 0.09, 0.002)], 0.028),
                "volume" => modal(1396.9, &[(1.0, 0.9, 78.0), (2.76, 0.35, 95.0)], 0.028, 0.001),
                "key" => mix(
                    &noise_burst(0.007, 7400.0, 2200.0, 116),
                    &modal(1568.0, &[(1.0, 0.85, 92.0), (2.76, 0.30, 115.0)], 0.026, 0.001),
                    0.002,
                    0.85,
                ),
                "mute" => noise_burst(0.05, 4200.0, 1200.0, 77),
                "shot" => concat_gaps(&[noise_burst(0.015, 7800.0, 2000.0, 7), modal(1480.0, &bp, 0.065, 0.002)], 0.014),
                _ => reverb(&mix(&modal(1174.66, &bp, 0.15, 0.002), &modal(587.33, &bp, 0.32, 0.002), 0.075, 0.95), 0.10, 1.0),
            }
        }
    }
}

/// Encodes normalized 48 kHz 16-bit mono PCM into an in-memory RIFF/WAVE byte buffer.
pub fn encode_wav_bytes(samples: &[f64]) -> Vec<u8> {
    let n = samples.len().max(256);
    let mut peak = 0.0_f64;
    for &s in samples {
        let a = s.abs();
        if a.is_finite() && a > peak {
            peak = a;
        }
    }
    let gain = if peak > 1e-6 { 0.84 / peak } else { 0.0 };

    let data_bytes = (n * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1
    out.extend_from_slice(&(RATE as u32).to_le_bytes()); // SampleRate
    out.extend_from_slice(&((RATE * 2) as u32).to_le_bytes()); // ByteRate
    out.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    out.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..n {
        let v = samples.get(i).copied().unwrap_or(0.0);
        let scaled = if v.is_finite() { v * gain * 32767.0 } else { 0.0 };
        let pcm = scaled.clamp(-32767.0, 32767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}
