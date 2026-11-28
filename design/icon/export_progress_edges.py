import math
import struct
from pathlib import Path


STROKE = 8
ASSETS = Path(__file__).resolve().parents[2] / 'watch/bandtotp/assets'


def export(name, flat_width, radius):
    angle = math.radians(42)
    end_x, end_y = radius * math.sin(angle), radius * math.cos(angle)
    flat = flat_width / 2
    half_width = math.ceil(flat + end_x + STROKE / 2)
    height = math.ceil(radius - end_y + STROKE)
    width = half_width * 2
    center_y = height - STROKE / 2 - radius
    data = bytearray(struct.pack('<BB5H', 0x19, 0x10, 0, width, height, width * 4, 0))
    for row in range(height):
        for column in range(width):
            across = abs(column + 0.5 - half_width) - flat
            down = row + 0.5 - center_y
            if across <= 0:
                distance = abs(down - radius)
            elif math.atan2(across, down) <= angle:
                distance = abs(math.hypot(across, down) - radius)
            else:
                distance = math.hypot(across - end_x, down - end_y)
            coverage = min(1, max(0, STROKE / 2 + 0.5 - distance))
            data.extend((255, 255, 255, round(255 * coverage)))
    (ASSETS / f'edge-{name}.bin').write_bytes(data)


def export_footer_fade():
    width, height = 32, 58
    data = bytearray(struct.pack('<BB5H', 0x19, 0x10, 0, width, height, width * 4, 0))
    for row in range(height):
        depth = row / (height - 1)
        opacity = round(160 * depth**2 * (3 - 2 * depth))
        data.extend(bytes((0, 0, 0, opacity)) * width)
    (ASSETS / 'home-footer-fade.bin').write_bytes(data)


if __name__ == '__main__':
    export('11', 0, 106 - 6 - STROKE / 2)
    export('10pro', 160, 0)
    export('rw6', 432 - 2 * 103, 103 - 6 - STROKE / 2)
    export_footer_fade()
