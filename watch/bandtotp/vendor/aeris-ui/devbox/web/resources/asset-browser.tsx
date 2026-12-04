import { Button, Input } from '@heroui/react';
import { ImageIcon } from '@phosphor-icons/react/dist/csr/Image';
import { MagnifyingGlassIcon } from '@phosphor-icons/react/dist/csr/MagnifyingGlass';
import { TextAaIcon } from '@phosphor-icons/react/dist/csr/TextAa';
import { useEffect, useMemo, useRef, useState } from 'react';
import { downloadBlob } from '../export';
import { nodeName, type PreviewNode, type PreviewWindow } from '../preview';
import { ScrollPane } from '../scroll-pane';
import { BitmapTool } from './bitmap-tool';
import { Action, DetailRows, FilePicker, Message, PixelPreview, ResourceSelect, useResult, type InputFile } from './controls';
import { fetchResource, fileFormat, fileKind, formatBytes, imageAccept, pixelCanvas, readImage, readThumbnail,
  supportsImage, type ResourceFile } from './files';
import { repertoireLabels } from './font';
import { BitmapSample, FontSpecimen, useFontAsset } from './font-preview';

type Runtime = NonNullable<PreviewWindow['aerisDebugger']>;
type RuntimeBitmap = { scope: 'runtime'; path: string; width: number; height: number; size: number; uses?: PreviewNode[] };
type LocalBitmap = { scope: 'local'; path: string; size: number; blob: Blob };
type Entry = ResourceFile | RuntimeBitmap | LocalBitmap;
const groups = { local: '已导入', runtime: '运行时', project: '项目', library: 'Aeris UI' } as const;
const kinds = [['all', '全部类型'], ['image', '图片'], ['font', '字体']] as const;

function entryId(entry: Entry) {
  return entry.scope + ':' + entry.path;
}

function nameOf(entry: Entry) {
  return entry.path.split('/').at(-1) ?? entry.path;
}

async function readEntry(entry: Entry, runtime: Runtime | undefined, signal: AbortSignal) {
  if (entry.scope === 'local') return entry.blob;
  if (entry.scope !== 'runtime') return fetchResource(entry, signal);
  const blob = runtime?.bitmapFile?.(entry.path);
  if (!blob) throw new Error('此位图已从预览中卸载。');
  return blob;
}

const thumbnailLoads = new WeakMap<Element, () => void>();
let thumbnailObserver: IntersectionObserver | undefined;

function FontThumbnail({ blob, name }: { blob?: Blob; name: string }) {
  const { bitmap, family, thumbnail } = useFontAsset(blob, name);
  if (bitmap && thumbnail) return <BitmapSample data={bitmap} text={thumbnail} decorative />;
  if (family && thumbnail) return <span className="debug-font-thumbnail-text" style={{ fontFamily: family }}>{thumbnail}</span>;
  return <TextAaIcon size={29} weight="duotone" />;
}

function AssetThumbnail({ entry, runtime, revision }: { entry: Entry; runtime?: Runtime; revision: number }) {
  const name = nameOf(entry);
  const image = fileKind(name) === 'image';
  const preview = useRef<HTMLSpanElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [near, setNear] = useState(false);
  useEffect(() => {
    const element = preview.current;
    if (!element || near) return;
    thumbnailObserver ??= new IntersectionObserver((entries, observer) => {
      for (const item of entries) {
        if (!item.isIntersecting) continue;
        thumbnailLoads.get(item.target)?.();
        observer.unobserve(item.target);
      }
    });
    thumbnailLoads.set(element, () => setNear(true));
    thumbnailObserver.observe(element);
    return () => {
      thumbnailObserver?.unobserve(element);
      thumbnailLoads.delete(element);
    };
  }, [near]);
  const { value } = useResult(async (signal) => {
    if (!near) return;
    const blob = await readEntry(entry, runtime, signal);
    if (signal.aborted) return;
    return image ? { pixels: await readThumbnail(blob, name, 120) } : { blob };
  }, [near, image, entry.scope, entry.path, entry.scope === 'local' ? entry.blob : undefined, runtime, revision]);
  const pixels = value?.pixels;
  useEffect(() => { if (canvas.current && pixels) pixelCanvas(pixels, canvas.current); }, [pixels]);

  return <span ref={preview} aria-hidden="true" className="debug-resource-thumbnail" data-image={!!pixels}>
    {pixels ? <canvas ref={canvas} /> : image
      ? <ImageIcon size={29} weight="duotone" />
      : <FontThumbnail blob={value?.blob} name={name} />}
  </span>;
}

