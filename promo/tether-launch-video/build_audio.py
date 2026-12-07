import math
import os
import subprocess
import struct
import wave

BASE = os.path.dirname(os.path.abspath(__file__))
MEDIA = os.path.join(BASE, "assets", "media")
FLOW_MP4 = os.path.join(MEDIA, "flow_opener.mp4")
FLOW_WAV = os.path.join(BASE, "flow_intro.wav")
SYNTH_WAV = os.path.join(BASE, "synth_bed.wav")
OUT_WAV = os.path.join(MEDIA, "soundtrack.wav")

SR = 48000
DUR = 30.0
TOTAL_SAMPLES = int(SR * DUR)


def clamp(v: float) -> float:
    if v > 1.0:
        return 1.0
    if v < -1.0:
        return -1.0
    return v


def synth_bed_and_sfx(path: str) -> None:
    left = [0.0] * TOTAL_SAMPLES
    right = [0.0] * TOTAL_SAMPLES

    # Warm minimalist obsidian chord progression (D2, A2, E3, F#3, A3) with subtle detune
    # Scene progression subtly shifts brightness without harsh highs
    pad_freqs = [
        (73.42, 0.24, -0.05),   # D2 root
        (110.00, 0.16, 0.08),   # A2 fifth
        (146.83, 0.12, -0.10),  # D3 octave
        (164.81, 0.10, 0.12),   # E3 sus2 shimmer
        (185.00, 0.075, -0.14), # F#3 warm major 3rd
        (220.00, 0.055, 0.16),  # A3 upper warmth
    ]

    two_pi = 2.0 * math.pi
    for i in range(TOTAL_SAMPLES):
        t = i / SR
        # Smoothly bring synth bed up as Flow intro ends around 3.2s..4.2s, fade out 28.0..30.0
        if t < 2.2:
            env = 0.20 + 0.15 * (t / 2.2)
        elif t < 4.2:
            env = 0.35 + 0.65 * ((t - 2.2) / 2.0)
        elif t > 28.0:
            env = max(0.0, (30.0 - t) / 2.0)
            env = env * env
        else:
            env = 1.0

        # Subtle slow rhythmic sub-pulse (96 BPM -> 0.625s per beat) from 4.0s to 26.0s
        pulse_env = 0.0
        if 3.8 <= t <= 27.5:
            beat_phase = (t - 4.0) % 0.625
            if beat_phase < 0.0:
                beat_phase += 0.625
            pulse_fade = 1.0
            if t < 4.4:
                pulse_fade = (t - 3.8) / 0.6
            elif t > 25.5:
                pulse_fade = max(0.0, (27.5 - t) / 2.0)
            pulse_env = math.exp(-beat_phase * 11.0) * 0.16 * pulse_fade

        # Slow breathing LFO
        lfo = 0.85 + 0.15 * math.sin(two_pi * 0.12 * t)

        sl = 0.0
        sr = 0.0
        for freq, amp, pan in pad_freqs:
            # Slight stereo detune for lush obsidian depth
            val_l = math.sin(two_pi * (freq * 0.9992) * t) + 0.18 * math.sin(two_pi * (freq * 2.0) * t)
            val_r = math.sin(two_pi * (freq * 1.0008) * t) + 0.18 * math.sin(two_pi * (freq * 2.0) * t)
            # Gentle resolve swell on F#3 and A3 in finale (25.5..29.8)
            boost = 1.0
            if t >= 25.4 and freq >= 180.0:
                boost = 1.0 + 0.55 * min(1.0, (t - 25.4) / 1.0)
            gain_l = amp * boost * (1.0 - max(0.0, pan))
            gain_r = amp * boost * (1.0 + min(0.0, pan))
            sl += val_l * gain_l
            sr += val_r * gain_r

        # Sub pulse at 55 Hz -> 73.42 Hz
        sub = math.sin(two_pi * 73.42 * t) * pulse_env
        left[i] = (sl * lfo + sub) * env * 0.55
        right[i] = (sr * lfo + sub) * env * 0.55

    # Deterministic pseudo-noise generator (LCG) for soft whooshes
    seed = 133791
    def next_noise() -> float:
        nonlocal seed
        seed = (1664525 * seed + 1013904223) & 0xFFFFFFFF
        return (seed / 2147483648.0) - 1.0

    # Soft scene transition whooshes (filtered deterministic breath)
    whoosh_times = [4.0, 10.0, 16.0, 21.5, 25.5]
    for wt in whoosh_times:
        start_s = max(0, int((wt - 0.24) * SR))
        end_s = min(TOTAL_SAMPLES, int((wt + 0.34) * SR))
        lp_l = 0.0
        lp_r = 0.0
        for idx in range(start_s, end_s):
            dt = (idx / SR) - wt
            # Bell envelope peaking right on the cut
            w_env = math.exp(-((dt / 0.14) ** 2)) * 0.18
            # Sweep cutoff slightly
            alpha = 0.02 + 0.05 * math.exp(-((dt / 0.12) ** 2))
            n = next_noise()
            lp_l = lp_l + alpha * (n - lp_l)
            lp_r = lp_r + alpha * (next_noise() - lp_r)
            # Add subtle low sine swell
            tone = math.sin(two_pi * (120.0 + 60.0 * math.exp(-abs(dt) * 6.0)) * (idx / SR)) * 0.08 * w_env
            left[idx] += lp_l * w_env + tone
            right[idx] += lp_r * w_env + tone

    # Soft tactile UI clicks (wooden/glassy short pitched blip)
    click_times = [5.8, 7.4, 10.6, 13.2, 14.5, 18.6, 22.6]
    for ct in click_times:
        start_s = int(ct * SR)
        dur_s = int(0.045 * SR)
        for k in range(dur_s):
            idx = start_s + k
            if idx >= TOTAL_SAMPLES:
                break
            dt = k / SR
            c_env = math.exp(-dt * 95.0) * 0.22
            sig = (math.sin(two_pi * 920.0 * dt) * 0.6 + math.sin(two_pi * 1680.0 * dt) * 0.4) * c_env
            left[idx] += sig
            right[idx] += sig

    # Subtle terminal keystroke ticks (19.1s .. 20.3s)
    key_times = [19.10 + k * 0.085 for k in range(14)]
    for kt in key_times:
        start_s = int(kt * SR)
        dur_s = int(0.022 * SR)
        for k in range(dur_s):
            idx = start_s + k
            if idx >= TOTAL_SAMPLES:
                break
            dt = k / SR
            k_env = math.exp(-dt * 180.0) * 0.14
            sig = (math.sin(two_pi * 1450.0 * dt) * 0.5 + math.sin(two_pi * 2400.0 * dt) * 0.3) * k_env
            left[idx] += sig * 0.95
            right[idx] += sig * 1.05

    # Warm harmonic resolve chime at 25.65s
    chime_start = int(25.65 * SR)
    chime_dur = int(3.8 * SR)
    chime_notes = [(293.66, 0.14), (440.00, 0.11), (554.37, 0.08), (659.25, 0.06)]
    for k in range(chime_dur):
        idx = chime_start + k
        if idx >= TOTAL_SAMPLES:
            break
        dt = k / SR
        att = min(1.0, dt / 0.04)
        dec = math.exp(-dt * 1.15)
        env = att * dec
        sig = sum(math.sin(two_pi * f * dt) * a for f, a in chime_notes) * env
        left[idx] += sig * 0.96
        right[idx] += sig * 1.04

    with wave.open(path, "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        frames = bytearray()
        for i in range(TOTAL_SAMPLES):
            li = int(clamp(left[i]) * 32767.0)
            ri = int(clamp(right[i]) * 32767.0)
            frames.extend(struct.pack("<hh", li, ri))
        wf.writeframes(frames)


def run() -> None:
    print("Synthesizing 30s obsidian ambient bed and UI sound cues...")
    synth_bed_and_sfx(SYNTH_WAV)

    # Extract original Flow intro audio (0..4.0s) if present
    has_flow_audio = False
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=codec_name", "-of", "csv=p=0", FLOW_MP4],
        capture_output=True,
        text=True,
        check=False,
    )
    if probe.returncode == 0 and probe.stdout.strip():
        has_flow_audio = True
        subprocess.run(
            [
                "ffmpeg", "-y", "-i", FLOW_MP4,
                "-vn", "-t", "4.0",
                "-af", "aresample=48000,aformat=channel_layouts=stereo,afade=t=out:st=3.1:d=0.9,volume=0.85",
                "-c:a", "pcm_s16le", FLOW_WAV,
            ],
            check=True,
        )

    if has_flow_audio:
        # Mix Flow intro (0..4s) padded to 30s with synth_bed (0..30s) and loudness-normalize
        subprocess.run(
            [
                "ffmpeg", "-y",
                "-i", SYNTH_WAV,
                "-i", FLOW_WAV,
                "-filter_complex",
                "[1:a]apad=whole_dur=30[flow];[0:a][flow]amix=inputs=2:duration=first:normalize=0,loudnorm=I=-16:TP=-1.5:LRA=9,afade=t=out:st=28.2:d=1.8[out]",
                "-map", "[out]",
                "-t", "30.0",
                "-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le",
                OUT_WAV,
            ],
            check=True,
        )
    else:
        subprocess.run(
            [
                "ffmpeg", "-y",
                "-i", SYNTH_WAV,
                "-af", "loudnorm=I=-16:TP=-1.5:LRA=9,afade=t=out:st=28.2:d=1.8",
                "-t", "30.0",
                "-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le",
                OUT_WAV,
            ],
            check=True,
        )

    # Clean intermediate wavs
    for tmp in (FLOW_WAV, SYNTH_WAV):
        if os.path.exists(tmp):
            os.remove(tmp)

    print(f"Mastered soundtrack written to {OUT_WAV}")


if __name__ == "__main__":
    run()
