import { Button } from '@heroui/react';
import { CaretDownIcon } from '@phosphor-icons/react/dist/csr/CaretDown';
import { FileCodeIcon } from '@phosphor-icons/react/dist/csr/FileCode';
import { FolderIcon } from '@phosphor-icons/react/dist/csr/Folder';
import { FolderOpenIcon } from '@phosphor-icons/react/dist/csr/FolderOpen';
import { SidebarSimpleIcon } from '@phosphor-icons/react/dist/csr/SidebarSimple';
import { XIcon } from '@phosphor-icons/react/dist/csr/X';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Smooth } from './smooth';
import { ScrollPane } from './scroll-pane';
import { type SourceRoot, type SourceTarget } from './diagnostics';
import './sources.css';

type Entry = { name: string; directory: boolean };
type Directory = { entries: Entry[]; initial?: string };
type Source = { name: string; text: string };
type FileTab = { root: string; path: string; scrollLeft: number; scrollTop: number };
type Listing = (Directory | { error: string }) & { scene: string; root: string };

async function request<T>(params: Record<string, string>, signal: AbortSignal): Promise<T> {
  const result = await fetch('/devbox-source?' + new URLSearchParams(params), { signal, cache: 'no-store' });
  if (result.status === 413) throw new Error('文件超过 1 MiB，无法预览。');
  if (result.status === 415) throw new Error('此文件不是文本。');
  if (!result.ok) throw new Error('无法读取此路径。');
  return result.json();
}

function useDirectory(root: string, directory: string, scene: string, revision: number, enabled = true) {
  const [listing, setListing] = useState<Listing>();
  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();
    void request<Directory>({ root, directory, scene }, controller.signal)
      .then((data) => { if (!controller.signal.aborted) setListing({ ...data, scene, root }); })
      .catch((error: Error) => { if (!controller.signal.aborted) setListing({ error: error.message, scene, root }); });
    return () => controller.abort();
  }, [root, directory, scene, revision, enabled]);
  return listing?.root === root ? listing : undefined;
}

type TreeProps = {
  root: string;
  scene: string;
  revision: number;
  active?: string;
  open: (path: string) => void;
};

function DirectoryRows({ listing, path, depth, ...tree }: TreeProps & { listing?: Listing; path: string; depth: number }) {
  if (!listing) return <p className="debug-source-message">正在读取文件…</p>;
  if ('error' in listing) return <p role="alert" className="debug-source-message">{listing.error}</p>;
  if (!listing.entries.length) return <p className="debug-source-message">没有可浏览的文件</p>;
  return <ul className="debug-source-list">
    {listing.entries.map((entry) => {
      const child = path ? `${path}/${entry.name}` : entry.name;
      return <li key={child}>{entry.directory
        ? <Folder {...tree} path={child} name={entry.name} depth={depth} />
        : <Button variant="ghost" className="debug-sidebar-row debug-source-row" data-path={child}
          data-active={tree.active === child} aria-current={tree.active === child ? 'true' : undefined}
          onPress={() => tree.open(child)} style={{ paddingInlineStart: depth * 12 + 20 }}>
          <FileCodeIcon size={15} aria-hidden="true" /><span title={child}>{entry.name}</span>
        </Button>}
      </li>;
    })}
  </ul>;
}

function Folder({ path, name, depth, ...tree }: TreeProps & { path: string; name: string; depth: number }) {
  const [expanded, setExpanded] = useState<boolean>();
  const open = expanded ?? Boolean(tree.active?.startsWith(path + '/'));
  const Icon = open ? FolderOpenIcon : FolderIcon;
  return <>
    <Button variant="ghost" className="debug-sidebar-row debug-source-row" data-path={path} aria-expanded={open}
      data-expanded={open} onPress={() => setExpanded(!open)} style={{ paddingInlineStart: depth * 12 + 6 }}>
      <CaretDownIcon className="debug-source-caret" size={10} weight="bold" aria-hidden="true" />
      <Icon size={15} aria-hidden="true" /><span title={path}>{name}</span>
    </Button>
    {open && <FolderContents {...tree} path={path} depth={depth + 1} />}
  </>;
}

function FolderContents({ path, depth, ...tree }: TreeProps & { path: string; depth: number }) {
  const listing = useDirectory(tree.root, path, tree.scene, tree.revision);
  return <DirectoryRows {...tree} listing={listing} path={path} depth={depth} />;
}

