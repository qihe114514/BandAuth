import { ScrollArea } from '@claralight-design/react';
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { downloadBlob } from '../export';
import { Hint } from '../hint';
import { deviceFrameRadius, type DeviceProfile } from '../preview';
import { ScrollPane } from '../scroll-pane';
import { Smooth } from '../smooth';
import { Action, Message, ResourceDisclosure } from './controls';
import { AccentButtonAppearance, ButtonAppearance, type ButtonColors, type ButtonStyle, type ButtonTone } from './button-appearance';
import { ThemeColorControl } from './color-control';

const surfaceFields = [
  ['background', '页面背景', '#000000'],
  ['primary_text', '主文字', '#FFFFFF'],
  ['secondary_text', '次文字', '#AAAAAA'],
] as const;
const paletteFields = [
  ['accent', '主题色', '#0091FF'],
  ['switch', '开关色', '#0AB348'],
  ['success', '成功色', '#32BE61'],
  ['warning', '警告色', '#E2AB21'],
  ['error', '错误色', '#F55438'],
  ['ring', '进度环色', '#FF8400'],
] as const;
const fields = [...surfaceFields, ...paletteFields];
type Color = (typeof fields)[number][0];
type Draft = { style?: ButtonStyle; accentButtonTone?: ButtonTone; colors: Partial<Record<Color, string>> };
type Palette = Record<ButtonTone, ButtonColors> & { tones: number[]; swatches: string[]; text: string; text_contrast: number };
export type RuntimeTheme = { style: ButtonStyle; colors: Draft['colors']; overrides: Draft['colors'] };
export type ProjectTheme = { filename: string; revision: string; style?: unknown; accentButtonTone?: unknown; colors: Draft['colors']; extra?: string };
const emptyDraft: Draft = { colors: {} };
const isColor = (value: unknown): value is string => typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value);
const normalize = (text: string) => text.trim().toUpperCase();