function AssetDetail({ entry, runtime, revision, openFont, openNode }: {
  entry: Entry; runtime?: Runtime; revision: number;
  openFont: (file: InputFile) => void; openNode: (id: number) => void;
}) {
  const name = nameOf(entry);
  const format = fileFormat(name);
  const kind = fileKind(name);
  const file = useResult((signal) => readEntry(entry, runtime, signal),
    [entry.path, entry.scope, entry.scope === 'local' ? entry.blob : undefined, runtime, revision]);
  const decoded = useResult(async () => kind === 'image' && file.value ? readImage(file.value, name) : undefined,
    [file.value, kind, name]);
  const font = useFontAsset(kind === 'font' ? file.value : undefined, name);
  const dimensions = decoded.value ?? (entry.scope === 'runtime' ? entry : undefined);
  const uses = entry.scope === 'runtime' ? entry.uses : undefined;

  return <div className="debug-resource-asset-detail" data-convert={!!decoded.value}>
    <section className="debug-resource-section">
      <h2>{name}</h2>
      {decoded.value && <PixelPreview pixels={decoded.value} label={name} />}
      <DetailRows fields={[
        ['来源', groups[entry.scope]], ['路径', <code>{entry.path}</code>],
        ['格式', format.toUpperCase()], ['大小', formatBytes(entry.size)],
        ...(dimensions ? [['尺寸', `${dimensions.width} × ${dimensions.height} px`] as [string, string]] : []),
        ...(dimensions && (format === 'bin' || format === 'bin.lz4') ? [['像素格式', 'ARGB8888'] as [string, string]] : []),
        ...(dimensions && format === 'bin.lz4'
          ? [['解包后大小', formatBytes(dimensions.width * dimensions.height * 4 + 12)] as [string, string]] : []),
        ...(font.bitmap && font.repertoire ? [
          ['字符集', repertoireLabels[font.repertoire]], ['字形数', String(font.bitmap.glyphs.length)], ['行高', font.bitmap.lineHeight + ' px'],
        ] as [string, string][] : []),
      ]} />
      {kind === 'font' && file.value && <FontSpecimen font={font} />}
      {(file.pending || (kind === 'image' && file.value && decoded.pending)) && <Message>正在读取资源…</Message>}
      {(file.error || decoded.error) && <Message error>{file.error || decoded.error}</Message>}
      <div className="debug-resource-actions">
        <Action disabled={!file.value} onPress={() => { if (file.value) downloadBlob(file.value, name); }}>下载原件</Action>
        {['font', 'ttf', 'otf'].includes(format) && <Action disabled={!file.value}
          onPress={() => { if (file.value) openFont({ name, blob: file.value }); }}>在字形工具中打开</Action>}
      </div>
      {uses?.length ? <div className="debug-resource-uses">
        <h3>当前画面的引用</h3>
        {uses.map((node) => <Button key={node.id} variant="ghost" className="debug-sidebar-row" onPress={() => openNode(node.id)}>
          <span>{nodeName(node)}</span><small>{node.width} × {node.height}</small>
        </Button>)}
      </div> : null}
    </section>
    {decoded.value && <BitmapTool name={name} pixels={decoded.value} />}
  </div>;
}

type Scope = 'all' | 'visible' | keyof typeof groups;

