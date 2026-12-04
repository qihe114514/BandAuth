import { Button, Label, ListBox, NumberField, Select } from '@heroui/react';
import { CaretRightIcon } from '@phosphor-icons/react/dist/csr/CaretRight';
import { useEffect, useId, useRef, useState, type DependencyList, type ReactNode } from 'react';
import { Smooth } from '../smooth';
import { pixelCanvas } from './files';
import type { Pixels } from './bitmap';

export type InputFile = { name: string; blob: Blob };

export function Action({ children, onPress, primary, disabled, capsule }: {
  children: ReactNode; onPress: () => void; primary?: boolean; disabled?: boolean; capsule?: boolean;
}) {
  const stroke = capsule ? { width: 1, color: 'var(--debug-divider)', opacity: disabled ? .45 : 1 } : undefined;
  return <Smooth radius={capsule ? 'capsule' : 6} stroke={stroke}><Button type="button" variant="ghost" className="debug-resource-action"
    data-primary={primary || undefined} onPress={onPress} isDisabled={disabled}>{children}</Button></Smooth>;
}

export function FilePicker({ label, accept, file, onChange, compact }: {
  label: string; accept: string; file?: InputFile; onChange: (file: InputFile) => void; compact?: boolean;
}) {
  const input = useRef<HTMLInputElement>(null);
  return <div className="debug-resource-file">
    <Action onPress={() => input.current?.click()}>{label}</Action>
    <input ref={input} aria-label={label} type="file" accept={accept} hidden onChange={(event) => {
      const blob = event.currentTarget.files?.[0];
      if (blob) onChange({ name: blob.name, blob });
      event.currentTarget.value = '';
    }} />
    {!compact && <span className="debug-resource-muted" title={file?.name}>{file?.name ?? '未选择文件'}</span>}
  </div>;
}

export function ResourceSelect<T extends string>({ label, value, options, onChange, compact, disabled }: {
  label: string; value: T; options: readonly (readonly [T, string])[]; onChange: (value: T) => void;
  compact?: boolean; disabled?: boolean;
}) {
  return <Select className="debug-resource-field debug-resource-select" aria-label={compact ? label : undefined}
    value={value} isDisabled={disabled} onChange={(key) => {
      const match = options.find(([id]) => id === key);
      if (match) onChange(match[0]);
    }}>
    {!compact && <Label>{label}</Label>}
    <Select.Trigger>
      <Select.Value />
      <Select.Indicator />
    </Select.Trigger>
    <Select.Popover className="debug-resource-popover debug-resource-select-menu">
      <ListBox>{options.map(([id, name]) => <ListBox.Item key={id} id={id} textValue={name}>
        {name}<ListBox.ItemIndicator />
      </ListBox.Item>)}</ListBox>
    </Select.Popover>
  </Select>;
}

export function ResourceNumber({ label, value, min = 1, max, onChange }: {
  label: string; value: number; min?: number; max: number; onChange: (value: number) => void;
}) {
  return <NumberField className="debug-resource-field debug-resource-number" value={value} minValue={min} maxValue={max}
    step={1} isRequired formatOptions={{ useGrouping: false }} onChange={(number) => {
      if (Number.isInteger(number)) onChange(number);
    }}>
    <Label>{label}</Label>
    <NumberField.Group>
      <NumberField.DecrementButton aria-label={'减少' + label} />
      <NumberField.Input />
      <NumberField.IncrementButton aria-label={'增加' + label} />
    </NumberField.Group>
  </NumberField>;
}

export function ResourceDisclosure({ label, children }: { label: string; children: ReactNode }) {
  const [expanded, setExpanded] = useState(false);
  const id = useId();
  return <div className="debug-resource-disclosure">
    <Button variant="ghost" className="debug-resource-disclosure-trigger" aria-expanded={expanded} aria-controls={id}
      onPress={() => setExpanded(!expanded)}><CaretRightIcon size={13} aria-hidden="true" />{label}</Button>
    <div id={id} hidden={!expanded}>{children}</div>
  </div>;
}

export function PixelPreview({ pixels, label }: { pixels: Pixels; label: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => { if (canvas.current) pixelCanvas(pixels, canvas.current); }, [pixels]);
  return <div className="debug-resource-image"><canvas ref={canvas} role="img" aria-label={label} /></div>;
}

export function DetailRows({ fields }: { fields: [string, ReactNode][] }) {
  return <dl className="debug-properties debug-resource-properties">
    {fields.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
  </dl>;
}

export function Message({ children, error }: { children: ReactNode; error?: boolean }) {
  return <p className="debug-resource-muted" data-error={error || undefined} role={error ? 'alert' : 'status'}>{children}</p>;
}

export function useResult<T>(read: (signal: AbortSignal) => Promise<T>, dependencies: DependencyList) {
  const [result, setResult] = useState<{ key: DependencyList; value?: T; error?: string }>();
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    void read(signal).then(
      (value) => { if (!signal.aborted) setResult({ key: dependencies, value }); },
      (error: unknown) => {
        if (!signal.aborted) setResult({ key: dependencies, error: error instanceof Error ? error.message : '无法读取资源。' });
      },
    );
    return () => controller.abort();
  }, dependencies);
  return result?.key.length === dependencies.length && result.key.every((value, index) => Object.is(value, dependencies[index]))
    ? { value: result.value, error: result.error, pending: false }
    : { value: undefined, error: undefined, pending: true };
}