export function ThemeTool({ active, theme, baseline, onSaved, device, scene, build, ready }: {
  active: boolean; theme?: ProjectTheme; baseline?: RuntimeTheme; onSaved: (theme: ProjectTheme) => void;
  device: DeviceProfile; scene?: string; build?: number | null; ready: boolean;
}) {
  const [draft, setDraft] = useState<Draft>(emptyDraft);
  const [applied, setApplied] = useState<Draft>(emptyDraft);
  const [notice, setNotice] = useState('');
  const [saveError, setSaveError] = useState('');
  const [saving, setSaving] = useState(false);
  const [paletteResult, setPalette] = useState<{ input: string; palette?: Palette; error?: string }>();
  const [previewStatus, setPreviewStatus] = useState<{ url: string; error: boolean }>();
  const frame = useRef<HTMLIFrameElement>(null);
  const deviceSlot = useRef<HTMLDivElement>(null);
  const [previewWidth, setPreviewWidth] = useState(0);
  useLayoutEffect(() => {
    const slot = deviceSlot.current;
    if (!slot) return;
    setPreviewWidth(slot.getBoundingClientRect().width);
    const observer = new ResizeObserver(([entry]) => setPreviewWidth(entry.contentRect.width));
    observer.observe(slot);
    return () => observer.disconnect();
  }, [active, ready, device.width, device.height]);
  const previewScale = previewWidth / device.width;
  const frameRadius = deviceFrameRadius(device) * previewScale;
  const configuredStyle = theme?.style === 'flat' || theme?.style === 'glass' ? theme.style : undefined;
  const configuredTone = theme?.accentButtonTone;
  const projectTone = configuredTone === 'default' || configuredTone === 'dark' || configuredTone === 'light' ? configuredTone : undefined;
  const tone = draft.accentButtonTone ?? projectTone;
  const style = configuredStyle ?? baseline?.style ?? 'glass';
  const configured = fields.flatMap(([key]) => {
    const value = theme?.colors[key] ?? baseline?.overrides[key];
    return isColor(value) ? [[key, normalize(value)] as const] : [];
  });
  const baseColors = Object.fromEntries(configured);
  const invalid = Object.values(draft.colors).some((value) => !isColor(normalize(value ?? '')));
  const edited = draft.style !== undefined || draft.accentButtonTone !== undefined || Object.keys(draft.colors).length > 0;
  const colors = fields.flatMap(([key]) => {
    const change = draft.colors[key];
    const color = change === undefined ? baseColors[key] : normalize(change);
    return color ? [`${key} = "${color}"`] : [];
  });
  const toml = '[theme]\nbutton_style = "' + (draft.style ?? style) + '"\n'
    + (tone ? 'accent_button_tone = "' + tone + '"\n' : '')
    + (colors.length ? '\n[theme.colors]\n' + colors.join('\n') + '\n' : '');
  const params = new URLSearchParams({ themePreview: '1', debug: '1', device: device.id });
  if (scene) params.set('scene', scene);
  if (build != null) params.set('workbenchBuild', String(build));
  if (applied.style) params.set('theme_style', applied.style);
  if (applied.accentButtonTone) params.set('theme_accent_button_tone', applied.accentButtonTone);
  for (const [key, value] of Object.entries({ ...baseColors, ...applied.colors })) params.set('theme_' + key, normalize(value).slice(1));
  const previewUrl = '/preview.html?' + params;

  useEffect(() => {
    if (!active || !ready) return;
    function failed(event: MessageEvent) {
      if (event.origin === location.origin && event.source === frame.current?.contentWindow && event.data?.type === 'aeris-debug-error') {
        setPreviewStatus({ url: previewUrl, error: true });
      }
    }
    window.addEventListener('message', failed);
    return () => window.removeEventListener('message', failed);
  }, [active, ready, previewUrl]);

  const paletteInput = JSON.stringify({ style: draft.style ?? style, accentButtonTone: tone,
    colors: Object.fromEntries(Object.entries({ ...baseColors, ...draft.colors }).map(([key, value]) => [key, normalize(value)])) });
  const palette = paletteResult?.input === paletteInput ? paletteResult.palette : undefined;
  const lastPalette = paletteResult?.palette;
  const requestedPalette = useRef<string | undefined>(undefined);
  useEffect(() => {
    requestedPalette.current = invalid ? undefined : paletteInput;
  }, [invalid, paletteInput]);

  useEffect(() => {
    if (!active) return;
    const controller = new AbortController();
    let lastInput: string | undefined;
    let pending = false;

    async function refresh() {
      const input = requestedPalette.current;
      if (!input || input === lastInput || pending) return;
      lastInput = input;
      pending = true;
      try {
        const response = await fetch('/devbox-theme-palette', {
          method: 'POST', signal: controller.signal,
          headers: { 'Content-Type': 'application/json' },
          body: input,
        });
        if (!response.ok) throw new Error('无法生成主题色板。');
        const palette: Palette = await response.json();
        if (!controller.signal.aborted) setPalette({ input, palette });
      } catch {
        if (!controller.signal.aborted) setPalette({ input, error: '无法生成主题色板。' });
      } finally {
        pending = false;
      }
    }

    void refresh();
    const timer = setInterval(() => void refresh(), 80);
    return () => { clearInterval(timer); controller.abort(); };
  }, [active]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(toml);
      setNotice('已复制主题配置。');
    } catch {
      setNotice('无法写入剪贴板，请选择配置文本复制。');
    }
  }

  async function save() {
    if (!theme || invalid || !edited) return;
    setSaving(true);
    setNotice('');
    setSaveError('');
    try {
      const response = await fetch('/devbox-theme', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          revision: theme.revision,
          style: draft.style ?? (configuredStyle === undefined ? style : undefined),
          accentButtonTone: draft.accentButtonTone,
          colors: Object.fromEntries(Object.entries(draft.colors).map(([key, value]) => [key, normalize(value)])),
        }),
      });
      const result: { theme?: ProjectTheme; changed?: boolean; error?: string } = await response.json().catch(() => ({}));
      if (result.theme) onSaved(result.theme);
      if (!response.ok) throw new Error(result.error ?? '无法保存主题配置。');
      setApplied(draft);
      setDraft(emptyDraft);
      setPreviewStatus(undefined);
      setNotice(result.changed ? '已保存到 ' + theme.filename + '，已请求重新构建。' : '项目已使用这套主题。');
    } catch (error) {
      setSaveError(error instanceof Error ? error.message : '无法保存主题配置。');
    } finally {
      setSaving(false);
    }
  }

  const pageColor = draft.colors.background ?? baseColors.background ?? baseline?.colors.background ?? '#000000';
  const accent = draft.colors.accent ?? baseColors.accent ?? baseline?.colors.accent ?? paletteFields[0][2];

  function colorFields() {
    const textColor = draft.colors.primary_text ?? baseColors.primary_text ?? baseline?.colors.primary_text ?? '#FFFFFF';
    return [...paletteFields, ...surfaceFields].map(([key, label, fallback]) => <ThemeColorControl key={key} label={label} disabled={saving}
      value={draft.colors[key] ?? baseColors[key] ?? baseline?.colors[key] ?? fallback}
      reference={key === 'background' ? textColor : pageColor} referenceLabel={key === 'background' ? '主文字' : '页面背景'}
      preview={key === 'accent' && <div className="debug-theme-picker-preview" aria-busy={!palette}>
        <span>强调色色板</span>
        {lastPalette && <ThemeSwatches palette={lastPalette} />}
      </div>}
      onChange={(color) => {
        setDraft((current) => ({ ...current, colors: { ...current.colors, [key]: color } }));
        setNotice('');
        setSaveError('');
      }} />);
  }

  return <section className="debug-theme-tool" aria-label="主题生成" hidden={!active}>
    <section className="debug-panel-surface debug-theme-preview" aria-label="设备预览">
      <header className="debug-panel-toolbar debug-theme-preview-toolbar">
        <h2>设备预览</h2><span>{device.name}</span>
      </header>
      <div className="debug-theme-stage">
        {!ready && <Message>设备预览将在应用构建后可用。</Message>}
        {active && ready && <>
          <div className="debug-resource-device-slot" ref={deviceSlot}
            style={{ '--debug-theme-device-ratio': device.width / device.height } as CSSProperties}>
            <Smooth radius={frameRadius} stroke={device.shape === 'rectangle'
              ? { width: previewScale, color: '#ffffff', opacity: 0.5 } : undefined}>
              <div className="debug-resource-device" data-shape={device.shape} style={{ borderRadius: frameRadius }}>
                <iframe key={previewUrl} ref={frame} src={previewUrl} title="主题设备预览" onLoad={(event) => {
                  if (!event.currentTarget.contentDocument?.getElementById('gallery')) setPreviewStatus({ url: previewUrl, error: true });
                }} />
              </div>
            </Smooth>
          </div>
          {previewStatus?.url === previewUrl && previewStatus.error &&
            <div className="debug-theme-preview-error"><Message error>无法加载主题设备预览。</Message></div>}
        </>}
      </div>
    </section>
    <div className="debug-panel-surface debug-theme-options">
      <ScrollPane className="debug-resource-tool" viewport={{ role: 'region', 'aria-label': '主题选项' }}>
        <div className="debug-resource-section">
          <fieldset className="debug-resource-colors">
            <legend>组件配色</legend>
            <ScrollArea orientation="horizontal" edge="blur" radius="none"
              wrapperClassName="debug-resource-color-scroll-wrap" className="debug-resource-color-scroll"
              contentClassName="debug-resource-color-row">
              {colorFields()}
            </ScrollArea>
          </fieldset>
          {invalid && <Message error>色值请输入 #RRGGBB。</Message>}
          <ButtonAppearance value={draft.style ?? style} disabled={saving} onChange={(chosen) => {
            setDraft((current) => ({ ...current, style: chosen }));
            setNotice('');
            setSaveError('');
          }} />
          <section className="debug-theme-accent">
            <AccentButtonAppearance value={tone ?? (normalize(accent) === paletteFields[0][2] ? 'default' : 'dark')}
              style={draft.style ?? style} background={pageColor}
              colors={lastPalette} disabled={saving} onChange={(chosen) => {
                setDraft((current) => ({ ...current, accentButtonTone: chosen }));
                setNotice('');
                setSaveError('');
              }} />
          </section>
          {lastPalette && <section className="debug-theme-palette" aria-label="HCT 强调色色板" aria-busy={!palette}>
            <h3>强调色色板</h3>
            <ThemeSwatches palette={lastPalette} />
            <p className="debug-theme-text-sample" style={{ backgroundColor: pageColor, color: lastPalette.text }}>
              <span>强调文字</span>
              <span className="debug-theme-text-contrast">{lastPalette.text_contrast.toFixed(2)}:1</span>
            </p>
          </section>}
          {!invalid && paletteResult?.input === paletteInput && paletteResult.error && <Message error>{paletteResult.error}</Message>}
          <h2>配置导出</h2>
          <p className="debug-resource-muted">项目配置 · {theme?.filename ?? 'aeris.config.toml'}</p>
          <pre tabIndex={0} className="debug-resource-toml" aria-label="主题 TOML 配置">{invalid ? '' : toml}</pre>
          <div className="debug-resource-actions">
            <Action disabled={invalid} onPress={() => void copy()}>复制配置</Action>
            <Action disabled={invalid} onPress={() => downloadBlob(new Blob([toml], { type: 'text/plain;charset=utf-8' }), 'aeris-theme.toml')}>下载 TOML</Action>
          </div>
          {theme?.extra && <ResourceDisclosure label="项目的其他主题配置">
            <pre className="debug-resource-toml">{theme.extra}</pre>
          </ResourceDisclosure>}
        </div>
      </ScrollPane>
      <footer className="debug-theme-action-tray">
        {notice && <Message>{notice}</Message>}
        {saveError && <Message error>{saveError}</Message>}
        <div className="debug-resource-actions debug-theme-actions">
          <Action capsule primary disabled={!theme || invalid || !edited || saving} onPress={() => void save()}>
            {saving ? '正在保存…' : '应用到项目'}
          </Action>
          <Action capsule disabled={invalid || !ready || saving} onPress={() => { setApplied(draft); setPreviewStatus(undefined); }}>应用到预览</Action>
          <Action capsule disabled={saving} onPress={() => {
            setDraft(emptyDraft);
            setApplied(emptyDraft);
            setNotice('');
            setSaveError('');
            setPreviewStatus(undefined);
          }}>恢复项目主题</Action>
        </div>
      </footer>
    </div>
  </section>;
}

function ThemeSwatches({ palette }: { palette: Palette }) {
  return <ul className="debug-theme-swatches" aria-label="HCT 明度色阶">
    {palette.swatches.map((color, index) => <li key={palette.tones[index]}>
      <Hint label={color} className="debug-theme-swatch-hint">
        <span className="debug-theme-swatch" style={{ backgroundColor: color }} tabIndex={0}
          role="img" aria-label={color} />
      </Hint>
    </li>)}
  </ul>;
}
