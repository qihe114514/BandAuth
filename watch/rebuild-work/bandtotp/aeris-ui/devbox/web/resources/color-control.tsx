import { Button, ColorArea, ColorField, ColorPicker, ColorSlider, ColorSwatch, Input, Label } from '@heroui/react';
import { CheckIcon } from '@phosphor-icons/react/dist/csr/Check';
import { XIcon } from '@phosphor-icons/react/dist/csr/X';
import { useId, useMemo, useState, type ComponentProps, type ReactNode } from 'react';
import { Hint } from '../hint';
import { contrastContours, contrastRatio, hueOf } from './contrast';

type PickerColor = Parameters<NonNullable<ComponentProps<typeof ColorPicker>['onChange']>>[0];

const channelFormats = {
  rgb: [['red', 'R'], ['green', 'G'], ['blue', 'B']],
  hsl: [['hue', 'H'], ['saturation', 'S'], ['lightness', 'L']],
  hsb: [['hue', 'H'], ['saturation', 'S'], ['brightness', 'B']],
} as const;
type Format = 'hex' | keyof typeof channelFormats;

function ContrastCurve({ hue, reference, threshold }: { hue: number; reference: string; threshold: number }) {
  const pattern = useId();
  const paths = useMemo(() => {
    const { dark, light } = contrastContours(hue, reference, threshold);
    const points = (curve: number[]) => curve.map((y, x) => `${x},${y.toFixed(2)}`);
    const bottom = points(dark), top = points(light);
    return {
      fill: 'M' + top.join('L') + 'L' + bottom.slice().reverse().join('L') + 'Z',
      edges: [
        light.some((point) => point > 0) ? 'M' + top.join('L') : '',
        dark.some((point) => point < 100) ? 'M' + points(dark).join('L') : '',
      ].join(' '),
    };
  }, [hue, reference, threshold]);

  return <svg className="debug-resource-contrast-curve" aria-hidden="true" viewBox="0 0 100 100" preserveAspectRatio="none">
    <defs>
      <pattern id={pattern} width="3.2" height="3.2" patternUnits="userSpaceOnUse">
        <circle cx="1.6" cy="1.6" r=".45" />
      </pattern>
    </defs>
    <path fill={`url(#${pattern})`} d={paths.fill} />
    <path className="debug-resource-contrast-outline" d={paths.edges} />
    <path className="debug-resource-contrast-edge" d={paths.edges} />
  </svg>;
}

// Uses the same HeroUI picker controls as the Aeris UI documentation previews.
export function ThemeColorControl({ label, value, reference, referenceLabel, disabled, preview, onChange }: {
  label: string; value: string; reference: string; referenceLabel: string; disabled?: boolean; preview?: ReactNode; onChange: (hex: string) => void;
}) {
  const id = useId();
  const [remembered, setRemembered] = useState<PickerColor>();
  const [format, setFormat] = useState<Format>('hex');
  const [level, setLevel] = useState<'AA' | 'AAA'>('AA');
  const pickerColor = remembered?.toString('hex').toUpperCase() === value ? remembered : undefined;
  const hue = pickerColor?.toFormat('hsb').getChannelValue('hue') ?? hueOf(value);
  const ratio = contrastRatio(value, reference);
  const threshold = level === 'AA' ? 4.5 : 7;
  const meetsContrast = ratio >= threshold;
  const StatusIcon = meetsContrast ? CheckIcon : XIcon;

  return <div className="debug-resource-color">
    <ColorPicker value={pickerColor ?? value} onChange={(color) => {
      setRemembered(color);
      onChange(color.toString('hex').toUpperCase());
    }}>
      <Hint label={value} className="debug-theme-swatch-hint debug-theme-color-hint" hidden={disabled}>
        <ColorPicker.Trigger isDisabled={disabled} aria-label={label + ' ' + value} className="debug-resource-color-trigger">
          <ColorSwatch className="debug-resource-color-swatch" aria-hidden="true" />
          <span id={id} className="debug-resource-choice-label">{label}</span>
        </ColorPicker.Trigger>
      </Hint>
      <ColorPicker.Popover aria-labelledby={id} placement="top" offset={8}
        className="debug-resource-popover debug-resource-picker">
        <div className="debug-resource-contrast">
          <span className="debug-resource-contrast-pair" aria-hidden="true"
            style={{ background: `linear-gradient(135deg, ${value} 50%, ${reference} 50%)` }} />
          <span role="status" className="debug-resource-contrast-ratio"
            aria-label={`对比度 ${ratio.toFixed(2)} 比 1，${meetsContrast ? '达到' : '未达到'} ${level}`}>
            {ratio.toFixed(2)}<small> : 1</small>
          </span>
          <span className="debug-resource-contrast-status" aria-hidden="true"><StatusIcon size={14} /></span>
          <div className="debug-resource-contrast-level" role="group" aria-label="对比度等级">
            {(['AA', 'AAA'] as const).map((option) => <Button key={option} variant="ghost"
              aria-pressed={level === option} onPress={() => setLevel(option)}>{option}</Button>)}
          </div>
        </div>
        <ColorArea aria-label="饱和度和明度" aria-describedby={`${id}-contrast`} colorSpace="hsb" xChannel="saturation" yChannel="brightness">
          <ContrastCurve hue={hue} reference={reference} threshold={threshold} />
          <ColorArea.Thumb />
        </ColorArea>
        <ColorSlider aria-label="色相" channel="hue" colorSpace="hsb">
          <ColorSlider.Track><ColorSlider.Thumb /></ColorSlider.Track>
        </ColorSlider>
        <label className="debug-resource-color-format">
          <span>颜色格式</span>
          <select value={format} onChange={(event) => setFormat(event.target.value as Format)}>
            <option value="hex">HEX</option>
            <option value="rgb">RGB</option>
            <option value="hsl">HSL</option>
            <option value="hsb">HSB</option>
          </select>
        </label>
        {format === 'hex' ? <ColorField key="hex" className="debug-resource-field">
          <Label>十六进制颜色</Label><Input />
        </ColorField> : <div className="debug-resource-color-channels" role="group" aria-label={format.toUpperCase()}>
          {channelFormats[format].map(([channel, title]) =>
            <ColorField key={format + channel} channel={channel} colorSpace={format} className="debug-resource-field">
              <Label>{title}</Label><Input />
            </ColorField>)}
        </div>}
        {preview}
        <p className="debug-resource-muted" id={`${id}-contrast`}>
          相对{referenceLabel} {reference} · 点阵区域低于 {threshold}:1
        </p>
      </ColorPicker.Popover>
    </ColorPicker>
  </div>;
}
