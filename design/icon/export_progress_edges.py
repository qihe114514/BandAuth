import math
import struct
from pathlib import Path


def export(name, screen_width, corner_radius):
    radius = corner_radius - 8
    angle = math.radians(42)
    end_x, end_y = radius * math.sin(angle), radius * math.cos(angle)
    flat = screen_width / 2 - corner_radius
    half_width = math.ceil(flat + end_x + 2)
    height = math.ceil(radius - end_y + 4)
    width = half_width * 2
    center_y = height - 2 - radius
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
            coverage = min(1, max(0, 2.5 - distance))
            data.extend((255, 255, 255, round(255 * coverage)))
    assets = Path(__file__).resolve().parents[2] / 'watch/bandtotp/assets'
    (assets / f'edge-{name}.bin').write_bytes(data)


if __name__ == '__main__':
    export('11', 212, 106)
    export('10pro', 336, 36)
    export('rw6', 432, 103)
