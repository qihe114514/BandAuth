import math
import struct
from pathlib import Path


def export():
    width, height = 128, 96
    output = bytearray(struct.pack("<BB5H", 0x19, 0x10, 0, width, height, width * 4, 0))
    rose, amber = (250, 112, 154), (254, 225, 64)
    for row in range(height):
        depth = row / (height - 1)
        for column in range(width):
            across = column / (width - 1)
            blend = (1 - math.cos(math.pi * across)) / 2
            rgb = [round(a + (b - a) * blend) for a, b in zip(rose, amber)]
            intensity = (0.48 + 0.10 * blend) * (1 - depth) ** 1.7
            output.extend((*[round(channel * intensity) for channel in reversed(rgb)], 255))
    destination = Path(__file__).resolve().parents[2] / "watch/bandtotp/assets/about-glow.bin"
    destination.write_bytes(output)


if __name__ == "__main__":
    export()
