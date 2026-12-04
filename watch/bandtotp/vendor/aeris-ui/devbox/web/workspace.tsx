import { Button, Popover } from '@heroui/react';
import { ArrowClockwiseIcon } from '@phosphor-icons/react/dist/csr/ArrowClockwise';
import { BroomIcon } from '@phosphor-icons/react/dist/csr/Broom';
import { CameraPlusIcon } from '@phosphor-icons/react/dist/csr/CameraPlus';
import { CaretDownIcon } from '@phosphor-icons/react/dist/csr/CaretDown';
import { CheckIcon } from '@phosphor-icons/react/dist/csr/Check';
import { CircleIcon } from '@phosphor-icons/react/dist/csr/Circle';
import { CodeBlockIcon } from '@phosphor-icons/react/dist/csr/CodeBlock';
import { CommandIcon } from '@phosphor-icons/react/dist/csr/Command';
import { FadersIcon } from '@phosphor-icons/react/dist/csr/Faders';
import { HammerIcon } from '@phosphor-icons/react/dist/csr/Hammer';
import { LinkIcon } from '@phosphor-icons/react/dist/csr/Link';
import { ProhibitInsetIcon } from '@phosphor-icons/react/dist/csr/ProhibitInset';
import { RectangleIcon } from '@phosphor-icons/react/dist/csr/Rectangle';
import { RectangleDashedIcon } from '@phosphor-icons/react/dist/csr/RectangleDashed';
import { RulerIcon } from '@phosphor-icons/react/dist/csr/Ruler';
import { SidebarSimpleIcon } from '@phosphor-icons/react/dist/csr/SidebarSimple';
import { WarningDiamondIcon } from '@phosphor-icons/react/dist/csr/WarningDiamond';
import { TerminalWindowIcon } from '@phosphor-icons/react/dist/csr/TerminalWindow';
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode } from 'react';
import Scritto from '@scritto/react';
import { Inspector } from './inspector';
import { DevToolsTabs } from './devtools-tabs';
import { BoxHighlight, ElementCard } from './element-overlay';
import { LayoutLens, LayoutSelection, layoutAreaForDevice, useLayoutModifier, type Point as LayoutPoint, type Rect as LayoutRect } from './layout-lens';
import { buildLayerGeometry, LayerHighlight, LayersPanel } from './layers';
import { PerformancePanel } from './performance-panel';
import { Console, logLevel, type Log } from './console';
import { Sources } from './sources';
import { ErrorOverlay } from './error-overlay';
import { GlassSurface } from './glass';
import { useBackendConnection } from './backend-connection';
import { emptyDiagnostics, filePosition, issueText, type CodeLine, type Diagnostic, type Diagnostics, type DiagnosticProject,
  type IssueTab, type SourceRoot, type SourceTarget } from './diagnostics';
import { ResourcesPanel } from './resources-panel';
import { Smooth, popoverStroke } from './smooth';
import { useCanvasViewport } from './canvas-viewport';
import { CanvasZoom } from './canvas-zoom';
import { Hint } from './hint';
import { defaultDevice, deviceFrameRadius, pickNode, type DeviceProfile, type PreviewWindow, type Snapshot } from './preview';
import { usePreviewReload } from './preview-reload';
import { ScrollPane } from './scroll-pane';
import logo from './assets/VerisDevBox.svg';
import picker from './assets/PaperPlaneTilt.svg';
import recordFull from './assets/RecordFull.svg';
import recordArea from './assets/RecordArea.svg';
import { downloadBlob, encodeAnimatedWebp, encodeGif, encodeScreenshot, type RecordedFrame } from './export';
import './workspace.css';

const views = ['元素', '控制台', '源代码', '资源', '性能', '图层'] as const;
const copyPromptLabels = { idle: '复制提示词', copying: '复制中…', copied: '已复制', failed: '复制失败' };

function BuildActionLabel({ value, labels }: { value: string; labels: string[] }) {
  const current = useRef<HTMLSpanElement>(null);
  const [labelWidth, setLabelWidth] = useState(0);
  useLayoutEffect(() => {
    const label = current.current;
    if (!label) return;
    const measure = () => setLabelWidth(label.getBoundingClientRect().width);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(label);
    return () => observer.disconnect();
  }, [value]);
  return <span className="debug-update-action-label" style={{ width: labelWidth }}>
    {labels.map((label) => <span key={label} data-current={label === value}
      ref={label === value ? current : undefined}
      aria-hidden={label !== value}>{label}</span>)}
  </span>;
}
type View = typeof views[number];
type Status = 'ready' | 'building' | 'failed';
type UpdateState = Exclude<Status, 'ready'> | 'restoring' | 'restore-failed' | 'runtime-failed';
type Refresh = boolean | 'all';
type BuildSnapshot = { serverSessionId: string; buildId: number; status: Status; publishedBuildId: number | null;
  publishedRefresh: Refresh; diagnostics: Diagnostics; diagnosticProject: DiagnosticProject; sourceRoots: SourceRoot[] };
type RuntimeIssue = Diagnostic & { url: string };
type Project = BuildSnapshot & {
  title: string;
  scenes: { id: string; title: string }[];
  devices?: DeviceProfile[];
  workbenchHmr?: boolean;
  hasPreview: boolean;
  hotReload: boolean;
  autoRefresh: boolean;
  publishedBuildId: number | null;
  logs: Omit<Log, 'source'>[];
  demo?: boolean;
  app?: { id?: string; module?: string; version?: string; versionCode?: number; abi?: string; package?: string; targets?: string[] };
  tools?: {
    devbox?: string;
    lvgl?: string;
    emscripten?: string;
    dependencies?: { name: string; version: string; revision?: string; local: boolean }[];
  };
};
type SessionSetting = 'cli' | 'mcp' | 'hotReload' | 'autoRefresh';
type SessionSettings = Record<SessionSetting, boolean> & { revision: number; cliSession?: string; mcpConfig?: object };

function PreviewDetails({ title, children }: { title: string; children: ReactNode }) {
  return <details className="debug-preview-info">
    <summary><span>{title}</span><CaretDownIcon size={12} aria-hidden="true" /></summary>
    <div className="debug-preview-info-body">{children}</div>
  </details>;
}

