import { Button } from '@heroui/react';
import { ArrowClockwiseIcon } from '@phosphor-icons/react/dist/csr/ArrowClockwise';
import { useEffect, useState } from 'react';
import { DevToolsTabs } from './devtools-tabs';
import type { DeviceProfile, PreviewNode, PreviewWindow } from './preview';
import { ScrollPane } from './scroll-pane';
import { Smooth } from './smooth';
import { AssetBrowser } from './resources/asset-browser';
import type { InputFile } from './resources/controls';
import type { ResourceFile } from './resources/files';
import { FontTool } from './resources/font-tool';
import { ThemeTool, type ProjectTheme } from './resources/theme-tool';
import './resources.css';

const tools = ['资源浏览', '主题生成', '字形工具'] as const;
type Tool = (typeof tools)[number];
type Catalog = { entries: ResourceFile[]; theme?: ProjectTheme; truncated: boolean };

type Props = {
  hidden: boolean; revision: number; device: DeviceProfile; scene?: string; build?: number | null; ready: boolean;
  nodes: PreviewNode[]; runtime?: NonNullable<PreviewWindow['aerisDebugger']>; onInspect: (id: number) => void;
};

export function ResourcesPanel({ hidden, revision, device, scene, build, ready, nodes, runtime, onInspect }: Props) {
  const [tool, setTool] = useState<Tool>('资源浏览');
  const [catalog, setCatalog] = useState<Catalog>();
  const [catalogError, setCatalogError] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [fontFile, setFontFile] = useState<InputFile>();
  const browsing = !hidden && tool === '资源浏览';

  useEffect(() => {
    if (hidden) return;
    const controller = new AbortController();
    setCatalogError(false);
    void fetch('/devbox-resources', { signal: controller.signal, cache: 'no-store' })
      .then(async (response) => {
        if (!response.ok) throw new Error();
        const value: Catalog = await response.json();
        if (!controller.signal.aborted) setCatalog(value);
      })
      .catch(() => { if (!controller.signal.aborted) setCatalogError(true); });
    return () => controller.abort();
  }, [hidden, revision, refresh]);

  return <section className="debug-resources" aria-label="资源内容" hidden={hidden}>
    <Smooth radius={8}><div className="debug-panel-toolbar debug-resource-toolbar">
      <DevToolsTabs label="资源工具" tabs={tools} value={tool} onChange={setTool} />
      {tool === '资源浏览' && <>
        <span className="debug-panel-divider" aria-hidden="true" />
        <Smooth radius={6}><Button isIconOnly variant="ghost" className="debug-icon" aria-label="刷新资源"
          onPress={() => setRefresh((value) => value + 1)}><ArrowClockwiseIcon size={16} aria-hidden="true" /></Button></Smooth>
      </>}
    </div></Smooth>
    <AssetBrowser active={browsing} entries={catalog?.entries} error={catalogError} truncated={catalog?.truncated}
      runtime={runtime} nodes={nodes} revision={revision + refresh} openNode={onInspect}
      openFont={(file) => { setFontFile(file); setTool('字形工具'); }} />
    <ThemeTool active={!hidden && tool === '主题生成'} theme={catalog?.theme}
      baseline={runtime?.theme?.()} onSaved={(theme) => setCatalog((current) => current && { ...current, theme })} device={device}
      scene={scene} build={build} ready={ready} />
    <ScrollPane className={'debug-panel-surface debug-resource-tool' + (tool !== '字形工具' ? ' debug-resource-inactive' : '')}
      viewport={{ role: 'region', 'aria-label': '字形工具' }}>
      <FontTool file={fontFile} onFile={setFontFile} />
    </ScrollPane>
  </section>;
}
