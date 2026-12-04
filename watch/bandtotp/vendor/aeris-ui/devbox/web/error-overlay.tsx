import { ScrollArea } from '@claralight-design/react';
import { CardStack } from '@lesetong/cardstack';
import '@lesetong/cardstack/style.css';
import { BookOpenIcon } from '@phosphor-icons/react/dist/csr/BookOpen';
import { CaretLeftIcon } from '@phosphor-icons/react/dist/csr/CaretLeft';
import { CaretRightIcon } from '@phosphor-icons/react/dist/csr/CaretRight';
import { CheckIcon } from '@phosphor-icons/react/dist/csr/Check';
import { ClipboardTextIcon } from '@phosphor-icons/react/dist/csr/ClipboardText';
import { CopySimpleIcon } from '@phosphor-icons/react/dist/csr/CopySimple';
import { FileCodeIcon } from '@phosphor-icons/react/dist/csr/FileCode';
import { SpinnerGapIcon } from '@phosphor-icons/react/dist/csr/SpinnerGap';
import { WarningCircleIcon } from '@phosphor-icons/react/dist/csr/WarningCircle';
import { WarningDiamondIcon } from '@phosphor-icons/react/dist/csr/WarningDiamond';
import { XCircleIcon } from '@phosphor-icons/react/dist/csr/XCircle';
import { XIcon } from '@phosphor-icons/react/dist/csr/X';
import { Fragment, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { aerisUiReferences, filePosition, fileRange, isRepairNote, repairNotes,
  type Diagnostic, type DiagnosticProject, type Issues, type IssueTab, type SourceRoot } from './diagnostics';
import './error-overlay.css';

const sharpCard = { blur: 0 };

function codeFrameOpacity(rows: Diagnostic['codeFrame'], target?: number) {
  const marked = rows.filter(({ line, highlight }) => highlight || line === target);
  const first = marked[0]?.line, last = marked.at(-1)?.line;
  return (line: number) => {
    if (first === undefined || last === undefined) return 1;
    if (line < first) return 1 - .6 * (first - line) / (first - rows[0].line);
    if (line > last) return 1 - .6 * (line - last) / (rows[rows.length - 1].line - last);
    return 1;
  };
}

function RepairOptions({ issue, roots }: { issue: Diagnostic; roots: SourceRoot[] }) {
  const components = aerisUiReferences(issue, roots);
  return <section className="debug-issue-repair" aria-label="可能的修复方式">
    <h3>可能的修复方式</h3>
    {components.length > 0 && <p className="debug-issue-repair-components">
      <strong>相关 AerisUI 组件或 API</strong>{' '}
      {components.map((component, index) => <Fragment key={component}>
        {index > 0 && '、'}<code>{component}</code>
      </Fragment>)}
    </p>}
    <ul>
      {repairNotes(issue).map(({ message, edits }, index) => <li key={index}>
        <p>{message.split(/`([^`\r\n]+)`/g).map((part, index) =>
          index % 2 ? <code key={index}>{part}</code> : part)}</p>
        {!!edits?.length && <ul className="debug-issue-repair-edits">
          {edits.map(({ location, replacement, hasPlaceholders }, index) => <li key={index}>
            <p>{location && <><code>{fileRange(location)}</code>{' '}</>}
              {replacement === '' ? '删除此范围' : hasPlaceholders ? '填写占位内容后替换为' : '建议替换为'}</p>
            {replacement !== '' && <pre>{replacement}</pre>}
          </li>)}
        </ul>}
      </li>)}
    </ul>
  </section>;
}

function Action({ label, icon: Icon, feedback, disabled, withLabel, onClick }: {
  label: string;
  icon: typeof CopySimpleIcon;
  feedback?: string;
  disabled?: boolean;
  withLabel?: boolean;
  onClick: () => void;
}) {
  const Glyph = feedback === '已复制' ? CheckIcon : feedback === '复制失败' ? XCircleIcon
    : feedback === '复制中…' ? SpinnerGapIcon : Icon;
  return <button type="button" className={withLabel ? 'debug-issue-pill' : 'debug-issue-icon'} aria-label={label} aria-disabled={disabled}
    title={disabled ? '此位置无法在工作台中浏览' : feedback ?? label} onClick={disabled ? undefined : onClick}>
    <Glyph size={16} aria-hidden="true" />
    {withLabel && <span>{label}</span>}
  </button>;
}

type Props = {
  open: boolean;
  issues: Issues;
  tab: IssueTab;
  index: number;
  roots: SourceRoot[];
  project?: DiagnosticProject;
  copyLabel: string;
  issueCopyLabel?: string;
  onTab: (tab: IssueTab) => void;
  onIndex: (index: number) => void;
  onClose: () => void;
  onCopy: (issue: Diagnostic) => void;
  onCopyPrompt: () => void;
  onSource: (issue: Diagnostic) => void;
};
export function ErrorOverlay({ open, issues, tab, index, roots, project, copyLabel, issueCopyLabel,
  onTab, onIndex, onClose, onCopy, onCopyPrompt, onSource }: Props) {
  const titleId = useId(), descriptionId = useId(), tabsId = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const deck = useRef<HTMLDivElement>(null), title = useRef<HTMLHeadingElement>(null);
  const focusOnOpen = useRef(false);
  const [macOS] = useState(() => /Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints < 2);
  const [size, setSize] = useState<{ width: number; height: number }>();
  const activeIssues = issues[tab];
  const issue = activeIssues[index];
  // Retain the last visible deck for the dialog's closing fade.
  const [lastPage, setLastPage] = useState({ tab, issues: activeIssues, index });
  if (issue && (lastPage.tab !== tab || lastPage.issues !== activeIssues || lastPage.index !== index)) {
    setLastPage({ tab, issues: activeIssues, index });
  }
  const page = issue ? { tab, issues: activeIssues, index } : lastPage;
  const shown = page.issues[page.index];
  const count = page.issues.length;
  const availableTabs = (['errors', 'warnings'] as const).filter((name) => issues[name].length);

  useLayoutEffect(() => {
    const element = dialog.current;
    if (!element) return;
    if (!open || !issue) {
      focusOnOpen.current = false;
      if (element.open) element.close();
      return;
    }
    if (!element.open) {
      focusOnOpen.current = true;
      element.showModal();
    }
  }, [open, issue]);

  useLayoutEffect(() => {
    if (!open || !deck.current) return;
    const element = deck.current;
    const measure = () => {
      const width = element.clientWidth, height = element.clientHeight;
      if (width && height) setSize((current) => current?.width === width && current.height === height ? current : { width, height });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    measure();
    return () => observer.disconnect();
  }, [open]);

  useLayoutEffect(() => {
    if (!open || !focusOnOpen.current || !title.current) return;
    focusOnOpen.current = false;
    title.current.focus({ preventScroll: true });
  }, [open, size]);

  function selectPage(next: number) {
    if (next >= 0 && next < activeIssues.length && next !== index) onIndex(next);
  }

  if (!shown) return null;
  const close = <Action label="关闭诊断" icon={XIcon} onClick={onClose} />;
  return createPortal(<dialog ref={dialog} className="debug-issue-dialog"
    aria-labelledby={titleId} aria-describedby={descriptionId} aria-modal="true"
    onCancel={(event) => { event.preventDefault(); onClose(); }}
    onKeyDown={(event) => {
      if (event.key === 'Tab') {
        const items = [...event.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled), a[href], [tabindex="0"]')]
          .filter((element) => element.tabIndex >= 0 && element.getClientRects().length > 0 && !element.closest('[inert]'));
        const edge = event.shiftKey ? items[0] : items.at(-1);
        if (event.target === title.current || event.target === edge) {
          event.preventDefault();
          (event.shiftKey ? items.at(-1) : items[0])?.focus();
        }
        return;
      }
      if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      const target = event.target as Element;
      if (target.closest('.debug-issue-content') || window.getSelection()?.toString()) return;
      event.preventDefault();
      const delta = event.key === 'ArrowLeft' ? -1 : 1;
      if (target.closest('[role=tablist]')) {
        const next = availableTabs[(availableTabs.indexOf(tab) + delta + availableTabs.length) % availableTabs.length];
        if (next) {
          onTab(next);
          document.getElementById(tabsId + next)?.focus();
        }
      } else selectPage(index + delta);
    }}>
    <div className="debug-issue-area"
      onClick={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <section className="debug-issue-card">
        <header className="debug-issue-nav" data-close-side={macOS ? 'left' : 'right'}>
          {macOS && close}
          <div className="debug-issue-nav-left">
            <div role="tablist" aria-label="诊断类型">
              {availableTabs.map((name) => <button type="button" key={name} id={tabsId + name}
                role="tab" aria-label={`${name === 'errors' ? '错误' : '警告'} ${issues[name].length}`}
                aria-selected={page.tab === name} aria-controls={tabsId + '-panel'} tabIndex={page.tab === name ? 0 : -1}
                data-issue-severity={name === 'errors' ? 'error' : 'warning'} onClick={() => onTab(name)}>
                {name === 'errors' ? <WarningCircleIcon size={16} weight="fill" aria-hidden="true" />
                  : <WarningDiamondIcon size={16} weight="fill" aria-hidden="true" />}
                {issues[name].length}
              </button>)}
            </div>
            {count > 1 && <div className="debug-issue-pagination" aria-label="诊断分页">
              <button type="button" aria-label="上一条诊断" disabled={page.index === 0} onClick={() => selectPage(index - 1)}
                className="debug-issue-icon"><CaretLeftIcon size={14} weight="bold" aria-hidden="true" /></button>
              <span aria-live="polite">{page.index + 1}/{count}</span>
              <button type="button" aria-label="下一条诊断" disabled={page.index >= count - 1} onClick={() => selectPage(index + 1)}
                className="debug-issue-icon"><CaretRightIcon size={14} weight="bold" aria-hidden="true" /></button>
            </div>}
          </div>
          <div className="debug-issue-project">
            {project?.title && <div className="debug-issue-project-name" title={project.title}>{project.title}</div>}
            <div className="debug-issue-project-versions">
              <span>Canopus SDK {project?.canopus ?? '—'}</span>
              <span>Aeris UI {project?.aerisUi ?? '—'}</span>
            </div>
          </div>
          {!macOS && close}
        </header>
        <div className="debug-issue-deck" ref={deck} role="tabpanel" id={tabsId + '-panel'} aria-labelledby={tabsId + page.tab}>
          {size && <CardStack key={page.tab + ':' + page.issues[0]?.id}
            size="small" radius={24} width={size.width} height={size.height}
            index={page.index} onChange={selectPage} animateIndexChanges={false} second={sharpCard} third={sharpCard}
            cards={page.issues.map((entry, position) => {
              const active = position === page.index;
              const label = entry.severity === 'warning' ? '构建警告' : entry.kind === 'runtime' ? '运行错误' : '构建错误';
              const location = entry.location;
              const root = roots.find(({ id }) => id === location?.root);
              const rustCode = entry.code && /^E\d{4}$/.test(entry.code) ? entry.code : undefined;
              const rowOpacity = codeFrameOpacity(entry.codeFrame, location?.line);
              return <article className="debug-issue-face" key={entry.id}
                data-deck-position={position - page.index} inert={!active} aria-hidden={!active || undefined}>
                <header className="debug-issue-header">
                  <span id={active ? descriptionId : undefined} className="debug-issue-label" data-issue-severity={entry.severity}>{label}</span>
                  <h2 id={active ? titleId : undefined} tabIndex={-1} ref={active ? title : undefined}>{entry.message}</h2>
                </header>
                <ScrollArea orientation="vertical" edge="blur" radius="none" role="region" aria-label="诊断详情"
                  wrapperClassName="debug-issue-scroll-wrap" className="debug-issue-scroll"
                  viewportClassName="debug-issue-content" contentClassName="debug-issue-scroll-body"
                  onPointerDownCapture={(event) => {
                    const target = event.target as Element;
                    const viewport = target.closest('.debug-issue-content');
                    if (viewport && (viewport.scrollHeight > viewport.clientHeight
                        || target.closest('.debug-issue-frame, .debug-issue-file, pre, p'))) {
                      event.stopPropagation();
                    }
                  }}>
                  {location && <div className="debug-issue-file">
                    {root && root.label + ' / '}{filePosition(location)}
                  </div>}
                  {entry.codeFrame.length > 0 && <div className="debug-issue-frame">
                    {entry.codeFrame.map(({ line, text, highlight }) => <div key={line} style={{ opacity: rowOpacity(line) }}
                      data-highlight={!!highlight || line === location?.line} data-issue-severity={entry.severity}>
                      <span>{line}</span><code>{text || ' '}</code>
                      {highlight && <code className="debug-issue-caret">{text.slice(0, highlight[0] - 1).replace(/[^\t]/gu, ' ')}
                        {'^'.repeat(Math.min(160, Math.max(1, highlight[1] - highlight[0])))}</code>}
                    </div>)}
                  </div>}
                  {entry.notes.filter((note) => !isRepairNote(note)).map(({ level, message }, key) =>
                    <p className="debug-issue-note" key={key}><strong>{level}</strong> {message}</p>)}
                  {!entry.codeFrame.length && entry.rendered && <pre>{entry.rendered}</pre>}
                  <RepairOptions issue={entry} roots={roots} />
                </ScrollArea>
                {rustCode && <footer className="debug-issue-footer" onPointerDownCapture={(event) => event.stopPropagation()}>
                  <a href={`https://doc.rust-lang.org/error_codes/${rustCode}.html`} target="_blank" rel="noreferrer"
                    aria-label={`查看 Rust 错误说明 ${rustCode}`} title="查看 Rust 错误说明">
                    <BookOpenIcon size={15} aria-hidden="true" /> {rustCode}
                  </a>
                </footer>}
              </article>;
            })} />}
        </div>
        <footer className="debug-issue-actions" aria-label="诊断操作">
          <Action withLabel label={shown.severity === 'warning' ? '复制警告' : '复制错误'} icon={CopySimpleIcon}
            feedback={issueCopyLabel} onClick={() => onCopy(shown)} />
          <Action withLabel label="复制提示词" icon={ClipboardTextIcon}
            feedback={copyLabel === '复制提示词' ? undefined : copyLabel} onClick={onCopyPrompt} />
          <Action withLabel label="在源代码中查看" icon={FileCodeIcon}
            disabled={!shown.location || shown.location.root === 'external'} onClick={() => onSource(shown)} />
        </footer>
        <span className="debug-sr-only" role="status">
          {issueCopyLabel ? '诊断' + issueCopyLabel : copyLabel === '复制提示词' ? '' : '提示词' + copyLabel}
        </span>
      </section>
    </div>
  </dialog>, document.body);
}