function PreviewInfoRows({ rows }: { rows: readonly (readonly [string, ReactNode])[] }) {
  return <dl>{rows.map(([label, value], index) =>
    <div key={`${label}-${index}`}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>;
}

function PreviewInfo({ project, scene, device, height, zoom, status, sessionSettings }: {
  project?: Project;
  scene?: string;
  device: DeviceProfile;
  height: number;
  zoom: number;
  status: Status;
  sessionSettings?: SessionSettings;
}) {
  const { app, tools, demo } = project ?? {};
  const cliSession = sessionSettings?.cliSession;
  const mcpConfig = sessionSettings?.mcpConfig;
  const displayedMcpConfig = mcpConfig && JSON.stringify(mcpConfig, (key, value) =>
    key === 'Authorization' ? 'Bearer ••••••••' : value, 2);
  const dependencies = Object.entries({
    'canopus-runtime': 'Canopus Runtime', 'canopus-abi': 'Canopus ABI crate', 'aeris-ui': 'AerisUI',
  }).flatMap<readonly [string, ReactNode]>(([name, label]) => {
    const matches = tools?.dependencies?.filter((item) => item.name === name) ?? [];
    return matches.length ? matches.map(({ version, revision, local }) => [
      label, <span title={revision}>{version}{revision ? ` · ${revision.slice(0, 8)}` : local ? ' · 本地' : ''}</span>,
    ] as const) : [[label, '—'] as const];
  });
  const groups: { title: string; rows: (readonly [string, ReactNode])[] }[] = [
    { title: '设备', rows: [
      ['机型', device.name],
      ['屏幕分辨率', `${device.width} × ${device.height} px`],
      ...(height === device.height ? [] : [['预览区域', `${device.width} × ${height} px`] as const]),
      ['画布缩放', `${zoom.toFixed(1)}%`],
    ] },
    { title: '应用', rows: [
      ['名称', project?.title ?? '等待项目加载'],
      ...(scene ? [['场景', scene] as const] : []),
      ...(demo ? [['运行模式', 'Gallery Demo'] as const] : []),
      ['应用 ID', app?.id ?? '—'],
      ...(app?.module && app.module !== app.id ? [['模块 ID', app.module] as const] : []),
      ['应用版本', app?.version ?? '—'],
      ...(app?.versionCode !== undefined ? [['构建编号', app.versionCode] as const] : []),
      ...(app?.package ? [['Cargo 包', app.package] as const] : []),
      ...(app?.targets?.length ? [['声明的设备目标', app.targets.join('、')] as const] : []),
      ['构建状态', { ready: '就绪', building: '构建中', failed: '构建失败' }[status]],
    ] },
  ];
  const toolRows: (readonly [string, ReactNode])[] = [
    ['DevBox', tools?.devbox ?? '—'],
    ...dependencies,
    ...(app?.abi ? [['应用 ABI 版本', app.abi] as const] : []),
    ['渲染引擎', `LVGL${tools?.lvgl ? ` ${tools.lvgl}` : ''}`],
    ['运行目标', 'wasm32-unknown-emscripten'],
    ['Emscripten', tools?.emscripten ?? '—'],
  ];
  return <>
    <PreviewDetails title="设备、应用与版本">
      {groups.map(({ title, rows }) => <section key={title}>
        <h2>{title}</h2>
        <PreviewInfoRows rows={rows} />
      </section>)}
    </PreviewDetails>
    <PreviewDetails title="工具链">
      <PreviewInfoRows rows={toolRows} />
    </PreviewDetails>
    {cliSession && <PreviewDetails title="Agent CLI 会话路径">
      <pre className="debug-preview-connection">{cliSession}</pre>
    </PreviewDetails>}
    {displayedMcpConfig && <PreviewDetails title="MCP 配置">
      <pre className="debug-preview-connection">{displayedMcpConfig}</pre>
    </PreviewDetails>}
  </>;
}

const previewSwitches = [
  { kind: 'hotReload', label: '热重载', icon: HammerIcon },
  { kind: 'autoRefresh', label: '保存后自动刷新', icon: ArrowClockwiseIcon },
  { kind: 'cli', label: 'Agent CLI', icon: TerminalWindowIcon, copy: '复制会话路径' },
  { kind: 'mcp', label: 'MCP', icon: LinkIcon, copy: '复制 MCP 配置' },
] as const;
const EMPTY_SNAPSHOT: Snapshot = { height: 480, nodes: [], frameTime: 0, memoryBytes: 0 };
const RULER_STEP = 10;
const RULER_LABEL = 50;
const RULER_EDGE = 40;
const INSPECTOR_MIN = 278;
const INSPECTOR_PULL = 14;
const placements = ['left', 'right', 'bottom'] as const;
const narrowInspectorQuery = '(max-width: 760px)';
type Placement = typeof placements[number];
const placementLabels: Record<Placement, string> = { left: '左侧', right: '右侧', bottom: '下侧' };

function PlacementIcon({ placement }: { placement: Placement }) {
  return <SidebarSimpleIcon className="debug-placement-icon" data-placement={placement} size={16} aria-hidden="true" />;
}

type CaptureMode = 'screen-shot' | 'area-shot' | 'screen-video' | 'area-video';
type CaptureFormat = 'mp4' | 'webp' | 'gif';
type ScreenshotFormat = 'png' | 'webp' | 'jpg';
type CaptureRect = { x: number; y: number; width: number; height: number };
type RecordingSession = {
  mode: 'screen' | 'area';
  format: CaptureFormat;
  fps: number;
  cursor: boolean;
  region: CaptureRect;
  startedAt: number;
  frames: RecordedFrame[];
  pending: number;
  canvas: HTMLCanvasElement;
  recorder?: MediaRecorder;
  chunks: Blob[];
  sampleTimer?: number;
  drawFrame?: number;
  autoStop?: number;
  cancelled: boolean;
};
const captureModes: Record<CaptureMode, { title: string; action: string }> = {
  'screen-shot': { title: '全屏截图', action: '开始截图' },
  'area-shot': { title: '区域截图', action: '开始截图' },
  'screen-video': { title: '全屏录屏', action: '开始录制' },
  'area-video': { title: '区域录屏', action: '开始录制' },
};
const captureOrder: CaptureMode[] = ['screen-shot', 'area-shot', 'screen-video', 'area-video'];
const captureFormats: CaptureFormat[] = ['mp4', 'webp', 'gif'];
const screenshotFormats: ScreenshotFormat[] = ['png', 'webp', 'jpg'];
const imageTypes: Record<ScreenshotFormat, string> = { png: 'image/png', webp: 'image/webp', jpg: 'image/jpeg' };
const captureRates = [60, 30, 15];

function effectiveFps(format: CaptureFormat, fps: number) {
  return format === 'mp4' ? fps : Math.min(fps, format === 'gif' ? 12 : 24);
}

function inspectorLimit() {
  return Math.max(INSPECTOR_MIN, Math.min(window.innerWidth - 420, 1000));
}

function initialInspectorWidth() {
  const stored = Number(localStorage.getItem('aeris-debug-inspector-width'));
  const preferred = Number.isFinite(stored) && stored >= INSPECTOR_MIN ? stored : Math.round(window.innerWidth * 0.36);
  return Math.min(Math.max(preferred, INSPECTOR_MIN), inspectorLimit());
}

function formatDuration(milliseconds: number) {
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
}

function CaptureModeButton({ mode, selected, onSelect, onHover }: {
  mode: CaptureMode;
  selected: boolean;
  onSelect: () => void;
  onHover: (mode?: CaptureMode) => void;
}) {
  return <Smooth radius={12}><button type="button" className="debug-capture-mode" aria-pressed={selected} aria-label={captureModes[mode].title}
    onMouseEnter={() => onHover(mode)} onMouseLeave={() => onHover(undefined)}
    onFocus={() => onHover(mode)} onBlur={() => onHover(undefined)} onClick={onSelect}>
    {mode === 'screen-shot' ? <RectangleIcon className="debug-capture-icon" size={24} aria-hidden="true" />
      : mode === 'area-shot' ? <RectangleDashedIcon className="debug-capture-icon" size={24} aria-hidden="true" />
      : <img className="debug-capture-icon" src={mode === 'screen-video' ? recordFull : recordArea} alt="" />}
  </button></Smooth>;
}

function Ruler({ axis, size, cursor }: { axis: 'x' | 'y'; size: number; cursor?: number }) {
  const ticks = Array.from({ length: Math.floor(size / RULER_STEP) + 1 }, (_, index) => index * RULER_STEP);
  const place = (value: number) => axis === 'x' ? { left: value / size * 100 + '%' } : { top: value / size * 100 + '%' };
  const edge = cursor === undefined ? undefined : cursor < RULER_EDGE ? 'start' : cursor > size - RULER_EDGE ? 'end' : 'center';
  return <div className="debug-ruler" data-axis={axis} aria-hidden="true">
    {ticks.map((value) => <span key={value} className="debug-ruler-tick" data-major={value % RULER_LABEL === 0} style={place(value)}>
      {value > 0 && value % RULER_LABEL === 0 && value < size - RULER_EDGE
        && (cursor === undefined || Math.abs(value - cursor) >= RULER_EDGE / 2) && <em>{value}</em>}
    </span>)}
    {cursor !== undefined && <>
      <span className="debug-ruler-cursor" style={place(cursor)} />
      <Smooth radius={2}><span className="debug-ruler-value" data-edge={edge} style={place(cursor)}>{Math.round(cursor)}</span></Smooth>
    </>}
    {(cursor === undefined || cursor < size - RULER_EDGE) && <Smooth radius={2}><span className="debug-ruler-size">{Math.round(size)}</span></Smooth>}
  </div>;
}

export function Component() {
  const [project, setProject] = useState<Project>();
  const [projectError, setProjectError] = useState(false);
  const [initialScene] = useState(() => new URLSearchParams(location.search).get('scene'));
  const [deviceId, setDeviceId] = useState<string>();
  const [scenes, setScenes] = useState<Record<string, string>>({});
  const devices = project?.devices ?? [defaultDevice];
  const device = devices.find(({ id }) => id === deviceId) ?? devices[0];
  const { width } = device;
  const sceneFor = (id: string) => project?.scenes.find((item) => item.id === (scenes[id] ?? initialScene)) ?? project?.scenes[0];
  const [hasPreview, setHasPreview] = useState(false);
  const [sourceRevision, setSourceRevision] = useState(0);
  const [deviceSnapshots, setDeviceSnapshots] = useState<Record<string, { url: string; snapshot: Snapshot; layersInspected: boolean }>>({});
  const [deviceCrops, setDeviceCrops] = useState<Record<string, { url: string; height: number }>>({});
  const [previewRefresh, setPreviewRefresh] = useState<{ build: number; all: boolean } | null>(null);
  const [status, setStatus] = useState<Status>('ready');
  const [diagnostics, setDiagnostics] = useState(emptyDiagnostics);
  const [diagnosticProject, setDiagnosticProject] = useState<DiagnosticProject>();
  const [sourceRoots, setSourceRoots] = useState<SourceRoot[]>([]);
  const [runtimeIssues, setRuntimeIssues] = useState<Record<string, RuntimeIssue[]>>({});
  const [overlay, setOverlay] = useState<'build' | 'manual'>();
  const [selectedTab, setOverlayTab] = useState<IssueTab>('errors');
  const [indices, setIndices] = useState({ errors: 0, warnings: 0 });
  const [sourceTarget, setSourceTarget] = useState<SourceTarget>();
  const overlayTrigger = useRef<HTMLElement | null>(null);
  const sourceOnClose = useRef(false);
  const overlayWasOpen = useRef(false);
  const shownFailure = useRef('');
  const lastRuntimeId = useRef(0);
  const latestBuild = useRef<BuildSnapshot>(undefined);
  const projectLoader = useRef<(signal: AbortSignal, initial?: boolean, recovering?: boolean) => Promise<boolean>>(async () => false);
  const networkFailure = useRef(() => {});

  const [allLogs, setLogs] = useState<Log[]>([]);
  const logs = useMemo(() => allLogs.filter((entry) => !entry.device || entry.device === device.id), [allLogs, device.id]);
  const [notice, setNotice] = useState('');
  const [view, setView] = useState<View>('元素');
  const [inspectorOpen, setInspectorOpen] = useState(true);
  const [picking, setPicking] = useState(false);
  const [scenesOpen, setScenesOpen] = useState(false);
  const [ruler, setRuler] = useState(false);
  const [selectedId, select] = useState<number>();
  const [layerSelection, setLayerSelection] = useState<{ url: string; id: number }>();
  const [canvasSelection, setCanvasSelection] = useState<number>();
  const [hoverId, hover] = useState<number>();
  const [measure, setMeasure] = useState<{ x: number; y: number }>();
  const [frameReady, setFrameReady] = useState(0);
  const [preferredPlacement, setPlacement] = useState<Placement>(() => {
    const saved = localStorage.getItem('aeris-debug-inspector-placement');
    return saved === 'left' || saved === 'bottom' ? saved : 'right';
  });
  const [narrowInspector, setNarrowInspector] = useState(() => matchMedia(narrowInspectorQuery).matches);
  const placement = narrowInspector ? 'bottom' : preferredPlacement;
  const [inspectorWidth, setInspectorWidth] = useState(initialInspectorWidth);
  const [resizing, setResizing] = useState(false);
  const [dockOpen, setDockOpen] = useState(false);
  const [copyKind, setCopyKind] = useState<'prompt' | 'issue'>('prompt');
  const [copyState, setCopyState] = useState<'idle' | 'copying' | 'copied' | 'failed'>('idle');
  const [compactStatus, setCompactStatus] = useState(false);
  const [captureOpen, setCaptureOpen] = useState(false);
  const [captureMode, setCaptureMode] = useState<CaptureMode>('screen-video');
  const [captureHover, setCaptureHover] = useState<CaptureMode>();
  const [captureFormat, setCaptureFormat] = useState<CaptureFormat>('mp4');
  const [screenshotFormat, setScreenshotFormat] = useState<ScreenshotFormat>('png');
  const [captureRate, setCaptureRate] = useState(60);
  const [captureCursor, setCaptureCursor] = useState(true);
  const [captureSettings, setCaptureSettings] = useState(false);
  const [controlsOpen, setControlsOpen] = useState(false);
  const [sessionSettings, setSessionSettings] = useState<SessionSettings>();
  const [settingsUpdating, setSettingsUpdating] = useState(false);
  const [buildRequest, setBuildRequest] = useState(false);
  const [areaMode, setAreaMode] = useState<'shot' | 'video'>();
  const [area, setArea] = useState<CaptureRect>();
  const [recording, setRecording] = useState<{ mode: 'screen' | 'area'; format: CaptureFormat; startedAt: number }>();
  const [recordTime, setRecordTime] = useState(0);
  const [pill, setPill] = useState<'idle' | 'recording' | 'exporting' | 'saved'>('idle');
  const [savedLabel, setSavedLabel] = useState('');
  const [exportProgress, setExportProgress] = useState(0);
  const [captureNotice, setCaptureNotice] = useState('');
  const restored = useRef(true);
  const copyTimer = useRef<number>(undefined);
  const statusRef = useRef<HTMLDivElement>(null);
  const session = useRef<RecordingSession | undefined>(undefined);
  const areaStart = useRef<{ x: number; y: number } | undefined>(undefined);
  const pointer = useRef<{ x: number; y: number } | undefined>(undefined);
  const noticeTimer = useRef<number>(undefined);
  const savedTimer = useRef<number>(undefined);
  const stage = useRef<HTMLDivElement>(null);
  const preview = useRef<HTMLIFrameElement>(null);
  const frames = useRef(new Map<string, HTMLIFrameElement>());
  function confirmPreview(id: string, url: string | null) {
    if (!url) return;
    setRuntimeIssues((previous) => {
      const issues = previous[id];
      if (!issues?.some((issue) => issue.url !== url)) return previous;
      return { ...previous, [id]: issues.filter((issue) => issue.url === url) };
    });
  }

  const reloader = usePreviewReload((id, frame) => {
    confirmPreview(id, frame.getAttribute('src'));
    const height = Number(frame.contentDocument?.getElementById('viewport')?.dataset.cropHeight);
    const url = frame.getAttribute('src');
    if (url && height > 0) setDeviceCrops((previous) => ({ ...previous, [id]: { url, height } }));
    setFrameReady((value) => value + 1);
  });
  const slot = reloader.slots[device.id];
  const scene = project?.scenes.find(({ id }) => id === slot?.active.scene) ?? sceneFor(device.id);
  const activateDevice = useRef<(id: string) => void>(() => {});
  activateDevice.current = changeDevice;
  const hotReload = sessionSettings?.hotReload ?? project?.hotReload ?? true;
  const runtime = runtimeIssues[device.id];
  const recovery: Diagnostic | undefined = slot?.error ? {
    id: device.id + ':restore', device: device.id, kind: 'runtime', severity: 'error', source: 'abort',
    message: slot.error, codeFrame: [], notes: [],
  } : undefined;
  const issues = useMemo(() => ({
    errors: [...diagnostics.errors, ...(runtime ?? []), ...(recovery ? [recovery] : [])],
    warnings: diagnostics.warnings,
  }), [diagnostics, runtime, slot?.error, device.id]);
  const overlayTab = issues[selectedTab].length ? selectedTab : selectedTab === 'errors' ? 'warnings' : 'errors';
  const overlayIndex = Math.max(0, Math.min(indices[overlayTab], issues[overlayTab].length - 1));
  const updateState: UpdateState | undefined = status === 'building' ? 'building'
    : status === 'failed' ? 'failed'
    : slot?.error ? 'restore-failed'
    : slot?.pending ? 'restoring'
    : runtime?.length ? 'runtime-failed' : undefined;
  const progressShown = updateState === 'building' || updateState === 'restoring';
  const failureShown = !!updateState && !progressShown;

  function showIssues(tab: IssueTab, trigger?: HTMLElement, preferRuntime = false) {
    overlayTrigger.current = trigger ?? null;
    setOverlayTab(tab);
    if (preferRuntime) setIndices((previous) => ({ ...previous, errors: diagnostics.errors.length }));
    setOverlay(status === 'failed' && tab === 'errors' && !preferRuntime ? 'build' : 'manual');
  }

  function closeOverlay() { setOverlay(undefined); }

  useLayoutEffect(() => {
    if (overlay) {
      overlayWasOpen.current = true;
      return;
    }
    if (!overlayWasOpen.current) return;
    overlayWasOpen.current = false;
    if (sourceOnClose.current) {
      sourceOnClose.current = false;
      overlayTrigger.current = null;
      return;
    }
    const trigger = overlayTrigger.current;
    overlayTrigger.current = null;
    if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    else (statusRef.current?.querySelector<HTMLElement>('[data-issue-trigger]') ?? stage.current)?.focus({ preventScroll: true });
  }, [overlay]);

  useEffect(() => {
    if (overlay && !issues.errors.length && !issues.warnings.length) closeOverlay();
    setIndices((previous) => {
      const errors = Math.min(previous.errors, Math.max(0, issues.errors.length - 1));
      const warnings = Math.min(previous.warnings, Math.max(0, issues.warnings.length - 1));
      return errors === previous.errors && warnings === previous.warnings ? previous : { errors, warnings };
    });
  }, [overlay, issues.errors.length, issues.warnings.length]);

  function applySettings(settings: SessionSettings) {
    setSessionSettings((previous) => !previous || previous.revision < settings.revision ? settings : previous);
  }

  async function readSettings(signal: AbortSignal) {
    const at = latestBuild.current?.serverSessionId;
    try {
      const response = await fetch('/devbox-agent-settings', { signal, cache: 'no-store' });
      if (!response.ok) return false;
      const settings: SessionSettings = await response.json();
      if (signal.aborted || at !== latestBuild.current?.serverSessionId) return false;
      applySettings(settings);
      return true;
    } catch (error) {
      if (!signal.aborted && error instanceof TypeError) networkFailure.current();
      return false;
    }
  }

  const connection = useBackendConnection(async (signal, recovering) => {
    if (!await projectLoader.current(signal, false, recovering)) return false;
    return !recovering && project?.workbenchHmr !== false || await readSettings(signal);
  }, project?.workbenchHmr === false || !import.meta.hot);
  const disconnected = connection.state !== 'online';
  networkFailure.current = connection.networkError;

  useEffect(() => {
    const controller = new AbortController();
    function refreshSettings() {
      void readSettings(controller.signal).then((ok) => {
        if (!ok && !controller.signal.aborted) setNotice('无法读取临时设置');
      });
    }
    refreshSettings();
    const hot = import.meta.hot;
    hot?.on('aeris:settings', refreshSettings);
    return () => {
      controller.abort();
      hot?.off('aeris:settings', refreshSettings);
    };
  }, [controlsOpen, project?.serverSessionId]);

  async function toggleSetting(kind: SessionSetting) {
    if (disconnected || !sessionSettings || settingsUpdating) return;
    const at = latestBuild.current?.serverSessionId;
    setSettingsUpdating(true);
    setNotice('');
    try {
      const response = await fetch('/devbox-agent-settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ kind, enabled: !sessionSettings[kind] }),
      });
      if (!response.ok) throw new Error();
      const settings: SessionSettings = await response.json();
      if (at === latestBuild.current?.serverSessionId) applySettings(settings);
    } catch (error) {
      if (error instanceof TypeError) networkFailure.current();
      setNotice('无法更新临时设置');
    } finally {
      setSettingsUpdating(false);
    }
  }

  async function requestBuild(mode: 'rebuild' | 'rebuild-all' | 'clean') {
    if (disconnected) return;
    setBuildRequest(true);
    setNotice(mode === 'clean' ? '等待清理缓存并重新构建'
      : mode === 'rebuild-all' ? '等待重新构建全部设备' : '等待重新构建');
    try {
      const response = await fetch('/devbox-build?' + new URLSearchParams({ mode }), { method: 'POST' });
      if (!response.ok) throw new Error();
    } catch (error) {
      if (error instanceof TypeError) networkFailure.current();
      setNotice('无法请求重新构建');
    } finally {
      setBuildRequest(false);
    }
  }

  function previewOptions(id: string) {
    return { device: id, scene: sceneFor(id)?.id ?? '', build: project?.publishedBuildId ?? null,
      enabled: hotReload };
  }
  const previewUrl = slot?.active.url ?? '';
  const activeFrame = frames.current.get(device.id);
  const previewDebugger = activeFrame && activeFrame.getAttribute('src') === previewUrl
    ? (activeFrame.contentWindow as PreviewWindow | null)?.aerisDebugger : undefined;
  const savedSnapshot = deviceSnapshots[device.id];
  const snapshot = savedSnapshot?.url === previewUrl ? savedSnapshot.snapshot
    : { ...EMPTY_SNAPSHOT, height: previewHeight(device, previewUrl) };
  function previewHeight(profile: DeviceProfile, url: string) {
    const crop = deviceCrops[profile.id];
    return crop?.url === url ? Math.min(crop.height, profile.height) : profile.height;
  }
  useLayoutEffect(() => {
    preview.current = frames.current.get(device.id) ?? null;
  }, [device.id, previewUrl, hasPreview, project]);
  const { viewport, scale, space, dragging, reset, fit, zoomIn, zoomOut, setPercent } =
    useCanvasViewport(stage, { preview, frameReady, previewUrl, enabled: overlay ? false : undefined });
  const altHeld = useLayoutModifier(frames, frameReady);
  const layoutMode = altHeld && hasPreview && !!project && !areaMode && !space && !dragging && !resizing;
  const [layoutArea, setLayoutArea] = useState<LayoutRect>();
  useEffect(() => { if (!layoutMode) setLayoutArea(undefined); }, [layoutMode]);
  const gap = 36;
  const comparison = devices.length > 1;
  const totalWidth = devices.reduce((sum, profile) => sum + profile.width, 0) + gap * (devices.length - 1);
  const maxHeight = Math.max(...devices.map((profile) => profile.height));
  function fitDevices() {
    if (comparison) fit(totalWidth + 36, maxHeight + 66);
    else fit(width, snapshot.height);
  }
  function deviceOffset(id: string) {
    let offset = -totalWidth / 2;
    for (const profile of devices) {
      if (profile.id === id) return (offset + profile.width / 2) * scale;
      offset += profile.width + gap;
    }
    return 0;
  }
  function trackLayoutPoint(point?: LayoutPoint) {
    if (!point) {
      setMeasure(undefined);
      return;
    }
    const x = point.x - deviceOffset(device.id) / scale + width / 2;
    const y = point.y + snapshot.height / 2;
    setMeasure(x >= 0 && x <= width && y >= 0 && y <= snapshot.height ? { x, y } : undefined);
  }
  const renderer = () => (preview.current?.contentWindow as PreviewWindow | null)?.aerisDebugger;
  const selected = snapshot.nodes.find((node) => node.id === selectedId) ?? snapshot.nodes[0];
  const inspectLayers = view === '图层' && inspectorOpen;
  const layersInspected = savedSnapshot?.url === previewUrl && savedSnapshot.layersInspected;
  const layerNodes = layersInspected ? snapshot.layerNodes ?? snapshot.nodes : EMPTY_SNAPSHOT.nodes;
  const layerGeometry = useMemo(() => inspectLayers ? buildLayerGeometry(layerNodes, device, snapshot.height) : undefined,
    [inspectLayers, layerNodes, device, snapshot.height]);
  const selectedLayer = layerSelection?.url === previewUrl
    ? layerGeometry?.layers.find(({ node }) => node.id === layerSelection.id) : undefined;
  const inspected = inspectorOpen && view === '元素' && !areaMode && !layoutMode
    ? snapshot.nodes.find((node) => node.id === hoverId && !node.hidden) : undefined;
  const highlighted = inspected ?? (ruler ? selected : undefined);
  const errorCount = logs.filter((entry) => entry.level === 'error').length;

  function append(log: Log) {
    setLogs((previous) => [...previous.slice(-499), log]);
  }

  useEffect(() => {
    const previous = document.title;
    document.title = project?.title ? `${project.title} / Aeris DevBox` : 'Aeris DevBox';
    return () => { document.title = previous; };
  }, [project?.title]);

  useEffect(() => {
    if (!project || (!hasPreview && !Object.keys(reloader.slots).length)) return;
    const options = devices.map(({ id }) => previewOptions(id));
    reloader.sync(options);
    if (previewRefresh && project.publishedBuildId === previewRefresh.build) {
      for (const entry of options) {
        const previous = reloader.slots[entry.device];
        if (previous && previous.active.build !== previewRefresh.build) {
          reloader.reload(entry, previewRefresh.all && !entry.enabled);
        }
      }
      setPreviewRefresh(null);
    }
  }, [hasPreview, project, previewRefresh, hotReload]);

  useEffect(() => {
    const media = matchMedia(narrowInspectorQuery);
    const update = () => setNarrowInspector(media.matches);
    media.addEventListener('change', update);
    update();
    return () => media.removeEventListener('change', update);
  }, []);

  useEffect(() => {
    if (restored.current) {
      restored.current = false;
      return;
    }
    localStorage.setItem('aeris-debug-inspector-placement', preferredPlacement);
    localStorage.setItem('aeris-debug-inspector-width', String(inspectorWidth));
  }, [preferredPlacement, inspectorWidth]);

  useEffect(() => {
    select(undefined);
    setLayerSelection(undefined);
    setCanvasSelection(undefined);
    hover(undefined);
  }, [previewUrl]);

  useEffect(() => {
    if (layersInspected && layerGeometry && layerSelection && !selectedLayer) setLayerSelection(undefined);
  }, [layersInspected, layerGeometry, layerSelection, selectedLayer]);

  useEffect(() => {
    let lastSubmissions: number | undefined;
    let inspectedAt = -Infinity;
    function inspect() {
      if (!previewUrl || preview.current?.getAttribute('src') !== previewUrl) return;
      const source = renderer();
      const time = performance.now();
      const submissions = inspectLayers ? source?.performance?.read()?.submissions : undefined;
      if (inspectLayers && submissions === lastSubmissions && time - inspectedAt < 250) return;
      const next = source?.snapshot(inspectLayers ? { layers: true } : undefined);
      lastSubmissions = submissions;
      inspectedAt = time;
      if (next) setDeviceSnapshots((previous) => ({ ...previous,
        [device.id]: { url: previewUrl, snapshot: next, layersInspected: inspectLayers } }));
    }
    inspect();
    const timer = window.setInterval(inspect, inspectLayers ? 70 : 250);
    return () => window.clearInterval(timer);
  }, [device.id, previewUrl, inspectLayers]);

  useEffect(() => {
    const startup = new AbortController();
    const seenRuntime = new Map<string, { url: string; keys: Set<string> }>();
    function onMessage(event: MessageEvent) {
      if (event.origin !== location.origin) return;
      const source = [...frames.current].find(([, frame]) => frame.contentWindow === event.source);
      if (!source) return;
      const [device, frame] = source;
      const data = event.data;
      const url = frame.getAttribute('src');
      if (!url) return;
      if (data?.type === 'aeris-debug-ready') {
        confirmPreview(device, url);
      } else if (data?.type === 'aeris-debug-log' && typeof data.text === 'string') {
        append({ level: logLevel(data.level, data.text), source: '运行', text: data.text, device });
      } else if (data?.type === 'aeris-debug-error') {
        const raw = data.error;
        const message = typeof raw?.message === 'string' ? raw.message.slice(0, 16000) : '无法加载组件预览。';
        const file = typeof raw?.file === 'string' ? raw.file.slice(0, 4096) : undefined;
        const line = Number.isSafeInteger(raw?.line) && raw.line > 0 ? Number(raw.line) : undefined;
        const column = Number.isSafeInteger(raw?.column) && raw.column > 0 ? Number(raw.column) : undefined;
        const key = JSON.stringify([message, file, line]);
        let seen = seenRuntime.get(device);
        if (seen?.url !== url) {
          seen = { url, keys: new Set() };
          seenRuntime.set(device, seen);
        }
        if (seen.keys.has(key) || seen.keys.size >= 20) return;
        seen.keys.add(key);
        const issue: RuntimeIssue = { id: 'runtime:' + ++lastRuntimeId.current, device, url, kind: 'runtime',
          severity: 'error', source: raw?.source === 'panic' || raw?.source === 'js' ? raw.source : 'abort',
          message, location: file ? { root: 'external', file, line, column } : undefined, codeFrame: [], notes: [] };
        append({ level: 'error', source: '运行', text: issue.location ? filePosition(issue.location) + ' ' + message : message, device });
        setRuntimeIssues((previous) => ({ ...previous, [device]: [...(previous[device] ?? []).slice(-19), issue] }));
        if (file && line && !/^[a-z][a-z\d+.-]*:\/\//i.test(file)) {
          void fetch('/devbox-source-location?' + new URLSearchParams({ file, line: String(line) }),
            { signal: startup.signal, cache: 'no-store' }).then(async (response) => {
            if (!response.ok) return;
            const resolved: { root: string; file: string; codeFrame: CodeLine[] } = await response.json();
            if (startup.signal.aborted || frames.current.get(device)?.getAttribute('src') !== url) return;
            setRuntimeIssues((previous) => ({ ...previous, [device]: (previous[device] ?? []).map((entry) => entry.id === issue.id
              ? { ...entry, location: { root: resolved.root, file: resolved.file, line, column },
                codeFrame: resolved.codeFrame.map((row) => row.line === line && column
                  ? { ...row, highlight: [column, column + 1] } : row) } : entry) }));
          }).catch((error) => { if (!startup.signal.aborted && error instanceof TypeError) networkFailure.current(); });
        }
        if (!raw || raw.fatal === true) {
          setLayerSelection((previous) => previous?.url === url ? undefined : previous);
          setDeviceSnapshots((previous) => {
            if (previous[device]?.url !== url) return previous;
            const next = { ...previous };
            delete next[device];
            return next;
          });
        }
      } else if (data?.type === 'aeris-preview-size' && Number.isInteger(data.height) && data.height > 0) {
        setDeviceCrops((previous) => ({ ...previous, [device]: { url, height: data.height } }));
      }
    }

    let request = 0;
    let buildEvent = 0;
    let loaded: Project | undefined;
    let snapshotSession = '';
    const hot = import.meta.hot;
    function accept(data: BuildSnapshot) {
      const previous = latestBuild.current;
      const sameSession = previous?.serverSessionId === data.serverSessionId;
      if (sameSession && (data.buildId < previous.buildId
        || (data.buildId === previous.buildId && previous.status !== 'building' && data.status === 'building'))) return false;
      if (previous && !sameSession) {
        reloader.resetPublication();
        setPreviewRefresh(null);
        setSessionSettings(undefined);
      }
      latestBuild.current = data;
      setStatus(data.status);
      setDiagnosticProject(data.diagnosticProject);
      setSourceRoots(data.sourceRoots);
      if (previous?.diagnostics.buildId !== data.diagnostics.buildId || !sameSession) {
        setDiagnostics(data.diagnostics);
        setIndices({ errors: 0, warnings: 0 });
        setSourceRevision((value) => value + 1);
      }
      if (data.status === 'ready') {
        setOverlay((current) => current === 'build' ? undefined : current);
      } else if (data.status === 'failed' && data.diagnostics.errors.length) {
        const key = data.serverSessionId + ':' + data.buildId;
        let alreadyShown = shownFailure.current === key;
        try {
          alreadyShown ||= sessionStorage.getItem('aeris-devbox-shown-failure') === key;
          if (!alreadyShown) sessionStorage.setItem('aeris-devbox-shown-failure', key);
        } catch { /* sessionStorage may be unavailable */ }
        if (!alreadyShown) {
          shownFailure.current = key;
          overlayTrigger.current = null;
          setControlsOpen(false);
          setCaptureOpen(false);
          setScenesOpen(false);
          setOverlayTab('errors');
          setIndices({ errors: 0, warnings: 0 });
          setOverlay('build');
        }
      }
      reloader.setPublication(data.publishedBuildId);
      return true;
    }

    async function loadProject(signal: AbortSignal, initial = false, recovering = false) {
      const id = ++request;
      const event = buildEvent;
      try {
        const response = await fetch('/devbox-project.json', { signal, cache: 'no-store' });
        if (!response.ok) throw new Error();
        const data: Project = await response.json();
        if (signal.aborted || id !== request) return false;
        if (event !== buildEvent && latestBuild.current?.serverSessionId !== data.serverSessionId) return false;
        if (!accept(data)) return true;
        const changed = !loaded || loaded.serverSessionId !== data.serverSessionId || loaded.publishedBuildId !== data.publishedBuildId;
        const all = data.publishedRefresh === 'all';
        if (loaded && changed && data.publishedBuildId !== null && (all || (data.hotReload && (data.publishedRefresh || data.autoRefresh)))) {
          setPreviewRefresh({ build: data.publishedBuildId, all });
        }
        if (loaded && changed && data.publishedRefresh === true && !data.hotReload) setNotice('构建完成，可手动重载预览');
        if (!loaded || changed || loaded.hasPreview !== data.hasPreview) setProject(data);
        if (recovering || snapshotSession !== data.serverSessionId || !hot || data.workbenchHmr === false) {
          snapshotSession = data.serverSessionId;
          const entries: Log[] = data.logs.map((entry) => ({ ...entry, level: logLevel(entry.level, entry.text), source: '构建' }));
          setLogs((previous) => [...entries, ...previous.filter(({ source }) => source === '运行')].slice(-500));
        }
        loaded = data;
        setProjectError(false);
        setHasPreview(data.hasPreview);
        return true;
      } catch (error) {
        if (!signal.aborted && id === request) {
          if (initial) setProjectError(true);
          if (error instanceof TypeError) networkFailure.current();
        }
        return false;
      }
    }
    function build(data: BuildSnapshot & { refresh?: Refresh }) {
      buildEvent++;
      if (!accept(data)) return;
      if (data.refresh && data.status !== 'building') setNotice((current) => current.startsWith('等待')
        ? data.status === 'ready' ? '构建完成' : '构建失败，请查看详情'
        : current);
      if (data.status === 'ready') void loadProject(startup.signal);
    }
    function buildLog({ level, text }: { level: Log['level']; text: string }) {
      append({ level: logLevel(level, text), source: '构建', text });
    }
    projectLoader.current = loadProject;
    window.addEventListener('message', onMessage);
    hot?.on('aeris:build', build);
    hot?.on('aeris:log', buildLog);
    void loadProject(startup.signal, true);
    return () => {
      startup.abort();
      window.removeEventListener('message', onMessage);
      hot?.off('aeris:build', build);
      hot?.off('aeris:log', buildLog);
    };
  }, []);

  useEffect(() => {
    if (!picking) return;
    function escape(event: KeyboardEvent) {
      if (document.querySelector('.debug-issue-dialog[open]')) return;
      if (event.key === 'Escape') {
        setPicking(false);
        hover(undefined);
      }
    }
    window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [picking]);

  function findAt(event: PointerEvent<HTMLDivElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - rect.left) * width / rect.width;
    const y = (event.clientY - rect.top) * snapshot.height / rect.height;
    if (ruler) setMeasure({ x, y });
    if (renderer()?.contains?.(Math.floor(x), Math.floor(y)) === false) return;
    return pickNode(snapshot.nodes, x, y);
  }

  // 直接监听预览页面的指针，标尺才能在不遮挡画面的情况下跟随鼠标。
  useEffect(() => {
    if (!ruler) {
      setMeasure(undefined);
      return;
    }
    const doc = preview.current?.contentDocument;
    const view = doc?.defaultView;
    if (!doc?.documentElement || !view) return;
    function track(event: globalThis.PointerEvent) {
      setMeasure({
        x: Math.min(width, Math.max(0, event.clientX / view!.innerWidth * width)),
        y: Math.min(snapshot.height, Math.max(0, event.clientY / view!.innerHeight * snapshot.height)),
      });
    }
    function clear() {
      setMeasure(undefined);
    }
    doc.addEventListener('pointermove', track);
    doc.documentElement.addEventListener('pointerleave', clear);
    return () => {
      doc.removeEventListener('pointermove', track);
      doc.documentElement.removeEventListener('pointerleave', clear);
    };
  }, [ruler, previewUrl, snapshot.height, frameReady]);

  // 拖动分隔条调整检查器宽度，越过最小宽度后直接收起。
  function resize(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget;
    const startX = event.clientX;
    const startWidth = inspectorWidth;
    const direction = placement === 'left' ? 1 : -1;
    const limit = inspectorLimit();
    if (handle.isConnected) {
      try { handle.setPointerCapture(event.pointerId); } catch { /* 指针已释放 */ }
    }
    setResizing(true);
    function move(pointer: globalThis.PointerEvent) {
      const next = startWidth + (pointer.clientX - startX) * direction;
      if (next < INSPECTOR_MIN - INSPECTOR_PULL) {
        setInspectorOpen(false);
        finish();
        return;
      }
      setInspectorWidth(Math.min(limit, Math.max(INSPECTOR_MIN, next)));
    }
    function finish() {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', finish);
      window.removeEventListener('pointercancel', finish);
      if (handle.hasPointerCapture(event.pointerId)) handle.releasePointerCapture(event.pointerId);
      setResizing(false);
    }
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', finish);
    window.addEventListener('pointercancel', finish);
  }

  function changeScene(id: string) {
    if (disconnected || id === slot?.active.scene) return;
    const url = new URL(location.href);
    url.searchParams.set('scene', id);
    history.replaceState(null, '', url);
    setScenes((previous) => ({ ...previous, [device.id]: id }));
    reloader.open({ ...previewOptions(device.id), scene: id });
  }

  function changeDevice(id: string) {
    if (id === device.id) return;
    if (session.current) void stopRecording(true);
    setPicking(false);
    setAreaMode(undefined);
    setArea(undefined);
    setIndices({ errors: 0, warnings: 0 });
    setDeviceId(id);
  }

  function openView(next: View) {
    setView(next);
    setInspectorOpen(true);
    if (next !== '元素') {
      setPicking(false);
      hover(undefined);
    }
  }

  function notifyCapture(text: string) {
    setCaptureNotice(text);
    window.clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setCaptureNotice(''), 2600);
  }

  function markSaved(label: string) {
    setSavedLabel(label);
    setPill('saved');
    window.clearTimeout(savedTimer.current);
    savedTimer.current = window.setTimeout(() => {
      setPill('idle');
      setRecordTime(0);
    }, 5000);
  }

  function resetCapture() {
    window.clearTimeout(savedTimer.current);
    setPill('idle');
    setRecordTime(0);
  }

  function captureBaseName() {
    return scene?.id ?? project?.title ?? 'aeris';
  }

  function sourceCanvas() {
    return preview.current?.contentDocument?.querySelector('canvas') ?? null;
  }

  function drawPointer(context: CanvasRenderingContext2D, x: number, y: number) {
    context.save();
    context.beginPath();
    context.arc(x, y, 7, 0, Math.PI * 2);
    context.fillStyle = 'rgba(255,255,255,.9)';
    context.fill();
    context.lineWidth = 2;
    context.strokeStyle = 'rgba(20,20,20,.5)';
    context.stroke();
    context.restore();
  }

  async function saveScreenshot(format: ScreenshotFormat, region?: CaptureRect) {
    const mime = imageTypes[format];
    try {
      const url = renderer()?.screenshot();
      if (!url) throw new Error();
      const name = captureBaseName() + (region ? '-area' : '') + '.' + format;
      if (format === 'png' && !region) {
        const link = document.createElement('a');
        link.href = url;
        link.download = name;
        link.click();
      } else {
        const image = new Image();
        image.src = url;
        await image.decode();
        const crop = region ?? { x: 0, y: 0, width: image.naturalWidth, height: image.naturalHeight };
        const canvas = document.createElement('canvas');
        canvas.width = Math.max(1, Math.round(crop.width));
        canvas.height = Math.max(1, Math.round(crop.height));
        const context = canvas.getContext('2d');
        if (!context) throw new Error();
        context.drawImage(image, crop.x, crop.y, crop.width, crop.height, 0, 0, canvas.width, canvas.height);
        downloadBlob(await encodeScreenshot(canvas, mime), name);
      }
      markSaved(`已保存为 ${format.toUpperCase()}`);
    } catch {
      notifyCapture(`无法导出 ${format.toUpperCase()} 截图`);
    }
  }

  function startRecording(mode: 'screen' | 'area', region?: CaptureRect) {
    const source = sourceCanvas();
    if (!source) {
      notifyCapture('预览尚未准备好');
      return;
    }
    const area = region ?? { x: 0, y: 0, width, height: snapshot.height };
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(area.width));
    canvas.height = Math.max(1, Math.round(area.height));
    const context = canvas.getContext('2d', { alpha: false })!;
    const format = captureFormat;
    const fps = captureRate;
    const sessionValue: RecordingSession = {
      mode, format, fps, cursor: captureCursor, region: area, startedAt: performance.now(),
      frames: [], pending: 0, canvas, chunks: [], cancelled: false,
    };
    session.current = sessionValue;
    setRecording({ mode, format, startedAt: sessionValue.startedAt });
    setRecordTime(0);
    setCaptureNotice('');
    window.clearTimeout(savedTimer.current);
    setSavedLabel('');
    setPill('recording');
    const draw = () => {
      if (session.current !== sessionValue) return;
      const current = sourceCanvas();
      if (current) {
        context.save();
        if (device.shape !== 'rectangle') {
          context.beginPath();
          context.roundRect(-area.x, -area.y, device.width, device.height, Math.min(device.width, device.height) / 2);
          context.clip();
        }
        context.drawImage(current, area.x, area.y, area.width, area.height, 0, 0, canvas.width, canvas.height);
        const point = pointer.current;
        if (sessionValue.cursor && point && point.x >= area.x && point.y >= area.y
          && point.x <= area.x + area.width && point.y <= area.y + area.height) {
          drawPointer(context, point.x - area.x, point.y - area.y);
        }
        context.restore();
      }
      sessionValue.drawFrame = requestAnimationFrame(draw);
    };
    draw();
    if (format === 'mp4') {
      try {
        const mime = MediaRecorder.isTypeSupported('video/mp4;codecs=avc1.42E01E')
          ? 'video/mp4;codecs=avc1.42E01E'
          : 'video/webm;codecs=vp9';
        const recorder = new MediaRecorder(canvas.captureStream(fps), { mimeType: mime, videoBitsPerSecond: 8_000_000 });
        recorder.ondataavailable = (event) => {
          if (event.data.size) sessionValue.chunks.push(event.data);
        };
        recorder.start(500);
        sessionValue.recorder = recorder;
      } catch {
        session.current = undefined;
        if (sessionValue.drawFrame) cancelAnimationFrame(sessionValue.drawFrame);
        setRecording(undefined);
        setPill('idle');
        notifyCapture('当前浏览器无法开始录制');
        return;
      }
    } else {
      const interval = Math.max(40, 1000 / Math.max(1, effectiveFps(format, fps)));
      sessionValue.sampleTimer = window.setInterval(() => {
        if (session.current !== sessionValue) return;
        const frameCanvas = document.createElement('canvas');
        frameCanvas.width = canvas.width;
        frameCanvas.height = canvas.height;
        frameCanvas.getContext('2d')!.drawImage(canvas, 0, 0);
        const at = performance.now();
        sessionValue.pending++;
        frameCanvas.toBlob((blob) => {
          if (blob) sessionValue.frames.push({ blob, at });
          sessionValue.pending--;
        }, 'image/webp', 0.92);
      }, interval);
    }
    sessionValue.autoStop = window.setTimeout(() => { void stopRecording(true); }, 120000);
  }

  async function stopRecording(exportFile: boolean) {
    const value = session.current;
    if (!value) return;
    session.current = undefined;
    value.cancelled = !exportFile;
    if (value.drawFrame) cancelAnimationFrame(value.drawFrame);
    if (value.sampleTimer) window.clearInterval(value.sampleTimer);
    if (value.autoStop) window.clearTimeout(value.autoStop);
    setRecording(undefined);
    if (value.recorder && value.recorder.state !== 'inactive') {
      await new Promise<void>((resolve) => {
        value.recorder!.addEventListener('stop', () => resolve(), { once: true });
        value.recorder!.stop();
      });
    }
    const deadline = performance.now() + 900;
    while (value.pending > 0 && performance.now() < deadline) {
      await new Promise((resolve) => window.setTimeout(resolve, 30));
    }
    if (!exportFile) {
      setPill('idle');
      notifyCapture('已取消录制');
      return;
    }
    const name = captureBaseName();
    setPill('exporting');
    setExportProgress(0);
    try {
      if (value.format === 'mp4') {
        const type = value.recorder?.mimeType ?? 'video/mp4';
        const extension = type.includes('mp4') ? 'mp4' : 'webm';
        downloadBlob(new Blob(value.chunks, { type }), `${name}-recording.${extension}`);
        markSaved(extension === 'mp4' ? '已保存为 MP4' : '已保存为 WebM');
      } else {
        const frames = value.frames.slice().sort((a, b) => a.at - b.at);
        if (!frames.length) {
          setPill('idle');
          notifyCapture('没有捕获到画面');
          return;
        }
        const size = { width: value.canvas.width, height: value.canvas.height };
        const blob = value.format === 'gif'
          ? await encodeGif(frames, size, setExportProgress)
          : await encodeAnimatedWebp(frames, size, setExportProgress);
        downloadBlob(blob, `${name}-recording.${value.format === 'gif' ? 'gif' : 'webp'}`);
        markSaved(value.format === 'gif' ? '已保存为 GIF' : '已保存为 WebP');
      }
    } catch {
      setPill('idle');
      notifyCapture('导出失败');
    }
  }

  function beginCapture() {
    setCaptureOpen(false);
    setCaptureSettings(false);
    if (captureMode === 'screen-shot') {
      void saveScreenshot(screenshotFormat);
    } else if (captureMode === 'area-shot') {
      setArea(undefined);
      setAreaMode('shot');
    } else if (captureMode === 'area-video') {
      setArea(undefined);
      setAreaMode('video');
    } else {
      startRecording('screen');
    }
  }

  function areaPoint(event: PointerEvent<HTMLDivElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    return {
      x: Math.min(width, Math.max(0, (event.clientX - rect.left) * width / rect.width)),
      y: Math.min(snapshot.height, Math.max(0, (event.clientY - rect.top) * snapshot.height / rect.height)),
    };
  }

  function startArea(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    const point = areaPoint(event);
    areaStart.current = point;
    setArea({ x: point.x, y: point.y, width: 0, height: 0 });
  }

  function moveArea(event: PointerEvent<HTMLDivElement>) {
    const start = areaStart.current;
    if (!start) return;
    const point = areaPoint(event);
    setArea({
      x: Math.min(start.x, point.x),
      y: Math.min(start.y, point.y),
      width: Math.abs(point.x - start.x),
      height: Math.abs(point.y - start.y),
    });
  }

  function endArea(event: PointerEvent<HTMLDivElement>) {
    const start = areaStart.current;
    const mode = areaMode;
    areaStart.current = undefined;
    if (!start || !mode) {
      setArea(undefined);
      return;
    }
    const point = areaPoint(event);
    const region = {
      x: Math.min(start.x, point.x),
      y: Math.min(start.y, point.y),
      width: Math.abs(point.x - start.x),
      height: Math.abs(point.y - start.y),
    };
    setAreaMode(undefined);
    setArea(undefined);
    if (region.width < 4 || region.height < 4) return;
    if (mode === 'shot') void saveScreenshot(screenshotFormat, region);
    else startRecording('area', region);
  }

  useEffect(() => {
    if (!areaMode) return;
    function escape(event: KeyboardEvent) {
      if (event.key !== 'Escape') return;
      setAreaMode(undefined);
      setArea(undefined);
      areaStart.current = undefined;
    }
    window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [areaMode]);

  useEffect(() => {
    if (!recording) {
      setRecordTime(0);
      return;
    }
    const timer = window.setInterval(() => setRecordTime(performance.now() - recording.startedAt), 200);
    return () => window.clearInterval(timer);
  }, [recording]);

  useEffect(() => {
    const doc = preview.current?.contentDocument;
    const view = doc?.defaultView;
    if (!doc?.documentElement || !view) return;
    function move(event: globalThis.PointerEvent) {
      pointer.current = {
        x: Math.min(width, Math.max(0, event.clientX / view!.innerWidth * width)),
        y: Math.min(snapshot.height, Math.max(0, event.clientY / view!.innerHeight * snapshot.height)),
      };
    }
    function leave() {
      pointer.current = undefined;
    }
    doc.addEventListener('pointermove', move);
    doc.documentElement.addEventListener('pointerleave', leave);
    return () => {
      doc.removeEventListener('pointermove', move);
      doc.documentElement.removeEventListener('pointerleave', leave);
    };
  }, [previewUrl, snapshot.height, frameReady]);

  useEffect(() => () => {
    window.clearTimeout(noticeTimer.current);
    window.clearTimeout(savedTimer.current);
    const value = session.current;
    if (!value) return;
    session.current = undefined;
    if (value.drawFrame) cancelAnimationFrame(value.drawFrame);
    if (value.sampleTimer) window.clearInterval(value.sampleTimer);
    if (value.autoStop) window.clearTimeout(value.autoStop);
    if (value.recorder && value.recorder.state !== 'inactive') value.recorder.stop();
  }, []);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (document.querySelector('.debug-issue-dialog[open]')) return;
      if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey) return;
      const element = event.target instanceof Element ? event.target : null;
      if (element?.closest('input, textarea, select, [contenteditable="true"]')) return;
      const key = event.key.toLowerCase();
      if (key === 's') {
        event.preventDefault();
        if (pill === 'idle') {
          setControlsOpen(false);
          setCaptureOpen((open) => !open);
        }
        return;
      }
      if (key === 'r') {
        event.preventDefault();
        setRuler((value) => !value);
        return;
      }
      if (key === 'e') {
        event.preventDefault();
        if (pill === 'idle') {
          setCaptureOpen(false);
          setControlsOpen((open) => !open);
        }
        return;
      }
      if (key === 'i') {
        event.preventDefault();
        setInspectorOpen((open) => !open);
        setPicking(false);
        hover(undefined);
      }
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [pill]);

  function promptText(tab: IssueTab) {
    const list = issues[tab];
    const includeRuntime = list.some((issue) => issue.kind === 'runtime');
    const includeBuild = list.some((issue) => issue.kind === 'build');
    const recent = logs.filter((entry) => entry.source === '构建' ? includeBuild : includeRuntime).slice(-12);
    return [tab === 'warnings' ? '请帮我分析 Aeris DevBox 的构建警告。' : '请帮我定位并修复 Aeris DevBox 的错误。',
      `项目：${project?.title ?? 'Aeris UI'}${scene ? ' / ' + scene.title : ''}`,
      ...list.map(issueText), recent.length ? ['最近日志：', ...recent.map((entry) => `${entry.source}/${entry.level}：${entry.text.trim()}`)].join('\n') : '',
    ].filter(Boolean).join('\n\n');
  }

  function flashCopy(state: 'copied' | 'failed') {
    setCopyState(state);
    window.clearTimeout(copyTimer.current);
    copyTimer.current = window.setTimeout(() => setCopyState('idle'), 2000);
  }

  function copyWithSelection(text: string) {
    try {
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const area = document.createElement('textarea');
      area.value = text;
      area.readOnly = true;
      area.style.cssText = 'position:fixed;top:0;left:0;opacity:0;pointer-events:none';
      (document.querySelector('.debug-issue-dialog[open]') ?? document.body).append(area);
      area.focus();
      area.select();
      const copied = document.execCommand('copy');
      area.remove();
      active?.focus();
      return copied;
    } catch {
      return false;
    }
  }

  async function writeClipboard(text: string) {
    if (copyWithSelection(text)) return true;
    try {
      // 未授权剪贴板时浏览器可能一直等待，超时后按失败处理。
      return await Promise.race([
        navigator.clipboard.writeText(text).then(() => true),
        new Promise<boolean>((resolve) => window.setTimeout(() => resolve(false), 1200)),
      ]);
    } catch {
      return false;
    }
  }

  async function copyDiagnostic(text: string, kind: 'prompt' | 'issue') {
    setCopyKind(kind);
    setCopyState('copying');
    flashCopy(await writeClipboard(text) ? 'copied' : 'failed');
  }

  function copyPrompt(tab: IssueTab = 'errors') { return copyDiagnostic(promptText(tab), 'prompt'); }

  useEffect(() => {
    if (!failureShown || overlay) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing) return;
      const element = event.target instanceof Element ? event.target : null;
      if (element?.closest('input, textarea, select, [contenteditable="true"]')) return;
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'c') {
        if (window.getSelection()?.toString()) return;
        event.preventDefault();
        void copyPrompt();
        return;
      }
      if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey) {
        if (element?.closest('button, a, [role="button"]')) return;
        event.preventDefault();
        showIssues('errors', undefined, status !== 'failed');
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [failureShown, overlay, issues, logs, project, scene?.id, status]);

  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  useEffect(() => {
    const parent = statusRef.current?.parentElement;
    if (!parent) return;
    const update = () => setCompactStatus(parent.clientWidth < 685);
    const observer = new ResizeObserver(update);
    observer.observe(parent);
    update();
    return () => observer.disconnect();
  }, [updateState]);

  const apple = /Mac|iPhone|iPad|iPod/.test(navigator.userAgent);
  const shownCapture = captureHover ?? captureMode;
  const captureTitle = captureModes[shownCapture].title;
  const captureAction = captureModes[captureMode].action;
  const recordingMode = captureMode === 'screen-video' || captureMode === 'area-video';
  const selectedFormat = recordingMode ? captureFormat : screenshotFormat;
  const formats = recordingMode
    ? captureFormats.map((format) => ({ format, select: () => setCaptureFormat(format) }))
    : screenshotFormats.map((format) => ({ format, select: () => setScreenshotFormat(format) }));
  const activeFps = effectiveFps(captureFormat, captureRate);
  const shortcut = (letter: string) => <>
    <Smooth radius={4}><span className="debug-tooltip-key" data-icon={apple ? 'true' : undefined}>
      {apple ? <CommandIcon size={14} aria-hidden="true" /> : 'Ctrl'}
    </span></Smooth>
    <Smooth radius={4}><span className="debug-tooltip-key" data-dim="true">{letter}</span></Smooth>
  </>;

  return <main className="debug-workspace" data-inspector={inspectorOpen} data-placement={placement} data-resizing={resizing}
    style={{ '--debug-inspector-width': (inspectorOpen ? inspectorWidth : 0) + 'px' } as CSSProperties}>
    <Smooth radius={8} stroke={{ width: 1, color: "#ffffff", opacity: 0.14 }}><section className="debug-preview-panel" data-zoom-scope="" aria-label="手表预览">
      <header className="debug-toolbar">
        <div className="debug-build-tools">
          <div className="debug-logo"><img src={logo} alt="Aeris DevBox" /></div>
          <Hint label="重载全部设备">
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="重载全部设备"
              isDisabled={disconnected || !hasPreview} onPress={() => devices.forEach(({ id }) => reloader.reload(previewOptions(id), true))}>
              <ArrowClockwiseIcon size={18} aria-hidden="true" />
            </Button></Smooth>
          </Hint>
          <Hint label="重新构建全部设备">
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="重新构建全部设备"
              isDisabled={disconnected || !project || buildRequest || status === 'building'} onPress={() => void requestBuild('rebuild-all')}>
              <HammerIcon size={18} aria-hidden="true" />
            </Button></Smooth>
          </Hint>
          {!!diagnostics.warnings.length && <Hint label="查看构建警告">
            <button type="button" className="debug-warning-chip" onClick={(event) => showIssues('warnings', event.currentTarget)}>
              <WarningDiamondIcon size={14} aria-hidden="true" />{diagnostics.warnings.length} 个警告
            </button>
          </Hint>}
        </div>
        {project && project.scenes.length === 0 ? <span className="debug-app-title">{project.title}</span> :
        <Popover isOpen={scenesOpen} onOpenChange={setScenesOpen}>
          <Smooth radius={6}><Button variant="ghost" className="debug-target" aria-label="选择场景" isDisabled={disconnected}>
            <span>{project?.title ?? "Aeris DevBox"}</span>{scene && <span className="debug-target-device"> · {scene.title}</span>}<CaretDownIcon size={12} aria-hidden="true" />
          </Button></Smooth>
          <Popover.Content placement="bottom" className="debug-popover-wrap"><Smooth radius={20} stroke={popoverStroke}><Popover.Dialog aria-label="预览场景" className="debug-popover debug-scroll-menu">
          <ScrollPane contentClassName="debug-scene-list" viewport={{ className: 'debug-menu-viewport' }}>
            <span className="debug-section-title">预览场景</span>
            {project?.scenes.map((item) => <Button key={item.id} variant="ghost" className="debug-menu-item"
              aria-pressed={scene?.id === item.id} onPress={() => { changeScene(item.id); setScenesOpen(false); }}>
              {item.title}
            </Button>)}
          </ScrollPane>
          </Popover.Dialog></Smooth></Popover.Content>
        </Popover>}
        <div className="debug-tools">
          <Hint label="标尺" keys={shortcut('R')}>
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="显示标尺" aria-pressed={ruler} onPress={() => setRuler(!ruler)}><RulerIcon size={18} aria-hidden="true" /></Button></Smooth>
          </Hint>
          <CanvasZoom viewport={viewport} fit={fitDevices} reset={reset} zoomIn={zoomIn} zoomOut={zoomOut} setPercent={setPercent}>
            <div className="debug-zoom-actions">
              <Smooth radius={8}><Button variant="ghost" className="debug-menu-item" aria-pressed={ruler}
                onPress={() => setRuler(!ruler)}>
                <span>标尺</span><span className="debug-zoom-shortcut" aria-hidden="true">{apple ? '⌘' : 'Ctrl '}R</span>
              </Button></Smooth>
            </div>
          </CanvasZoom>
          <Hint label="检查面板" keys={shortcut('I')}>
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="显示检查面板"
              aria-pressed={inspectorOpen} onPress={() => { setInspectorOpen(!inspectorOpen); setPicking(false); hover(undefined); }}><CodeBlockIcon size={18} aria-hidden="true" /></Button></Smooth>
          </Hint>
          <Smooth radius={6}><div className="debug-capture-slot" data-status={pill}>
            <span className="debug-capture-idle" inert={pill !== 'idle'} aria-hidden={pill !== 'idle'}>
              <Hint label="录屏" keys={shortcut('S')} hidden={captureOpen || pill !== 'idle'}>
                <Popover isOpen={captureOpen} onOpenChange={(open) => {
                  setCaptureOpen(open);
                  if (!open) {
                    setCaptureSettings(false);
                    setCaptureHover(undefined);
                  }
                }}>
                  <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="截图与录屏"
                    isDisabled={!snapshot.nodes.length || pill !== 'idle'}><CameraPlusIcon size={18} aria-hidden="true" /></Button></Smooth>
                  <Popover.Content placement="bottom end" className="debug-capture-popover"><Smooth radius={20} stroke={popoverStroke}><Popover.Dialog className="debug-capture" aria-label="截图与录屏">
                    <span className="debug-capture-title"><Scritto value={captureTitle} /></span>
                    <div className="debug-capture-modes">
                      {captureOrder.slice(0, 2).map((mode) => <CaptureModeButton key={mode} mode={mode}
                        selected={captureMode === mode} onSelect={() => setCaptureMode(mode)} onHover={setCaptureHover} />)}
                      <span className="debug-capture-separator" aria-hidden="true" />
                      {captureOrder.slice(2).map((mode) => <CaptureModeButton key={mode} mode={mode}
                        selected={captureMode === mode} onSelect={() => setCaptureMode(mode)} onHover={setCaptureHover} />)}
                    </div>
                    <Smooth radius={8}><button type="button" className="debug-capture-settings-row" aria-expanded={captureSettings}
                      onClick={() => setCaptureSettings(!captureSettings)}>
                      <Scritto className="debug-capture-value" value={selectedFormat.toUpperCase()} />
                      <span className="debug-capture-video-summary" data-visible={recordingMode} aria-hidden={!recordingMode}>
                        <span>
                          <span className="debug-capture-dot">·</span>
                          <Scritto className="debug-capture-value" value={`${activeFps}HZ`} />
                          <span className="debug-capture-dot">·</span>
                          <Scritto className="debug-capture-cursor-label" value={captureCursor ? '录制鼠标指针' : '不录制指针'} />
                        </span>
                      </span>
                      <CaretDownIcon size={12} aria-hidden="true" />
                    </button></Smooth>
                    {captureSettings && <Smooth radius={10}><div className="debug-capture-settings">
                      <div className="debug-capture-setting">
                        <span>格式</span>
                        <div className="debug-capture-segments">
                          {formats.map(({ format, select }, index) => <Smooth key={index} radius={6}>
                            <button type="button" aria-pressed={selectedFormat === format} aria-label={format.toUpperCase()} onClick={select}>
                              <Scritto value={format.toUpperCase()} aria-hidden="true" />
                            </button>
                          </Smooth>)}
                        </div>
                      </div>
                      <div className="debug-capture-video-settings" data-visible={recordingMode} inert={!recordingMode}>
                        <div>
                          <div className="debug-capture-setting">
                            <span>帧率</span>
                            <div className="debug-capture-segments">
                              {captureRates.map((rate) => <Smooth key={rate} radius={6}>
                                <button type="button" aria-pressed={captureRate === rate} onClick={() => setCaptureRate(rate)}>{rate}HZ</button>
                              </Smooth>)}
                            </div>
                          </div>
                          <label className="debug-capture-cursor">
                            <input className="debug-sr-only" type="checkbox" checked={captureCursor}
                              onChange={(event) => setCaptureCursor(event.target.checked)} />
                            <span className="debug-capture-checkbox">
                              <Smooth radius={4} stroke={{ width: 1, color: '#ffffff', opacity: 0.3 }}>
                                <span className="debug-capture-checkbox-mark"><CheckIcon size={11} weight="bold" aria-hidden="true" /></span>
                              </Smooth>
                            </span>
                            录制鼠标指针
                          </label>
                        </div>
                      </div>
                    </div></Smooth>}
                    <Smooth radius={12}><button type="button" className="debug-capture-start" aria-label={captureAction} onClick={beginCapture}>
                      <Scritto value={captureAction} aria-hidden="true" />
                    </button></Smooth>
                  </Popover.Dialog></Smooth></Popover.Content>
                </Popover>
              </Hint>
            </span>
            {pill !== 'idle' && <button type="button" className="debug-capture-pill"
              aria-label={pill === 'recording' ? '停止录制' : pill === 'exporting' ? '正在导出' : '已保存'}
              disabled={pill === 'exporting'}
              onClick={() => {
                if (pill === 'recording') void stopRecording(true);
                else if (pill === 'saved') resetCapture();
              }}>
              <span className="debug-capture-pill-layer" data-content="record">
                <img className="debug-capture-pill-icon" src={recordFull} alt="" />
                <span className="debug-capture-pill-time">
                  <Scritto value={pill === 'exporting' ? `导出 ${Math.round(exportProgress * 100)}%` : formatDuration(recordTime)}
                    trend={1} aria-hidden="true" />
                </span>
              </span>
              <span className="debug-capture-pill-layer" data-content="saved">
                <CheckIcon size={18} aria-hidden="true" />
                <span className="debug-capture-pill-saved">{savedLabel}</span>
              </span>
            </button>}
          </div></Smooth>
          <Hint label="设置" keys={shortcut('E')} hidden={controlsOpen}>
            <Popover isOpen={controlsOpen} onOpenChange={setControlsOpen}>
              <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="设置"><FadersIcon size={18} aria-hidden="true" /></Button></Smooth>
              <Popover.Content placement="bottom end" className="debug-popover-wrap">
                <Smooth radius={20} stroke={popoverStroke}><Popover.Dialog className="debug-popover debug-scroll-menu debug-preview-menu" aria-label="设置">
                  <ScrollPane contentClassName="debug-preview-menu-content" edge="mask"
                    viewport={{ className: 'debug-menu-viewport', role: 'region', 'aria-label': '设置内容' }}>
                    <div className="debug-preview-actions">
                      <Hint label="重载"><Smooth radius={12}><Button isIconOnly variant="ghost" aria-label="重载"
                        isDisabled={disconnected || !slot} onPress={() => reloader.reload(previewOptions(device.id), true)}>
                        <ArrowClockwiseIcon size={18} aria-hidden="true" />
                      </Button></Smooth></Hint>
                      <Hint label="截图"><Smooth radius={12}><Button isIconOnly variant="ghost" aria-label="截图"
                        isDisabled={!snapshot.nodes.length} onPress={() => void saveScreenshot('png')}>
                        <CameraPlusIcon size={18} aria-hidden="true" />
                      </Button></Smooth></Hint>
                      <Hint label="重新构建"><Smooth radius={12}><Button isIconOnly variant="ghost" aria-label="重新构建"
                        isDisabled={disconnected || !project || buildRequest} onPress={() => void requestBuild('rebuild')}>
                        <HammerIcon size={18} aria-hidden="true" />
                      </Button></Smooth></Hint>
                      <Hint label="清理构建缓存"><Smooth radius={12}><Button isIconOnly variant="ghost" aria-label="清理构建缓存"
                        isDisabled={disconnected || !project || buildRequest} onPress={() => void requestBuild('clean')}>
                        <BroomIcon size={18} aria-hidden="true" />
                      </Button></Smooth></Hint>
                    </div>
                    <div className="debug-preview-section">
                      <div className="debug-preview-context">
                        <h2>{scene ? '当前场景' : '应用'}</h2>
                        <span title={scene?.title ?? project?.title}>{scene?.title ?? project?.title ?? '等待项目加载'}</span>
                      </div>
                    </div>
                    <div className="debug-preview-section">
                      <div className="debug-preview-context"><h2>临时开关</h2><span>重启后恢复项目配置</span></div>
                      {previewSwitches.map((option) => {
                        const { kind, label, icon: Icon } = option;
                        const enabled = sessionSettings?.[kind] ?? false;
                        const connection = kind === 'cli' ? sessionSettings?.cliSession
                          : kind === 'mcp' ? sessionSettings?.mcpConfig : undefined;
                        const copy = 'copy' in option ? option.copy : undefined;
                        return <div className="debug-agent-setting" key={kind}>
                          <Smooth radius={12}><button type="button" className="debug-preview-setting"
                            role="switch" aria-label={label} aria-checked={enabled}
                            disabled={disconnected || !sessionSettings || settingsUpdating} onClick={() => void toggleSetting(kind)}>
                            <Smooth radius="capsule"><span className="debug-preview-setting-icon"><Icon size={16} aria-hidden="true" /></span></Smooth>
                            <span className="debug-preview-setting-label">
                              <span>{label}</span>
                              <span>{sessionSettings ? enabled ? '已开启' : '已关闭' : '读取设置中'}</span>
                            </span>
                          </button></Smooth>
                          {enabled && connection && copy && <Button variant="ghost" className="debug-agent-copy" onPress={async () => {
                            const value = typeof connection === 'string' ? connection : JSON.stringify(connection, null, 2);
                            try {
                              await navigator.clipboard.writeText(value);
                              setNotice('已' + copy);
                            } catch {
                              setNotice('无法' + copy);
                            }
                          }}>{copy}</Button>}
                        </div>;
                      })}
                    </div>
                    <footer className="debug-preview-footer">
                      <PreviewInfo project={project} scene={scene?.title} device={device} height={snapshot.height} zoom={viewport.percent}
                        status={status} sessionSettings={sessionSettings} />
                      <span className="debug-preview-notice" role="status">{notice}</span>
                    </footer>
                  </ScrollPane>
                </Popover.Dialog></Smooth>
              </Popover.Content>
            </Popover>
          </Hint>
        </div>
      </header>

      <div className="debug-stage" ref={stage} tabIndex={-1} data-ready={hasPreview && !!project}
        data-pan={dragging ? 'dragging' : space ? 'ready' : undefined}>
        {(disconnected || connection.recent) && <div className="debug-backend-banner">
          <GlassSurface />
          <div role="status">
            <strong>{disconnected ? 'DevBox 服务已断开' : '已重新连接'}</strong>
            {disconnected && <span>正在尝试重新连接…（改动暂不会构建）{connection.elapsed && ' 请检查终端里的 DevBox 进程。'}</span>}
          </div>
          {disconnected && <button type="button" onClick={connection.retry}>重试</button>}
        </div>}
        {projectError && <p role="alert" className="debug-empty">无法读取项目配置。</p>}
        {project && devices.map((profile) => {
          const entry = reloader.slots[profile.id];
          if (!entry) return null;
          const url = entry.active.url;
          const active = profile.id === device.id;
          const cached = deviceSnapshots[profile.id];
          const height = cached?.url === url ? cached.snapshot.height : previewHeight(profile, url);
          const offset = deviceOffset(profile.id);
          const selectedArea = layoutMode && layoutArea && layoutAreaForDevice(
            layoutArea, offset / scale - profile.width / 2, -height / 2, profile.width, height,
          );
          const shaped = profile.shape !== 'rectangle';
          const radius = deviceFrameRadius(profile);
          return <div key={profile.id} className="debug-device-canvas" data-ruler={active && ruler} style={{
            width: profile.width * scale, height: height * scale,
            transform: `translate(-50%, -50%) translate(${viewport.x + offset}px, ${viewport.y}px)`,
          }}>
          {comparison && <button type="button" className="debug-device-label" aria-pressed={active}
            onClick={() => changeDevice(profile.id)}>{profile.name}</button>}
          <div className="debug-device-scale" style={{ width: profile.width, height, transform: `scale(${scale})` }}>
          <Smooth radius={radius} stroke={shaped ? undefined : { width: 1, color: "#ffffff", opacity: 0.5 }}>
          <div className="debug-device-frame" style={{ borderRadius: radius, background: shaped ? 'transparent' : undefined }}>
            {[entry.active, ...(entry.pending ? [entry.pending] : [])].map((item) => {
              const staging = item !== entry.active;
              return <iframe key={item.key} width={profile.width} height={profile.height}
                data-staging={staging || undefined} inert={staging} aria-hidden={staging || undefined} tabIndex={staging ? -1 : undefined}
                title={staging ? '正在恢复的预览' : comparison ? profile.name + '预览' : (scene?.title ?? project.title) + '预览'}
                src={item.url} ref={(frame) => {
                  if (frame) reloader.frames.current.set(item.key, frame);
                  else reloader.frames.current.delete(item.key);
                  if (staging) return;
                  if (frame) frames.current.set(profile.id, frame);
                  else frames.current.delete(profile.id);
                }}
                onLoad={(event) => {
                  const frame = event.currentTarget;
                  frame.dataset.loaded = 'true';
                  frame.contentWindow?.addEventListener('pointerdown', () => {
                    if (frames.current.get(profile.id) === frame) activateDevice.current(profile.id);
                  }, true);
                  if (frames.current.get(profile.id) === frame) setFrameReady((value) => value + 1);
                }} />;
            })}
            {selectedArea && <LayoutLens key={url} profile={profile} height={height} scale={scale} area={selectedArea}
              frame={frames.current.get(profile.id)}
              activeSnapshot={active ? snapshot : undefined} />}
            {active && !layoutMode && !areaMode && layerGeometry && selectedLayer
              ? <LayerHighlight geometry={layerGeometry} layer={selectedLayer} />
              : active && !layoutMode && highlighted && !highlighted.hidden && <BoxHighlight node={highlighted} width={width} height={snapshot.height} />}
            {active && !layoutMode && picking && <div className="debug-pick-surface" onPointerMove={(event) => hover(findAt(event)?.id)}
              onPointerLeave={() => {
                hover(undefined);
                setMeasure(undefined);
              }} onPointerDown={(event) => {
                if (event.button !== 0) return;
                event.preventDefault();
                const node = findAt(event);
                if (node) {
                  select(node.id);
                  setCanvasSelection(node.id);
                  openView('元素');
                }
                hover(undefined);
                setPicking(false);
              }} />}
            {profile.shape === 'capsule' && <div className="debug-device-capsule-outline"
              style={{ height: profile.height }} aria-hidden="true" />}
          </div></Smooth>
          </div>
          {active && ruler && <div className="debug-rulers">
            <span className="debug-ruler-corner">px</span>
            <Ruler axis="y" size={snapshot.height} cursor={measure?.y} />
            <Ruler axis="x" size={width} cursor={measure?.x} />
          </div>}
          {active && areaMode && <div className="debug-area-surface" onPointerDown={startArea} onPointerMove={moveArea}
            onPointerUp={endArea} onPointerCancel={() => { areaStart.current = undefined; setArea(undefined); }}>
            {area && <div className="debug-area-box" style={{
              left: area.x / width * 100 + '%', top: area.y / snapshot.height * 100 + '%',
              width: area.width / width * 100 + '%', height: area.height / snapshot.height * 100 + '%',
            }}><Smooth radius={0} stroke={{ width: 1, color: '#69b6ff', opacity: 1 }}>
              <div className="debug-area-outline" aria-hidden="true" />
            </Smooth></div>}
          </div>}
        </div>;
        })}
        {layoutMode && <LayoutSelection area={layoutArea} onArea={setLayoutArea}
          scale={scale} panX={viewport.x} panY={viewport.y} onPoint={ruler ? trackLayoutPoint : undefined} />}
        {inspected && <ElementCard node={inspected} detailed={picking} canvasWidth={width} canvasHeight={snapshot.height}
          scale={scale} panX={viewport.x + deviceOffset(device.id)} panY={viewport.y} />}
      </div>
      <ErrorOverlay open={!!overlay} issues={issues} tab={overlayTab} index={overlayIndex}
        roots={sourceRoots} project={diagnosticProject} copyLabel={copyPromptLabels[copyKind === 'prompt' ? copyState : 'idle']}
        issueCopyLabel={copyKind === 'issue' && copyState !== 'idle' ? copyPromptLabels[copyState] : undefined}
        onTab={setOverlayTab} onIndex={(index) => setIndices((current) => ({ ...current, [overlayTab]: index }))}
        onClose={closeOverlay} onCopy={(issue) => void copyDiagnostic(issueText(issue), 'issue')} onCopyPrompt={() => void copyPrompt(overlayTab)}
        onSource={(issue) => {
          const location = issue.location;
          if (!location) return;
          sourceOnClose.current = true;
          closeOverlay();
          setSourceTarget({ root: location.root, file: location.file, line: location.line });
          openView('源代码');
        }} />
      {areaMode && <div className="debug-area-hint">
        <Smooth radius="capsule" stroke={{ ...popoverStroke, opacity: 0.14 }}>
          <div className="debug-capture-hint-body" role="status">
            {areaMode === 'shot' ? '拖拽选择截图区域' : '拖拽选择录屏区域'} · Esc 取消
          </div>
        </Smooth>
      </div>}
      {captureNotice && <div className="debug-capture-notice">
        <Smooth radius={10} stroke={{ ...popoverStroke, opacity: 0.14 }}>
          <div className="debug-capture-hint-body" role="status">{captureNotice}</div>
        </Smooth>
      </div>}
      {layoutMode && <Smooth radius={14}><div className="debug-update debug-layout-hint" role="status"
        data-build={updateState ?? 'ready'} data-compact={compactStatus} data-capture-notice={!!captureNotice}>
        <RectangleDashedIcon size={18} aria-hidden="true" />
        <span>拖动框选，检查尺寸和圆角</span>
        <kbd className="debug-update-key">{apple ? 'Option' : 'Alt'}</kbd>
      </div></Smooth>}
      {updateState && <Smooth radius={progressShown ? 'capsule' : 14}><div className="debug-update" data-status={updateState}
        data-compact={compactStatus} ref={statusRef} role={failureShown ? 'alert' : 'status'}
        aria-label={updateState === 'building' ? '正在更新预览' : updateState === 'restoring' ? '正在恢复预览' : undefined}>
        <div className="debug-update-pane" data-pane="loading" aria-hidden={!progressShown}>
          <Smooth radius="capsule"><span className="debug-update-track">
            <Smooth radius="capsule"><span className="debug-update-bar" /></Smooth>
            <Smooth radius="capsule"><span className="debug-update-bar" /></Smooth>
          </span></Smooth>
        </div>
        <div className="debug-update-pane" data-pane="failed" aria-hidden={!failureShown} inert={!failureShown}>
          {updateState === 'restore-failed'
            ? <div className="debug-update-message">
              <ProhibitInsetIcon size={18} className="debug-update-error-icon" aria-hidden="true" />
              <span>新版尚未切换。{slot?.error ?? '无法恢复预览'}</span>
            </div>
            : <div className="debug-update-message">
              <ProhibitInsetIcon size={18} className="debug-update-error-icon" aria-hidden="true" />
              <span>{updateState === 'runtime-failed' ? '当前设备出现运行错误' : hasPreview ? '由于构建失败，当前预览未刷新' : '构建失败，暂时没有可预览的版本'}</span>
            </div>}
          <div className="debug-update-actions">
            {updateState === 'restore-failed' && <Smooth radius={8}><button type="button" className="debug-update-action"
              disabled={disconnected} aria-disabled={disconnected} onClick={() => reloader.open(previewOptions(device.id))}>
              从首页启动新版</button></Smooth>}
            <>
                <span className="debug-update-errors">
                  {issues.errors.length > 0 ? <><span className="debug-update-error-dot" aria-hidden="true">
                    <CircleIcon size={7} weight="fill" />
                  </span>{issues.errors.length}个错误</> : '构建失败'}
                </span>
                <Smooth radius={8}><button type="button" className="debug-update-action" data-issue-trigger
                  onClick={(event) => showIssues('errors', event.currentTarget, updateState !== 'failed')}>
                  <BuildActionLabel value="查看详情" labels={['查看详情']} />
                  <Smooth radius={4}><span className="debug-update-key">enter</span></Smooth>
                </button></Smooth>
                <Smooth radius={8}><button type="button" className="debug-update-action debug-update-copy" onClick={() => void copyPrompt()}>
                  <BuildActionLabel value={copyPromptLabels[copyKind === 'prompt' ? copyState : 'idle']} labels={Object.values(copyPromptLabels)} />
                  <span className="debug-update-keys">
                    {apple
                      ? <Smooth radius={4}><span className="debug-update-key debug-update-key-icon"><CommandIcon size={14} aria-hidden="true" /></span></Smooth>
                      : <Smooth radius={4}><span className="debug-update-key">Ctrl</span></Smooth>}
                    <Smooth radius={4}><span className="debug-update-key" data-dim="true">C</span></Smooth>
                  </span>
                </button></Smooth>
            </>
          </div>
        </div>
      </div></Smooth>}
      <span className="debug-sr-only" role="status">{copyState === 'idle' ? '' : copyKind === 'issue' ? '诊断' + copyPromptLabels[copyState] : '提示词' + copyPromptLabels[copyState]}</span>
    </section></Smooth>

    <Smooth radius={8}><aside className="debug-inspector" aria-label="检查器" data-console={view === '控制台'} data-placement={placement}
      aria-hidden={!inspectorOpen} inert={!inspectorOpen}>
      <div className="debug-inspector-toolbar">
        <div className="debug-toolbar-slot">
          <Hint label={`按住 ${apple ? 'Option' : 'Alt'} 拖动框选布局`}>
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon debug-picker" aria-label="从画布选取元素" aria-pressed={picking}
              onPress={() => {
                setPicking(!picking);
                hover(undefined);
                setView('元素');
              }}><img className="debug-picker-asset" src={picker} alt="" /></Button></Smooth>
          </Hint>
        </div>
        <DevToolsTabs label="调试面板" tabs={views} value={view} onChange={openView}
          extra={(name) => name === '控制台' && errorCount > 0 &&
            <span className="debug-errors"><ProhibitInsetIcon size={14} aria-hidden="true" />{errorCount}</span>} />
        <div className="debug-toolbar-slot" data-end="true">
          <Popover isOpen={dockOpen} onOpenChange={setDockOpen}>
            <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon debug-picker" aria-label="检查器位置"><PlacementIcon placement={placement} /></Button></Smooth>
            <Popover.Content placement="bottom end" className="debug-popover-wrap"><Smooth radius={20} stroke={popoverStroke}><Popover.Dialog aria-label="检查器位置" className="debug-popover">
              <span className="debug-section-title">检查器位置</span>
              {narrowInspector && <p className="debug-placement-notice">窄屏下仅支持下侧</p>}
              {placements.map((option) => <Button key={option} variant="ghost" className="debug-menu-item debug-placement"
                isDisabled={narrowInspector && option !== 'bottom'}
                aria-pressed={placement === option} onPress={() => { setPlacement(option); setDockOpen(false); }}>
                <PlacementIcon placement={option} />{placementLabels[option]}
              </Button>)}
            </Popover.Dialog></Smooth></Popover.Content>
          </Popover>
        </div>
      </div>
      {view === '元素' && <Inspector key={previewUrl} nodes={snapshot.nodes} selected={selected} canvasSelection={canvasSelection}
        onCanvasSelectionRevealed={() => setCanvasSelection(undefined)} select={select} hover={hover} />}
      <Console logs={logs} clearLogs={() => setLogs((previous) => previous.filter((entry) => entry.device && entry.device !== device.id))}
        hidden={view !== '控制台'} />
      {project && <Sources title={project.title} scene={scene?.id ?? ''} revision={sourceRevision}
        roots={sourceRoots} target={sourceTarget}
        onTargetConsumed={(target) => setSourceTarget((current) => current === target ? undefined : current)}
        hidden={view !== '源代码' || !inspectorOpen} />}
      <ResourcesPanel hidden={view !== '资源' || !inspectorOpen} revision={sourceRevision} device={device}
        scene={scene?.id} build={project?.publishedBuildId} ready={hasPreview && !!project}
        nodes={snapshot.nodes} runtime={previewDebugger}
        onInspect={(id) => { select(id); openView('元素'); }} />
      <PerformancePanel source={previewDebugger?.performance} target={previewUrl}
        name={scene ? `${device.name} · ${scene.title}` : device.name} hidden={view !== '性能' || !inspectorOpen} />
      {layerGeometry && <LayersPanel key={previewUrl} geometry={layerGeometry} selected={selectedLayer}
        onSelect={(id) => setLayerSelection({ url: previewUrl, id })} />}
    </aside></Smooth>
    {inspectorOpen && placement !== 'bottom' && <div className="debug-resizer" data-placement={placement} role="separator"
      aria-orientation="vertical" aria-label="调整检查器宽度" onPointerDown={resize} />}
  </main>;
}
