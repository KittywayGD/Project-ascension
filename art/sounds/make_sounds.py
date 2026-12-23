"""Fabrique les sons du jeu par synthèse (numpy), puis les encode en Ogg Vorbis (ffmpeg).

    python3 art/sounds/make_sounds.py

Écrit `assets/sounds/*.ogg`. Aucun enregistrement extérieur : tout est calculé ici, avec
une graine fixe, donc le résultat est reproductible.

- Les **boucles** (vent, vagues, oiseaux, grillons, usine) sont périodiques par
  construction : le bruit est filtré dans le domaine fréquentiel sur toute la boucle, les
  modulations ont des périodes qui divisent sa durée et les événements (cris, stridulations)
  sont ajoutés dans un tampon circulaire. La fin rejoint donc le début sans clic.
- Les **sons ponctuels** ont une attaque de 5 ms et un fondu de fin.
- Tout est normalisé à -3 dBFS ; le jeu règle ensuite le volume de chaque couche.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import wave
from pathlib import Path

import numpy as np

RATE = 44_100
ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "sounds"
rng = np.random.default_rng(20261206)


# --- Outils -------------------------------------------------------------------------


def t_axis(seconds: float) -> np.ndarray:
    return np.arange(int(seconds * RATE)) / RATE


def shaped_noise(n: int, low: float, high: float, tilt: float = 0.0) -> np.ndarray:
    """Bruit périodique (sur `n` échantillons) limité à [low, high] Hz.

    `tilt` incline le spectre : -1 donne un bruit rose (plus doux), -2 un bruit brun.
    """
    spectrum = rng.normal(size=n // 2 + 1) + 1j * rng.normal(size=n // 2 + 1)
    freqs = np.fft.rfftfreq(n, 1 / RATE)
    gain = np.zeros_like(freqs)
    band = (freqs >= low) & (freqs <= high)
    gain[band] = (freqs[band] / max(low, 1.0)) ** (tilt / 2)
    # Bords adoucis pour éviter une coupure nette du spectre.
    edge = 0.15
    gain *= np.clip((freqs - low * (1 - edge)) / (low * edge + 1e-9), 0, 1)
    gain *= np.clip((high * (1 + edge) - freqs) / (high * edge), 0, 1)
    out = np.fft.irfft(spectrum * gain, n)
    return out / (np.max(np.abs(out)) + 1e-12)


def lowpass(signal: np.ndarray, cutoff: float, circular: bool = True) -> np.ndarray:
    """Passe-bas doux par FFT (circulaire : garde une boucle périodique)."""
    n = len(signal)
    pad = 0 if circular else n
    spectrum = np.fft.rfft(signal, n + pad)
    freqs = np.fft.rfftfreq(n + pad, 1 / RATE)
    spectrum *= 1 / (1 + (freqs / cutoff) ** 4)
    return np.fft.irfft(spectrum, n + pad)[:n]


def envelope(n: int, attack: float = 0.005, release: float = 0.05) -> np.ndarray:
    env = np.ones(n)
    a = max(1, int(attack * RATE))
    r = max(1, int(release * RATE))
    env[:a] = np.linspace(0, 1, a)
    env[-r:] *= np.linspace(1, 0, r) ** 2
    return env


def decay(t: np.ndarray, seconds: float) -> np.ndarray:
    return np.exp(-t / seconds)


def slow_wave(n: int, cycles: int, phase: float = 0.0) -> np.ndarray:
    """Sinus de `cycles` périodes exactes sur la boucle, entre 0 et 1."""
    x = np.arange(n) / n
    return 0.5 + 0.5 * np.sin(2 * np.pi * cycles * x + phase)


def add_circular(buffer: np.ndarray, sound: np.ndarray, start: int) -> None:
    idx = (start + np.arange(len(sound))) % len(buffer)
    np.add.at(buffer, idx, sound)


def normalize(signal: np.ndarray, peak_db: float = -3.0) -> np.ndarray:
    peak = np.max(np.abs(signal)) + 1e-12
    return signal / peak * 10 ** (peak_db / 20)


def write(name: str, signal: np.ndarray) -> None:
    signal = normalize(signal)
    pcm = (np.clip(signal, -1, 1) * 32767).astype("<i2")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        wav = Path(tmp) / f"{name}.wav"
        with wave.open(str(wav), "wb") as f:
            f.setnchannels(1)
            f.setsampwidth(2)
            f.setframerate(RATE)
            f.writeframes(pcm.tobytes())
        ogg = OUT / f"{name}.ogg"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav),
             "-c:a", "libvorbis", "-q:a", "4", str(ogg)],
            check=True,
        )
    print(f"{ogg.relative_to(ROOT)}  {len(signal) / RATE:.1f} s")


# --- Boucles d'ambiance ---------------------------------------------------------------

LOOP_S = 32.0


def wind() -> np.ndarray:
    n = int(LOOP_S * RATE)
    base = shaped_noise(n, 40, 900, tilt=-2.0)
    whistle = shaped_noise(n, 300, 1400, tilt=-1.0)
    # Rafales : deux respirations lentes qui se croisent.
    gust = 0.35 + 0.45 * slow_wave(n, 3) * slow_wave(n, 5, 1.3) + 0.2 * slow_wave(n, 7, 0.4)
    return base * gust + 0.18 * whistle * gust**2


def waves() -> np.ndarray:
    n = int(LOOP_S * RATE)
    out = np.zeros(n)
    hiss = shaped_noise(n, 150, 6000, tilt=-1.0)
    rumble = shaped_noise(n, 30, 300, tilt=-2.0)
    # Une vague toutes les ~6,4 s (5 par boucle), un peu irrégulières.
    period = n // 5
    for k in range(5):
        start = k * period + int(rng.uniform(-0.6, 0.6) * RATE)
        length = int(rng.uniform(4.0, 5.5) * RATE)
        x = np.linspace(0, 1, length)
        # Montée lente, déferlement, retrait qui chuinte.
        swell = np.where(x < 0.35, (x / 0.35) ** 2, np.exp(-(x - 0.35) * 4.5))
        idx = (start + np.arange(length)) % n
        crash = hiss[idx] * swell * rng.uniform(0.7, 1.0)
        add_circular(out, crash, start)
    out = lowpass(out, 3500)
    return out + 0.35 * rumble * (0.6 + 0.4 * slow_wave(n, 5))


def chirp(seconds: float, f0: float, f1: float, vibrato: float = 0.0) -> np.ndarray:
    t = t_axis(seconds)
    sweep = f0 + (f1 - f0) * (t / seconds)
    sweep = sweep * (1 + vibrato * np.sin(2 * np.pi * 35 * t))
    phase = 2 * np.pi * np.cumsum(sweep) / RATE
    tone = np.sin(phase) + 0.25 * np.sin(2 * phase + 0.3)
    return tone * np.sin(np.pi * t / seconds) ** 2


def birds() -> np.ndarray:
    n = int(LOOP_S * RATE)
    out = 0.08 * shaped_noise(n, 200, 3000, tilt=-1.5)
    songs = [
        # Merle lointain : trois notes descendantes.
        lambda: np.concatenate([chirp(0.18, 2300, 1900), np.zeros(int(0.05 * RATE)),
                                chirp(0.16, 2100, 1700), np.zeros(int(0.05 * RATE)),
                                chirp(0.25, 1800, 1500, 0.02)]),
        # Mésange : « ti-tu » répété.
        lambda: np.concatenate([np.concatenate([chirp(0.08, 4800, 4600), np.zeros(int(0.04 * RATE)),
                                                chirp(0.11, 3600, 3500), np.zeros(int(0.12 * RATE))])
                                for _ in range(3)]),
        # Pinson : trille rapide qui finit en sifflet.
        lambda: np.concatenate([chirp(0.05, 3800 - 120 * i, 3500 - 120 * i) for i in range(8)]
                               + [chirp(0.3, 3100, 2400, 0.01)]),
    ]
    time = 0.6
    while time < LOOP_S:
        song = songs[rng.integers(len(songs))]()
        distance = rng.uniform(0.25, 1.0)
        add_circular(out, song * distance * 0.5, int(time * RATE))
        time += len(song) / RATE + rng.uniform(1.2, 4.0)
    return lowpass(out, 7000)


def crickets() -> np.ndarray:
    n = int(LOOP_S * RATE)
    out = 0.05 * shaped_noise(n, 100, 2000, tilt=-1.5)
    for carrier, rate, level in [(4300, 2.1, 1.0), (4650, 1.7, 0.6), (3900, 2.6, 0.45),
                                 (5000, 1.3, 0.3)]:
        pulse = t_axis(0.018)
        click = np.sin(2 * np.pi * carrier * pulse) * np.sin(np.pi * pulse / pulse[-1])
        # Stridulation : 3 impulsions, puis un silence ; quelques pauses plus longues.
        time = rng.uniform(0, 0.5)
        while time < LOOP_S:
            if rng.random() < 0.08:
                time += rng.uniform(1.0, 2.5)
                continue
            for k in range(3):
                add_circular(out, click * level * 0.4, int((time + k * 0.03) * RATE))
            time += 1 / rate * rng.uniform(0.95, 1.05)
    return lowpass(out, 8000)


def factory_hum() -> np.ndarray:
    n = int(LOOP_S * RATE)
    x = np.arange(n) / RATE
    hum = np.zeros(n)
    # Moteurs légèrement désaccordés : une pulsation lente, jamais un sinus pur.
    for f, a in [(49.5, 1.0), (50.25, 0.8), (99.0, 0.5), (148.75, 0.25), (200.5, 0.15)]:
        # Arrondi à une fréquence qui boucle exactement.
        f = round(f * LOOP_S) / LOOP_S
        hum += a * np.sin(2 * np.pi * f * x + rng.uniform(0, 2 * np.pi))
    hum /= np.max(np.abs(hum))
    whir = shaped_noise(n, 300, 2500, tilt=-1.0)
    rattle = shaped_noise(n, 800, 4000, tilt=-1.0)
    # Cadence de la ligne : deux battements par seconde, très légers.
    beat = 0.5 + 0.5 * np.sin(2 * np.pi * (2 * LOOP_S) * np.arange(n) / n) ** 8
    return 0.55 * hum + 0.3 * whir * (0.8 + 0.2 * slow_wave(n, 4)) + 0.12 * rattle * beat


# --- Sons ponctuels -------------------------------------------------------------------


def place() -> np.ndarray:
    t = t_axis(0.4)
    pitch = 70 + 110 * np.exp(-t / 0.04)
    body = np.sin(2 * np.pi * np.cumsum(pitch) / RATE) * decay(t, 0.12)
    knock = lowpass(rng.normal(size=len(t)), 1800, circular=False) * decay(t, 0.015)
    metal = (np.sin(2 * np.pi * 620 * t) + 0.6 * np.sin(2 * np.pi * 1530 * t)) * decay(t, 0.06)
    return (body + 0.5 * knock / np.max(np.abs(knock)) + 0.12 * metal) * envelope(len(t))


def remove() -> np.ndarray:
    t = t_axis(0.45)
    out = np.zeros(len(t))
    # Clés qui se desserrent : trois cliquetis qui descendent, puis un léger choc.
    for k, f in enumerate([1900, 1500, 1150]):
        start = int(k * 0.07 * RATE)
        tt = t[: len(t) - start]
        hit = (np.sin(2 * np.pi * f * tt) + 0.5 * np.sin(2 * np.pi * f * 2.7 * tt)) * decay(tt, 0.025)
        out[start:] += 0.5 * hit
    start = int(0.22 * RATE)
    tt = t[: len(t) - start]
    out[start:] += np.sin(2 * np.pi * (90 + 60 * np.exp(-tt / 0.03)) * tt) * decay(tt, 0.08)
    return out * envelope(len(t))


def click() -> np.ndarray:
    t = t_axis(0.07)
    tick = np.sin(2 * np.pi * 1800 * t) * decay(t, 0.008)
    tock = np.sin(2 * np.pi * 900 * t) * decay(t, 0.02)
    return (0.6 * tick + 0.4 * tock) * envelope(len(t), 0.001, 0.02)


def error() -> np.ndarray:
    t = t_axis(0.32)
    out = np.zeros(len(t))
    for start_s in (0.0, 0.15):
        start = int(start_s * RATE)
        tt = t[: int(0.13 * RATE)]
        tone = np.sin(2 * np.pi * 220 * tt) + 0.4 * np.sin(2 * np.pi * 330 * tt)
        tone *= np.sin(np.pi * tt / tt[-1]) ** 0.5
        out[start : start + len(tt)] += tone
    return lowpass(out, 1500, circular=False) * envelope(len(t))


def bell(freq: float, seconds: float) -> np.ndarray:
    t = t_axis(seconds)
    # Partiels de cloche (légèrement inharmoniques).
    partials = [(1.0, 1.0, 1.2), (2.0, 0.5, 0.8), (2.76, 0.35, 0.5), (5.4, 0.15, 0.25)]
    return sum(a * np.sin(2 * np.pi * freq * r * t) * decay(t, d) for r, a, d in partials)


def research() -> np.ndarray:
    total = t_axis(2.2)
    out = np.zeros(len(total))
    for k, f in enumerate([523.25, 659.25, 783.99, 1046.5]):
        start = int(k * 0.14 * RATE)
        note = bell(f, 2.2 - k * 0.14) * (0.9 if k < 3 else 0.7)
        out[start : start + len(note)] += note[: len(out) - start]
    return out * envelope(len(out), 0.003, 0.4)


def harvest() -> np.ndarray:
    t = t_axis(0.3)
    wood = np.sin(2 * np.pi * 310 * t) * decay(t, 0.05) + 0.6 * np.sin(2 * np.pi * 540 * t) * decay(t, 0.03)
    crack = lowpass(rng.normal(size=len(t)), 4000, circular=False) * decay(t, 0.012)
    leaves = shaped_noise(len(t), 2000, 9000, tilt=-1.0) * np.exp(-((t - 0.08) / 0.07) ** 2)
    return (wood + 0.5 * crack / np.max(np.abs(crack)) + 0.25 * leaves) * envelope(len(t))


def rock() -> np.ndarray:
    t = t_axis(0.55)
    out = np.zeros(len(t))
    for k in range(9):
        start = int(rng.uniform(0, 0.25) * RATE)
        n = int(rng.uniform(0.02, 0.08) * RATE)
        grain = lowpass(rng.normal(size=n), rng.uniform(1500, 5000), circular=False)
        grain *= decay(t_axis(n / RATE), rng.uniform(0.008, 0.03))
        out[start : start + n] += grain * rng.uniform(0.3, 1.0)
    thud = np.sin(2 * np.pi * (60 + 80 * np.exp(-t / 0.02)) * t) * decay(t, 0.1)
    return (out / np.max(np.abs(out)) + 0.8 * thud) * envelope(len(t))


SOUNDS = {
    "wind": wind,
    "waves": waves,
    "birds": birds,
    "crickets": crickets,
    "factory_hum": factory_hum,
    "place": place,
    "remove": remove,
    "click": click,
    "error": error,
    "research": research,
    "harvest": harvest,
    "rock": rock,
}


def main() -> None:
    wanted = sys.argv[1:] or list(SOUNDS)
    for name in wanted:
        write(name, SOUNDS[name]())


if __name__ == "__main__":
    main()
