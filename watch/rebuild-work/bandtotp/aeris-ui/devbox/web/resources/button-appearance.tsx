import { Label, Radio, RadioGroup } from '@heroui/react';
import { useEffect, useRef, type ReactNode } from 'react';
import { Smooth } from '../smooth';
import glassImage from '../assets/appearance/round-wide-glass-neutral.bin.lz4?url&inline';
import flatImage from '../assets/appearance/round-wide-normal-neutral.bin.lz4?url&inline';
import glassAccentImage from '../assets/appearance/round-wide-glass-accent.bin.lz4?url&inline';
import flatAccentImage from '../assets/appearance/round-wide-normal-accent.bin.lz4?url&inline';
import settingsImage from '../assets/appearance/round-settings-wide.bin.lz4?url&inline';
import { decodeBitmap, unpackBitmap, type Pixels } from './bitmap';
import { pixelCanvas } from './files';

export type ButtonStyle = 'glass' | 'flat';
export type ButtonTone = 'default' | 'dark' | 'light';
export type ButtonColors = { fill: string; foreground: string; contrast: number };
const appearances = [['glass', '玻璃'], ['flat', '扁平']] as const;
const tones = [['default', '默认配色'], ['dark', '深底浅字'], ['light', '浅底深字']] as const;

function decodeArt(url: string) {
  const encoded = atob(url.slice(url.indexOf(',') + 1));
  const bytes = Uint8Array.from(encoded, (byte) => byte.charCodeAt(0));
  return decodeBitmap(unpackBitmap(bytes));
}

const art = { glass: decodeArt(glassImage), flat: decodeArt(flatImage) };
const accentArt = { glass: decodeArt(glassAccentImage), flat: decodeArt(flatAccentImage) };
const settingsArt = decodeArt(settingsImage);

function channels(hex: string) {
  return [1, 3, 5].map((offset) => Number.parseInt(hex.slice(offset, offset + 2), 16));
}

function tint(pixels: Pixels, color: string, glass = false): Pixels {
  const rgb = channels(color);
  const data = new Uint8ClampedArray(pixels.data);
  // Match the round glass artwork's lightness curve while retaining its alpha.
  const luma = (r: number, g: number, b: number) => 54 * r + 183 * g + 19 * b;
  const reference = luma(29, 134, 243);
  const lightness = luma(rgb[0], rgb[1], rgb[2]);
  const anchor = Math.min(231 * 256, Math.max(24 * 256, lightness));
  const shade = (channel: number, base: number, level: number) => level === base ? channel
    : level < base ? Math.round(channel * level / base)
    : channel + Math.round((255 - channel) * (level - base) / (255 * 256 - base));
  const fill = glass ? rgb.map((channel) => shade(channel, lightness, anchor)) : rgb;
  for (let index = 0; index < data.length; index += 4) {
    if (!data[index + 3]) continue;
    const level = luma(data[index], data[index + 1], data[index + 2]);
    for (let channel = 0; channel < 3; channel++) {
      data[index + channel] = glass ? shade(fill[channel], reference, level) : fill[channel];
    }
  }
  return { width: pixels.width, height: pixels.height, data };
}

function ButtonArt({ pixels, style, fill, foreground }: {
  pixels: Pixels; style?: ButtonStyle; fill?: string; foreground?: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (!canvas.current) return;
    const surface = pixelCanvas(fill ? tint(pixels, fill, style === 'glass') : pixels, canvas.current);
    if (foreground) {
      const icon = pixelCanvas(tint(settingsArt, foreground));
      surface.getContext('2d')?.drawImage(icon,
        Math.floor((surface.width - icon.width) / 2), Math.floor((surface.height - icon.height) / 2));
    }
  }, [pixels, style, fill, foreground]);
  return <canvas ref={canvas} />;
}

function AppearanceOption({ value, label, caption, background, selected, children }: {
  value: string; label: string; caption?: string; background?: string; selected: boolean; children: ReactNode;
}) {
  const stroke = selected
    ? { width: 2, color: 'var(--debug-accent)', opacity: 1 }
    : { width: 1, color: 'var(--debug-divider)', opacity: 1 };
  return <Radio value={value}>
    <Radio.Content>
      <Smooth radius={8} stroke={stroke}>
        <span className="debug-resource-appearance-art" data-selected={selected || undefined} aria-hidden="true">
          <span className="debug-resource-appearance-image" style={{ backgroundColor: background }}>{children}</span>
        </span>
      </Smooth>
      <Label className="debug-resource-choice-label">{label}</Label>
      {caption && <small>{caption}</small>}
    </Radio.Content>
  </Radio>;
}

export function ButtonAppearance({ value, disabled, onChange }: {
  value: ButtonStyle; disabled?: boolean; onChange: (value: ButtonStyle) => void;
}) {
  return <RadioGroup orientation="horizontal" className="debug-resource-appearance" value={value} isDisabled={disabled}
    onChange={(choice) => { if (choice === 'glass' || choice === 'flat') onChange(choice); }}>
    <Label>按钮外观</Label>
    <div className="debug-resource-appearance-options" data-compact="true">
      {appearances.map(([choice, label]) => <AppearanceOption key={choice} value={choice} label={label} selected={choice === value}>
        <ButtonArt pixels={art[choice]} />
      </AppearanceOption>)}
    </div>
  </RadioGroup>;
}

export function AccentButtonAppearance({ value, style, background, colors, disabled, onChange }: {
  value: ButtonTone; style: ButtonStyle; background: string;
  colors?: Record<ButtonTone, ButtonColors>; disabled?: boolean; onChange: (value: ButtonTone) => void;
}) {
  return <RadioGroup orientation="horizontal" className="debug-resource-appearance" value={value} isDisabled={disabled}
    onChange={(choice) => { if (choice === 'default' || choice === 'dark' || choice === 'light') onChange(choice); }}>
    <Label>强调按钮配色</Label>
    <div className="debug-resource-appearance-options">
      {tones.map(([choice, label]) => {
        const pair = colors?.[choice];
        const stockGlass = choice === 'default' && pair?.fill === '#0091FF' && style === 'glass';
        return <AppearanceOption key={choice} value={choice} label={label} selected={choice === value}
          caption={pair && pair.contrast.toFixed(2) + ':1'} background={background}>
          <ButtonArt pixels={accentArt[style]} style={style} fill={stockGlass ? undefined : pair?.fill}
            foreground={pair?.foreground ?? '#D7EEFF'} />
        </AppearanceOption>;
      })}
    </div>
  </RadioGroup>;
}
