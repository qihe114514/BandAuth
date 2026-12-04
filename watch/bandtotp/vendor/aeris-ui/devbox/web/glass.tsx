import { Fragment, useId, type ReactNode } from 'react';

export function GlassSurface({ className = '', clip }: { className?: string; clip?: ReactNode }) {
  const shadowId = useId();
  const tooltip = className === 'debug-tooltip-material';
  const shapeId = shadowId + '-shape';
  const shape = clip ? { clipPath: `url("#${shapeId}")` } : undefined;
  return <span className={`debug-glass-material ${className}`} aria-hidden="true">
    <svg className="debug-glass-defs" width="100%" height="100%">
      <defs>
        {clip && <clipPath id={shapeId} clipPathUnits="userSpaceOnUse">{clip}</clipPath>}
        <filter id={shadowId} colorInterpolationFilters="sRGB">
          {/* Normalize the translucent fill before drawing edge highlights. */}
          <feComponentTransfer in="SourceAlpha" result="silhouette">
            <feFuncA type="linear" slope={4} />
          </feComponentTransfer>
          {([{ dy: -1, blur: 1, opacity: .1 }, { dy: 1, blur: 1, opacity: .3 }, { dy: 1, blur: 3, opacity: .1 }]).map(
            ({ dy, blur, opacity }, index) => <Fragment key={index}>
              <feOffset in="silhouette" dy={dy} result="offset" />
              <feGaussianBlur in="offset" stdDeviation={blur / 2} result="blurred" />
              <feComposite in="silhouette" in2="blurred" operator="out" result="edge" />
              <feFlood floodColor="white" floodOpacity={opacity} result="highlight" />
              <feComposite in="highlight" in2="edge" operator="in" result={`shadow${index}`} />
            </Fragment>,
          )}
          <feMerge>
            <feMergeNode in="SourceGraphic" />
            <feMergeNode in="shadow2" />
            <feMergeNode in="shadow1" />
            <feMergeNode in="shadow0" />
          </feMerge>
        </filter>
      </defs>
    </svg>
    <span className={tooltip ? "debug-glass-blur debug-tooltip-glass" : "debug-glass-blur"} style={shape} />
    <span className="debug-glass-edge" style={{ filter: `url("#${shadowId}")` }}>
      <span className={tooltip ? "debug-glass-fill debug-tooltip-fill" : "debug-glass-fill"} style={shape} />
    </span>
  </span>;
}
