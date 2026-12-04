export type SourceRoot = { id: string; label: string; app: boolean };
export type CodeLine = { line: number; text: string; highlight?: [number, number] };
export type SourceLocation = { root: string; file: string; line?: number; column?: number; endLine?: number; endColumn?: number };
type RelatedLocation = SourceLocation & { symbol?: string };
export type SourceTarget = { root: string; file: string; line?: number };
type DiagnosticNote = {
  level: string;
  message: string;
  edits?: { location?: SourceLocation; replacement: string; hasPlaceholders?: boolean }[];
};
export type Diagnostic = {
  id: string;
  kind: 'build' | 'runtime';
  severity: 'error' | 'warning';
  source: 'rust' | 'cc' | 'link' | 'panic' | 'abort' | 'js';
  message: string;
  location?: SourceLocation;
  relatedLocations?: RelatedLocation[];
  codeFrame: CodeLine[];
  notes: DiagnosticNote[];
  code?: string;
  rendered?: string;
  device?: string;
};
export type IssueTab = 'errors' | 'warnings';
export type DiagnosticProject = { title?: string; canopus?: string; aerisUi?: string };
export type Issues = Record<IssueTab, Diagnostic[]>;
export type Diagnostics = Issues & { buildId: number };
export const emptyDiagnostics: Diagnostics = { buildId: 0, errors: [], warnings: [] };

export function filePosition({ file, line, column }: SourceLocation) {
  return [file, line, column].filter((value) => value !== undefined).join(':');
}

export function fileRange(location: SourceLocation) {
  const start = filePosition(location);
  const { line, column, endLine, endColumn } = location;
  if (!endLine || (line === endLine && column === endColumn)) return start;
  return start + '–' + (endColumn === undefined ? endLine : `${endLine}:${endColumn}`);
}

export function isRepairNote(note: DiagnosticNote) {
  return note.level === 'help' || !!note.edits?.length;
}

export function aerisUiReferences(issue: Diagnostic, roots: SourceRoot[]) {
  const references = new Set<string>();
  const texts = [issue.message, ...issue.notes.map(({ message }) => message),
    ...issue.codeFrame.filter(({ highlight, line }) => highlight || line === issue.location?.line).map(({ text }) => text)];
  for (const text of texts) {
    for (const [name] of text.matchAll(/\baeris_ui(?:::[A-Za-z_]\w*)*\b|\bAerisUI(?:\.[A-Z]\w*)+\b/g)) references.add(name);
  }
  const aerisRoots = new Set(roots.filter(({ label }) => /^aeris[-_]ui$/.test(label)).map(({ id }) => id));
  const locations: (RelatedLocation | undefined)[] = [issue.location, ...(issue.relatedLocations ?? [])];
  for (const location of locations) {
    if (!location || !aerisRoots.has(location.root)) continue;
    const source = location.file.match(/^src\/([\w/]+)\.rs$/)?.[1];
    const path = source === 'lib' ? '' : source?.replace(/\/mod$/, '').replaceAll('/', '::');
    references.add(['aeris_ui', path, location.symbol].filter(Boolean).join('::'));
  }
  const names = [...references];
  return names.filter((name) => !names.some((other) => other.startsWith(name + '::')));
}

const rustRepairs: Readonly<Record<string, string>> = {
  E0061: '对照函数签名核对实参的数量和顺序，补上缺失的参数或移除多余的参数。',
  E0277: '查看诊断指出的 `trait` 约束，确认传入类型已实现该 `trait`，或改用满足约束的类型。',
  E0308: '对照编译器列出的预期类型和实际类型。检查变量声明、函数参数或返回值，必要时做显式类型转换。',
  E0382: '找到值被移动的位置。如果调用只需读取这个值，可以改为传引用，保留原来的所有权。',
  E0425: '检查名称的拼写和作用域。若它在其他模块中定义，确认已用正确的路径导入。',
  E0432: '核对导入路径和依赖版本，并确认提供该模块的 Cargo feature 已启用。',
  E0599: '查看当前类型是否提供这个方法。如果方法由 `trait` 提供，确认类型已经实现该 `trait` 且它在当前作用域内。',
};

