"""Cuts the clicks of the date dial out of the recording, on a Mac:

    afconvert -f WAVE -d LEI16@48000 tick.m4a /tmp/tick.wav
    python3 cut.py /tmp/tick.wav tick.wav

Each take is freed of the rumble under it, trimmed, faded, and brought to
the loudness of the others. They lie one after another, LONG samples each."""

import array
import math
import sys
import wave

# Where the cleanest clicks of the recording are, in milliseconds.
TAKES = (3989, 4169, 5649, 7904, 10424, 11124)
RATE = 48_000
LONG = 720
BEFORE = 24  # samples kept ahead of a click
LOUD = 0.25


def without_rumble(x, below=400):
    k = 1 / (1 + 2 * math.pi * below / RATE)
    y = [0.0]
    for i in range(1, len(x)):
        y.append(k * (y[-1] + x[i] - x[i - 1]))
    return y


with wave.open(sys.argv[1]) as file:
    assert (file.getframerate(), file.getnchannels()) == (RATE, 2)
    both = array.array("h", file.readframes(file.getnframes()))
sound = [(l + r) / 65536 for l, r in zip(both[0::2], both[1::2])]
for _ in range(3):
    sound = without_rumble(sound)

cut = array.array("h")
for ms in TAKES:
    near = sound[ms * 48 - 96 : ms * 48 + 480]
    top = max(map(abs, near))
    start = next(i for i, v in enumerate(near) if abs(v) > 0.1 * top)
    start += ms * 48 - 96 - BEFORE
    take = sound[start : start + LONG]
    for i in range(LONG):
        rise = min(i / BEFORE, 1)
        fall = min((LONG - 1 - i) / (LONG * 0.6), 1)
        take[i] *= rise * fall * fall
    top = max(map(abs, take))
    cut.extend(round(v / top * LOUD * 32767) for v in take)

with wave.open(sys.argv[2], "w") as file:
    file.setnchannels(1)
    file.setsampwidth(2)
    file.setframerate(RATE)
    file.writeframes(cut.tobytes())
