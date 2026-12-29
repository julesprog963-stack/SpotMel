interface PixelIconProps {
  size?: number;
  active?: boolean;
}

const baseProps = (size: number) => ({
  width: size,
  height: size,
  viewBox: "0 0 16 16",
  fill: "currentColor",
  shapeRendering: "crispEdges" as const,
  "aria-hidden": true as const,
  className: "pixel-nav-icon",
});

export function PixelHomeIcon({ size = 22, active = false }: PixelIconProps) {
  if (active) {
    return (
      <svg {...baseProps(size)}>
        <rect x="7" y="1" width="2" height="1" />
        <rect x="6" y="2" width="4" height="1" />
        <rect x="5" y="3" width="6" height="1" />
        <rect x="4" y="4" width="8" height="1" />
        <rect x="3" y="5" width="10" height="1" />
        <rect x="2" y="6" width="12" height="1" />
        <rect x="1" y="7" width="14" height="1" />
        <rect x="3" y="8" width="10" height="2" />
        <rect x="3" y="10" width="4" height="4" />
        <rect x="9" y="10" width="4" height="4" />
      </svg>
    );
  }
  return (
    <svg {...baseProps(size)}>
      <rect x="7" y="1" width="2" height="1" />
      <rect x="6" y="2" width="1" height="1" />
      <rect x="9" y="2" width="1" height="1" />
      <rect x="5" y="3" width="1" height="1" />
      <rect x="10" y="3" width="1" height="1" />
      <rect x="4" y="4" width="1" height="1" />
      <rect x="11" y="4" width="1" height="1" />
      <rect x="3" y="5" width="1" height="1" />
      <rect x="12" y="5" width="1" height="1" />
      <rect x="2" y="6" width="1" height="1" />
      <rect x="13" y="6" width="1" height="1" />
      <rect x="1" y="7" width="3" height="1" />
      <rect x="12" y="7" width="3" height="1" />
      <rect x="3" y="8" width="1" height="6" />
      <rect x="12" y="8" width="1" height="6" />
      <rect x="3" y="13" width="4" height="1" />
      <rect x="9" y="13" width="4" height="1" />
      <rect x="6" y="9" width="4" height="1" />
      <rect x="6" y="10" width="1" height="3" />
      <rect x="9" y="10" width="1" height="3" />
    </svg>
  );
}

export function PixelSearchIcon({ size = 22, active = false }: PixelIconProps) {
  return (
    <svg {...baseProps(size)}>
      {active && (
        <>
          <rect x="4" y="3" width="4" height="6" fillOpacity="0.28" />
          <rect x="3" y="4" width="6" height="4" fillOpacity="0.28" />
        </>
      )}
      <rect x="4" y="2" width="4" height="1" />
      <rect x="4" y="9" width="4" height="1" />
      <rect x="2" y="4" width="1" height="4" />
      <rect x="9" y="4" width="1" height="4" />
      <rect x="3" y="3" width="1" height="1" />
      <rect x="8" y="3" width="1" height="1" />
      <rect x="3" y="8" width="1" height="1" />
      <rect x="8" y="8" width="1" height="1" />
      <rect x="9" y="9" width="2" height="1" />
      <rect x="10" y="10" width="2" height="1" />
      <rect x="11" y="11" width="2" height="1" />
      <rect x="12" y="12" width="2" height="2" />
    </svg>
  );
}

export function PixelLibraryIcon({ size = 22, active = false }: PixelIconProps) {
  if (active) {
    return (
      <svg {...baseProps(size)}>
        <rect x="2" y="2" width="2" height="12" />
        <rect x="5" y="3" width="2" height="11" />
        <rect x="8" y="4" width="2" height="2" />
        <rect x="9" y="6" width="2" height="2" />
        <rect x="10" y="8" width="2" height="2" />
        <rect x="11" y="10" width="2" height="2" />
        <rect x="12" y="12" width="2" height="2" />
      </svg>
    );
  }
  return (
    <svg {...baseProps(size)}>
      <rect x="2" y="2" width="2" height="12" />
      <rect x="5" y="4" width="2" height="10" />
      <rect x="8" y="4" width="2" height="2" />
      <rect x="9" y="6" width="2" height="2" />
      <rect x="10" y="8" width="2" height="2" />
      <rect x="11" y="10" width="2" height="2" />
      <rect x="12" y="12" width="2" height="2" />
    </svg>
  );
}

export function PixelPlusIcon({ size = 22 }: PixelIconProps) {
  return (
    <svg {...baseProps(size)}>
      <rect x="7" y="3" width="2" height="10" />
      <rect x="3" y="7" width="10" height="2" />
    </svg>
  );
}

export function PixelCloseIcon({ size = 22 }: PixelIconProps) {
  return (
    <svg {...baseProps(size)}>
      <rect x="3" y="3" width="2" height="2" />
      <rect x="5" y="5" width="2" height="2" />
      <rect x="7" y="7" width="2" height="2" />
      <rect x="9" y="9" width="2" height="2" />
      <rect x="11" y="11" width="2" height="2" />
      <rect x="11" y="3" width="2" height="2" />
      <rect x="9" y="5" width="2" height="2" />
      <rect x="5" y="9" width="2" height="2" />
      <rect x="3" y="11" width="2" height="2" />
    </svg>
  );
}