function SourceCode({ source, tab, reveal, onReveal }: {
  source: Source; tab: FileTab; reveal?: SourceTarget; onReveal: (target: SourceTarget) => void;
}) {
  const [markup, setMarkup] = useState<string>();
  const view = useRef<HTMLDivElement>(null);
  const code = useRef<HTMLPreElement>(null);
  const [line, setLine] = useState<{ line: number; top: number; height: number }>();
  const lines = source.text.split('\n').length;
  useEffect(() => {
    let current = true;
    setMarkup(undefined);
    void import('./source-highlight')
      .then(({ highlight }) => { if (current) setMarkup(highlight(source.name, source.text)); })
      .catch(() => {});
    return () => { current = false; };
  }, [source]);
  useEffect(() => {
    if (view.current) view.current.scrollTo(tab.scrollLeft, tab.scrollTop);
  }, [tab]);
  useLayoutEffect(() => {
    if (!reveal || !view.current || !code.current) return;
    const viewport = view.current;
    if (reveal.line && reveal.line <= lines) {
      const style = getComputedStyle(code.current);
      const height = Number.parseFloat(style.lineHeight);
      const top = (reveal.line - 1) * height + Number.parseFloat(style.paddingTop);
      setLine({ line: reveal.line, top, height });
      viewport.scrollTo(0, code.current.offsetTop + top - viewport.clientHeight / 3);
    } else setLine(undefined);
    viewport.focus({ preventScroll: true });
    onReveal(reveal);
  }, [reveal, lines, onReveal]);
  return <ScrollPane className="debug-source-scroll" orientation="both"
    viewport={{ ref: view, role: 'region', tabIndex: 0, 'aria-label': source.name, onScroll: (event) => {
      tab.scrollLeft = event.currentTarget.scrollLeft;
      tab.scrollTop = event.currentTarget.scrollTop;
    } }}>
    <div className="debug-source-code">
      <pre className="debug-source-lines" aria-hidden="true">{Array.from({ length: lines }, (_, index) => index + 1).join('\n')}</pre>
      {line && line.line <= lines && <div className="debug-source-line-highlight" aria-hidden="true"
        data-line={line.line} style={{ top: line.top, height: line.height }} />}
      <pre ref={code}><code>{markup === undefined ? source.text : <span dangerouslySetInnerHTML={{ __html: markup }} />}{'\n'}</code></pre>
    </div>
  </ScrollPane>;
}

const tabKey = (root: string, path: string) => JSON.stringify([root, path]);