function inferRepair({ severity, kind, source, code, message, location }: Diagnostic) {
  if (source === 'rust' && code && Object.hasOwn(rustRepairs, code)) return rustRepairs[code];
  if (severity === 'warning') {
    if (/^use of deprecated\b/i.test(message)) {
      const replacement = message.match(/:\s+use\s+(.+)$/i)?.[1]?.replace(
        /`[^`]+`|\b(?:[A-Za-z_]\w*(?:::[A-Za-z_]\w*)+|[A-Za-z]\w*_\w+|[A-Z][a-z0-9]+[A-Z]\w*)\b/g,
        (name) => name.startsWith('`') ? name : '`' + name + '`',
      );
      return replacement ? `建议改用 ${replacement}，并核对新接口的参数与返回类型。`
        : '检查当前依赖版本的弃用说明，确认替代接口及其参数。';
    }
    if (code === 'unused_imports' || /^unused import/i.test(message)) return '移除未用到的导入。若只在特定目标下使用它，将导入放到对应的 `cfg` 条件中。';
    if (code === 'unused_variables' || /^unused variable/i.test(message)) return '检查是否漏用了这个变量。如果有意保留但不读取它，可以在名称前加下划线。';
    if (/^unused manifest key:/i.test(message)) return '检查 `Cargo.toml` 中该字段的拼写及所属表，并移除当前 Cargo 不支持的字段。';
    return location ? '对照该行使用的 API 或配置项说明，确认警告指出的行为是否符合预期。'
      : '在构建日志中查看这条警告的完整上下文，确认由哪个包或构建步骤发出。';
  }
  if (source === 'link') return '查看链接日志中的第一个失败项。若有未定义符号，确认它的实现和所属库已编入当前目标。';
  if (kind === 'runtime') {
    if (source === 'panic' && /unwrap\(\).*\b(?:Err|None)\b/.test(message)) {
      return '检查这里为什么返回了 `Err` 或 `None`。按业务需求用匹配分支处理该情况，或将错误传给调用方。';
    }
    return location ? '从异常发生的位置检查传入值和状态。修复后重新加载该设备，并重走触发异常的操作。'
      : '在该设备的运行日志里找到最早的异常，检查对应的初始化步骤或用户操作。';
  }
  return location ? '从标出的源码位置检查表达式及其上下游调用。先修复构建日志中最早的错误，再重新构建。'
    : '在构建日志中找到失败阶段的第一条错误，按消息核对对应的项目配置、依赖或工具链。';
}

export function repairNotes(issue: Diagnostic): DiagnosticNote[] {
  const compilerNotes = issue.notes.filter(isRepairNote);
  return compilerNotes.length ? compilerNotes : [{ level: 'help', message: inferRepair(issue) }];
}

export function issueText(issue: Diagnostic) {
  const location = issue.location && filePosition(issue.location);
  return [location, issue.code ? issue.code + ' ' + issue.message : issue.message,
    ...issue.codeFrame.map(({ line, text, highlight }) => [
      `${line} | ${text}`,
      highlight && ' '.repeat(String(line).length) + ' | ' + text.slice(0, highlight[0] - 1).replace(/[^\t]/g, ' ') + '^',
    ].filter(Boolean).join('\n')),
    ...issue.notes.flatMap(({ level, message, edits = [] }) => [
      `${level}: ${message}`,
      ...edits.map(({ location, replacement, hasPlaceholders }) => {
        const where = location ? fileRange(location) + ' ' : '';
        const label = replacement === '' ? '删除此范围' : hasPlaceholders ? '填写占位内容后替换为：' : '建议替换为：';
        return where + label + replacement;
      }),
    ]),
    !issue.codeFrame.length && issue.rendered,
  ].filter(Boolean).join('\n');
}
