import { Input } from '@heroui/react';
import { MagnifyingGlassIcon } from '@phosphor-icons/react/dist/csr/MagnifyingGlass';
import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { ScrollPane } from '../scroll-pane';
import { Message } from './controls';
import { codePointLabel, type Glyph } from './font';
import { BitmapGlyph, isVisibleCharacter } from './font-preview';

const tileWidth = 64;
const rowHeight = 69;
const gap = 5;
const inset = 8;
const overscan = 2;

function matches(points: number[], query: string) {
  if (!query) return points;
  const hex = /^u\+([0-9a-f]{0,6})$/i.exec(query.trim());
  if (hex) {
    const prefix = hex[1].toUpperCase();
    const code = Number.parseInt(prefix, 16);
    if (points.includes(code)) return [code];
    return points.filter((code) => codePointLabel(code).slice(2).startsWith(prefix));
  }
  const chars = new Set(Array.from(query, (char) => char.codePointAt(0)!));
  return points.filter((code) => chars.has(code));
}

export function GlyphGrid({ points, family, bitmaps, scale, selected, onSelect }: {
  points: number[]; family?: string; bitmaps?: ReadonlyMap<number, Glyph>; scale: number;
  selected: number; onSelect: (code: number) => void;
}) {
  const viewport = useRef<HTMLDivElement>(null);
  const focusIndex = useRef<number>(undefined);
  const [query, setQuery] = useState('');
  const [{ width, height }, setViewport] = useState({ width: 0, height: 0 });
  const [scrollTop, setScrollTop] = useState(0);
  const shown = useMemo(() => matches(points, query), [points, query]);

  useLayoutEffect(() => {
    const element = viewport.current;
    if (!element) return;
    const measure = () => setViewport({ width: element.clientWidth, height: element.clientHeight });
    const observer = new ResizeObserver(measure);
    measure();
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const columns = Math.max(1, Math.floor((width - inset * 2 + gap) / (tileWidth + gap)));
  const rows = Math.ceil(shown.length / columns);
  const totalHeight = Math.max(0, rows * rowHeight - gap) + inset * 2;
  const currentTop = Math.min(scrollTop, Math.max(0, totalHeight - height));
  const first = Math.max(0, Math.floor((currentTop - inset) / rowHeight) - overscan);
  const last = Math.min(rows, Math.ceil((currentTop + height - inset) / rowHeight) + overscan);
  const start = first * columns;
  const visible = shown.slice(start, last * columns);

  useLayoutEffect(() => {
    if (focusIndex.current === undefined) return;
    const element = viewport.current?.querySelector<HTMLButtonElement>(`[data-glyph-index="${focusIndex.current}"]`);
    if (element) {
      element.focus({ preventScroll: true });
      focusIndex.current = undefined;
    }
  });

  function navigate(event: KeyboardEvent<HTMLDivElement>) {
    const element = viewport.current;
    if (!element || !shown.length) return;
    const focused = (event.target as HTMLElement).closest<HTMLElement>('[data-glyph-index]');
    const current = focused ? Number(focused.dataset.glyphIndex) : shown.indexOf(selected);
    let next: number;
    switch (event.key) {
      case 'ArrowLeft': next = current - 1; break;
      case 'ArrowRight': next = current + 1; break;
      case 'ArrowUp': next = current - columns; break;
      case 'ArrowDown': next = current < 0 ? 0 : current + columns; break;
      case 'Home': next = 0; break;
      case 'End': next = shown.length - 1; break;
      default: return;
    }
    event.preventDefault();
    const index = Math.max(0, Math.min(shown.length - 1, next));
    const rowTop = Math.floor(index / columns) * rowHeight + inset;
    const rowBottom = rowTop + rowHeight - gap;
    if (rowTop < element.scrollTop) element.scrollTop = rowTop - inset;
    if (rowBottom > element.scrollTop + element.clientHeight) element.scrollTop = rowBottom - element.clientHeight + inset;
    const button = element.querySelector<HTMLButtonElement>(`[data-glyph-index="${index}"]`);
    if (button) button.focus({ preventScroll: true });
    else focusIndex.current = index;
    setScrollTop(element.scrollTop);
    onSelect(shown[index]);
  }

  return <section className="debug-panel-surface debug-font-characters" aria-label="字符预览">
    <header className="debug-panel-toolbar debug-font-grid-toolbar">
      <div className="debug-font-grid-title">
        <h2>字符预览</h2><span>{query ? `${shown.length} / ${points.length}` : points.length} 个字符</span>
      </div>
      <div className="debug-search debug-font-search">
        <MagnifyingGlassIcon size={15} aria-hidden="true" />
        <Input aria-label="搜索字符或 Unicode 码位" placeholder="字符或 U+ 码位" value={query} onChange={(event) => {
          if (viewport.current) viewport.current.scrollTop = 0;
          setScrollTop(0);
          setQuery(event.currentTarget.value);
        }} />
      </div>
    </header>
    <ScrollPane className="debug-font-grid-scroll" viewport={{
      ref: viewport, role: 'region', 'aria-label': '字符网格', tabIndex: 0,
      onScroll: (event) => setScrollTop(event.currentTarget.scrollTop), onKeyDown: navigate,
    }}>
      {shown.length ? <div className="debug-font-grid-track" style={{ height: totalHeight }}>
        <ul className="debug-font-grid" aria-label="字符" style={{
          gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
          gridAutoRows: rowHeight - gap, top: inset + first * rowHeight, insetInline: inset, gap,
        }}>
          {visible.map((code, index) => {
            const char = String.fromCodePoint(code);
            const label = codePointLabel(code);
            const glyph = bitmaps?.get(code);
            return <li key={code} aria-posinset={start + index + 1} aria-setsize={shown.length}>
              <button type="button" className="debug-font-glyph-tile" data-glyph-index={start + index}
                aria-label={isVisibleCharacter(char) ? char + ' · ' + label : label}
                aria-pressed={code === selected} onClick={() => onSelect(code)}>
                <span className="debug-font-glyph-art" style={{ fontFamily: family }} aria-hidden="true">
                  {glyph ? <BitmapGlyph glyph={glyph} scale={scale} /> : isVisibleCharacter(char) ? char : null}
                </span>
                <span className="debug-font-code">{label}</span>
              </button>
            </li>;
          })}
        </ul>
      </div> : <div className="debug-resource-section"><Message>没有匹配的字符。</Message></div>}
    </ScrollPane>
  </section>;
}