export function Sources({ title, scene, revision, hidden, roots, target, onTargetConsumed }: {
  title: string; scene: string; revision: number; hidden: boolean; roots: SourceRoot[];
  target?: SourceTarget; onTargetConsumed: (target: SourceTarget) => void;
}) {
  const [selectedRoot, setSelectedRoot] = useState('app');
  const rootId = roots.some(({ id }) => id === selectedRoot) ? selectedRoot : 'app';
  const root = useDirectory(rootId, '', scene, revision, !hidden);
  const [tabs, setTabs] = useState<FileTab[]>([]);
  const [active, setActive] = useState<string>();
  const [treeVisible, setTreeVisible] = useState(true);
  const [document, setDocument] = useState<{ key: string; revision: number; source?: Source; error?: string }>();
  const [notice, setNotice] = useState('');
  const previousScene = useRef<string>(undefined);
  const activeTab = useRef<HTMLDivElement>(null);
  const tab = tabs.find(({ path, root }) => tabKey(root, path) === active);
  const initial = root && !('error' in root) ? root.initial : undefined;

  function open(root: string, path: string) {
    const key = tabKey(root, path);
    setTabs((current) => current.some((item) => tabKey(item.root, item.path) === key)
      ? current : [...current, { root, path, scrollLeft: 0, scrollTop: 0 }]);
    setSelectedRoot(root);
    setActive(key);
  }

  useEffect(() => {
    if (hidden || !target) return;
    previousScene.current = scene;
    setNotice('');
    open(target.root, target.file);
  }, [hidden, target, scene]);

  useEffect(() => {
    if (target || hidden || rootId !== 'app' || !root || 'error' in root || root.scene !== scene || previousScene.current === scene) return;
    previousScene.current = scene;
    if (initial) open('app', initial);
  }, [hidden, root, rootId, initial, scene, target]);

  useEffect(() => {
    if (hidden || !tab) return;
    const key = tabKey(tab.root, tab.path);
    const controller = new AbortController();
    void request<Source>({ root: tab.root, file: tab.path }, controller.signal)
      .then((source) => { if (!controller.signal.aborted) setDocument({ key, revision, source }); })
      .catch((error: Error) => { if (!controller.signal.aborted) setDocument({ key, revision, error: error.message }); });
    return () => controller.abort();
  }, [tab, hidden, revision]);

  useEffect(() => {
    if (!hidden) activeTab.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active, hidden]);

  function close(key: string) {
    const index = tabs.findIndex((item) => tabKey(item.root, item.path) === key);
    setTabs((current) => current.filter((_, i) => i !== index));
    if (active !== key) return;
    const neighbor = tabs[index + 1] ?? tabs[index - 1];
    setActive(neighbor ? tabKey(neighbor.root, neighbor.path) : undefined);
    if (neighbor) setSelectedRoot(neighbor.root);
  }

  const shown = document?.key === active && document?.revision === revision ? document : undefined;
  const reveal = target && tabKey(target.root, target.file) === active ? target : undefined;
  useEffect(() => {
    if (!hidden && reveal && shown?.error) {
      activeTab.current?.querySelector('button')?.focus();
      onTargetConsumed(reveal);
    }
  }, [hidden, reveal, shown?.error, onTargetConsumed]);
  return <section className="debug-sources" aria-label="项目源代码" hidden={hidden} data-tree={treeVisible}>
    <Smooth radius={8}><div className="debug-panel-toolbar debug-source-toolbar">
      <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label={treeVisible ? '隐藏文件树' : '显示文件树'}
        aria-pressed={treeVisible} onPress={() => setTreeVisible(!treeVisible)}><SidebarSimpleIcon size={16} aria-hidden="true" /></Button></Smooth>
      {roots.length > 1 && <select aria-label="源码根目录" value={rootId}
        onChange={(event) => setSelectedRoot(event.currentTarget.value)}>
        {roots.map(({ id, label }) => <option key={id} value={id}>{label}</option>)}
      </select>}
      {tabs.length > 0 && <span className="debug-panel-divider" aria-hidden="true" />}
      <ScrollPane className="debug-source-tab-scroll" contentClassName="debug-source-tabs" orientation="horizontal"
        showBars={false} viewport={{ role: 'group', 'aria-label': '已打开的文件' }}>
        {tabs.map(({ root, path }) => {
          const name = path.split('/').at(-1);
          const key = tabKey(root, path);
          const selected = key === active;
          return <Smooth radius="capsule" key={key}><div className="debug-source-tab" title={path} data-active={selected} ref={selected ? activeTab : undefined}>
            <Smooth radius="capsule"><Button variant="ghost" className="debug-pill" data-path={path} aria-pressed={selected} onPress={() => { setSelectedRoot(root); setActive(key); setNotice(''); }}>
              <span>{name}</span>
            </Button></Smooth>
            <Smooth radius="capsule"><Button isIconOnly variant="ghost" className="debug-source-close" aria-label={`关闭 ${name}`} onPress={() => close(key)}>
              <XIcon size={12} weight="bold" aria-hidden="true" />
            </Button></Smooth>
          </div></Smooth>;
        })}
      </ScrollPane>
    </div></Smooth>
    {treeVisible && !hidden && <ScrollPane className="debug-panel-surface" contentClassName="debug-source-tree"
      viewport={{ role: 'navigation', 'aria-label': '项目文件' }}>
      <div className="debug-source-project" title={title}>{title}</div>
      <DirectoryRows listing={root} path="" depth={0} root={rootId} scene={scene} revision={revision} active={tab?.root === rootId ? tab.path : undefined}
        open={(path) => { setNotice(''); open(rootId, path); }} />
    </ScrollPane>}
    <Smooth radius={8}><div className="debug-panel-surface debug-source-view">
      {tab && shown?.source ? <SourceCode key={active} source={shown.source} tab={tab} reveal={hidden ? undefined : reveal}
        onReveal={(target) => {
          if (target.line && target.line > shown.source!.text.split('\n').length) setNotice('目标行已不在当前文件中。');
          onTargetConsumed(target);
        }} /> :
        <p className="debug-source-message" role={shown?.error ? 'alert' : 'status'}>
          {shown?.error ?? (tab ? '正在读取源代码…' : '从文件树选择文件')}
        </p>}
      {tab && <div className="debug-source-footer" title={tab.path}>
        {roots.find(({ id }) => id === tab.root)?.label} / {tab.path}
        {notice && <span role="status"> · {notice}</span>}
      </div>}
    </div></Smooth>
  </section>;
}