export function AssetBrowser({ active, entries, error, truncated, runtime, nodes, revision, openFont, openNode }: {
  active: boolean; entries?: ResourceFile[]; error: boolean; truncated?: boolean; runtime?: Runtime;
  nodes: PreviewNode[]; revision: number; openFont: (file: InputFile) => void; openNode: (id: number) => void;
}) {
  const [search, setSearch] = useState('');
  const [scope, setScope] = useState<Scope>('all');
  const [kind, setKind] = useState<(typeof kinds)[number][0]>('all');
  const [selected, setSelected] = useState<string>();
  const [local, setLocal] = useState<LocalBitmap>();
  const [importError, setImportError] = useState('');
  const [dragging, setDragging] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const runtimeEntries = useMemo(() => !active ? [] : (runtime?.resources?.() ?? []), [runtime, nodes, active]);
  const filters: [Scope, string][] = [['all', '全部来源'], ['visible', '当前画面'], ['runtime', '运行时'],
    ['project', '项目'], ['library', 'Aeris UI']];
  if (local) filters.push(['local', '已导入']);

  const { shown, counts } = useMemo(() => {
    const used = new Map<string, PreviewNode[]>();
    let imageObjects = 0;
    if (!active) return { shown: [] as Entry[], counts: { imageObjects, bitmaps: 0 } };
    for (const node of nodes) {
      if (node.hidden) continue;
      if (node.kind === 2) imageObjects++;
      for (const bitmap of node.bitmaps ?? []) {
        const list = used.get(bitmap) ?? [];
        list.push(node);
        used.set(bitmap, list);
      }
    }
    const current = runtimeEntries.map((bitmap): RuntimeBitmap => ({
      ...bitmap, scope: 'runtime', path: bitmap.name, uses: used.get(bitmap.name),
    })).sort((a, b) => (b.uses?.length ?? 0) - (a.uses?.length ?? 0) || a.path.localeCompare(b.path));
    const query = search.trim().toLowerCase();
    const shown = [...(local ? [local] : []), ...current, ...(entries ?? [])].filter((entry) =>
      (scope === 'all' || scope === entry.scope || (scope === 'visible' && entry.scope === 'runtime' && entry.uses?.length))
      && (kind === 'all' || fileKind(entry.path) === kind) && entry.path.toLowerCase().includes(query));
    return { shown, counts: { imageObjects, bitmaps: used.size } };
  }, [entries, runtimeEntries, nodes, scope, kind, search, active, local]);

  const selectedEntry = shown.find((entry) => entryId(entry) === selected);
  const currentGroups = Object.entries(groups).map(([group, label]) => ({
    group, label, entries: shown.filter((entry) => entry.scope === group),
  })).filter(({ entries }) => entries.length);

  useEffect(() => {
    if (!active || !selected) return;
    list.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active, selected]);

  function importImage({ name, blob }: InputFile) {
    if (!supportsImage(name)) {
      setImportError('请导入图片、LVGL .bin 或 Aeris .bin.lz4。');
      return;
    }
    const entry: LocalBitmap = { scope: 'local', path: name, size: blob.size, blob };
    setLocal(entry);
    setSelected(entryId(entry));
    setScope('local');
    setKind('all');
    setSearch('');
    setImportError('');
  }

  return <div className="debug-resource-browser" hidden={!active}
    data-selected={!!selectedEntry} data-dragging={dragging} onDragOver={(event) => {
      if (!event.dataTransfer.types.includes('Files')) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'copy';
      setDragging(true);
    }} onDragLeave={(event) => {
      if (!(event.relatedTarget instanceof Node) || !event.currentTarget.contains(event.relatedTarget)) setDragging(false);
    }} onDrop={(event) => {
      const [blob] = event.dataTransfer.files;
      setDragging(false);
      if (!blob) return;
      event.preventDefault();
      importImage({ name: blob.name, blob });
    }}>
    <div className="debug-panel-surface debug-resource-browser-surface">
      <div className="debug-resource-filters">
        <div className="debug-search debug-resource-search"><MagnifyingGlassIcon size={15} aria-hidden="true" />
          <Input aria-label="搜索资源" placeholder="搜索资源" value={search} onChange={(event) => setSearch(event.currentTarget.value)} />
        </div>
        <div className="debug-resource-filter-row">
          <ResourceSelect compact label="资源来源" value={scope} options={filters} onChange={setScope} />
          <ResourceSelect compact label="资源类型" value={kind} options={kinds} onChange={setKind} />
          <FilePicker compact label="导入图片" accept={imageAccept} onChange={importImage} />
        </div>
      </div>
      {importError && <div className="debug-resource-import-error"><Message error>{importError}</Message></div>}
      <ScrollPane className="debug-resource-grid-scroll" contentClassName="debug-resource-grid-content"
        viewport={{ ref: list, role: 'region', 'aria-label': '资源网格' }}>
        {!entries && !error && <Message>正在读取项目资源…</Message>}
        {error && <Message error>无法读取项目资源。</Message>}
        {truncated && <Message>文件列表已达到显示上限。</Message>}
        {entries && !shown.length && <Message>没有匹配的资源。</Message>}
        {currentGroups.map(({ group, label, entries }) => <section key={group}>
          <h2>{label}</h2>
          <ul className="debug-resource-grid">
            {entries.map((entry) => {
              const id = entryId(entry);
              const opened = id === selected;
              return <li key={id}><Button variant="ghost" className="debug-resource-tile" aria-pressed={opened}
                onPress={() => setSelected((previous) => previous === id ? undefined : id)}>
                <AssetThumbnail entry={entry} runtime={entry.scope === 'runtime' ? runtime : undefined} revision={revision} />
                <span className="debug-resource-tile-name" title={nameOf(entry)}>{nameOf(entry)}</span>
              </Button></li>;
            })}
          </ul>
        </section>)}
      </ScrollPane>
      <div className="debug-resource-path">
        {selectedEntry ? <>{groups[selectedEntry.scope]}<span aria-hidden="true">›</span><span>{selectedEntry.path}</span></>
          : <>{shown.length} 项资源<span aria-hidden="true">·</span>当前画面 {counts.imageObjects} 个图片对象、{counts.bitmaps} 个引用位图</>}
      </div>
    </div>
    {selectedEntry && <ScrollPane key={entryId(selectedEntry)} className="debug-panel-surface debug-resource-details"
      viewport={{ role: 'region', 'aria-label': '资源详情' }}>
      <AssetDetail entry={selectedEntry} runtime={selectedEntry.scope === 'runtime' ? runtime : undefined}
        revision={revision} openFont={openFont} openNode={openNode} />
    </ScrollPane>}
  </div>;
}
