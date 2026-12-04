import math
import struct
from pathlib import Path


def bitmap_header(width, height):
    return struct.pack("<BB5H", 0x19, 0x10, 0, width, height, width * 4, 0)


def sample_glow(pixels, width, height, x, y):
    scale_x = (213 * 256 + width - 1) // width
    scale_y = (405 * 256 + height - 1) // height
    x = (x + 0.5) * 256 / scale_x - 0.5
    y = (y + 0.5) * 256 / scale_y - 0.5
    left, top = int(x), int(y)
    across, down = x - left, y - top

    def channel(column, row, index):
        return pixels[12 + (row * width + column) * 4 + index]

    return [
        round(
            (1 - down) * ((1 - across) * channel(left, top, index)
                          + across * channel(left + 1, top, index))
            + down * ((1 - across) * channel(left, top + 1, index)
                      + across * channel(left + 1, top + 1, index))
        )
        for index in range(3)
    ]


def export_scroll_fades(destination, glow, glow_width, glow_height):
    inset, width, top, height = 12, 188, 66, 64
    output = bytearray(bitmap_header(width, height * 2))
    for bottom in (False, True):
        for row in range(height):
            progress = row / (height - 1)
            alpha = round(255 * progress * progress * (3 - 2 * progress))
            for column in range(width):
                if bottom:
                    output.extend((0, 0, 0, alpha))
                else:
                    color = sample_glow(glow, glow_width, glow_height, column + inset, row + top)
                    output.extend((*color, 255 - alpha))
    (destination / "about-scroll-fades.bin").write_bytes(output)


def export():
    width, height = 128, 96
    output = bytearray(bitmap_header(width, height))
    rose, amber = (250, 112, 154), (254, 225, 64)
    for row in range(height):
        depth = row / (height - 1)
        for column in range(width):
            across = column / (width - 1)
            blend = (1 - math.cos(math.pi * across)) / 2
            rgb = [round(a + (b - a) * blend) for a, b in zip(rose, amber)]
            intensity = (0.48 + 0.10 * blend) * (1 - depth) ** 1.7
            output.extend((*[round(channel * intensity) for channel in reversed(rgb)], 255))
    destination = Path(__file__).resolve().parents[2] / "watch/bandtotp/assets"
    (destination / "about-glow.bin").write_bytes(output)
    export_scroll_fades(destination, output, width, height)


if __name__ == "__main__":
    export()
