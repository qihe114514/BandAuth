import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { GlassSurface } from './glass';
import { Smooth } from './smooth';

export function Hint({ label, keys, children, hidden, className }: {
  label: string; keys?: ReactNode; children: ReactNode; hidden?: boolean; className?: string;
}) {
  const host = useRef<HTMLSpanElement>(null);
  const tooltip = useRef<HTMLSpanElement>(null);
  const [open, setOpen] = useState(false);
  const [anchor, setAnchor] = useState({ top: 0, x: 0 });
  const [placement, setPlacement] = useState({ center: 0, arrowLeft: 0 });
  useEffect(() => {
    if (hidden) setOpen(false);
  }, [hidden]);
  function show() {
    if (hidden) return;
    const rect = host.current?.getBoundingClientRect();
    if (!rect) return;
    setAnchor({ top: rect.bottom + 6, x: rect.left + rect.width / 2 });
    setOpen(true);
  }
  useLayoutEffect(() => {
    const element = tooltip.current;
    if (!element) return;
    function place(width: number) {
      const inset = 8;
      const half = width / 2;
      const center = Math.max(half + inset, Math.min(document.documentElement.clientWidth - half - inset, anchor.x));
      const limit = Math.max(0, half - 11 - inset);
      const offset = Math.max(-limit, Math.min(limit, anchor.x - center));
      setPlacement({ center, arrowLeft: half - 11 + offset });
    }
    place(element.getBoundingClientRect().width);
    const observer = new ResizeObserver(() => place(element.getBoundingClientRect().width));
    observer.observe(element);
    return () => observer.disconnect();
  }, [anchor.x, open, hidden]);
  function hide() {
    setOpen(false);
  }
  useEffect(() => {
    if (!open) return;
    window.addEventListener('resize', hide);
    window.addEventListener('scroll', hide, true);
    return () => {
      window.removeEventListener('resize', hide);
      window.removeEventListener('scroll', hide, true);
    };
  }, [open]);
  return <span className="debug-tooltip-host" ref={host}
    onMouseEnter={show} onMouseLeave={hide} onFocusCapture={show} onBlurCapture={hide}>
    {children}
    {open && !hidden && createPortal(
      <span ref={tooltip} className={className ? 'debug-tooltip ' + className : 'debug-tooltip'} style={{ top: anchor.top, left: placement.center }} role="tooltip">
        <GlassSurface className="debug-tooltip-material" clip={<>
          <rect y={7.75} width="100%" height={28.25} rx={8} />
          <path transform={`translate(${placement.arrowLeft} 0)`}
            d="M0 8c3 0 6-5 9-7.35a3.1 3.1 0 0 1 4 0C16 3 19 8 22 8v.25H0Z" />
        </>} />
        <Smooth radius={8}><span className="debug-tooltip-body" data-shortcut={!!keys}>
          <span className="debug-tooltip-label">{label}</span>
          {keys && <span className="debug-tooltip-keys">{keys}</span>}
        </span></Smooth>
      </span>,
      document.body,
    )}
  </span>;
}
