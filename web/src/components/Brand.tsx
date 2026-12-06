export function BrandMark({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" role="img" aria-label="Keres">
      <defs>
        <linearGradient id="keres-brand" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#b27a84" />
          <stop offset=".55" stopColor="#8a5560" />
          <stop offset="1" stopColor="#6e3f48" />
        </linearGradient>
      </defs>
      <rect width="64" height="64" rx="16" fill="url(#keres-brand)" />
      <path d="M19 17h8v13l10-13h9L34 32l13 15h-9L27 35v12h-8z" fill="#fff" />
    </svg>
  );
}

export function Brand() {
  return (
    <span className="brand">
      <BrandMark />
      Keres
    </span>
  );
}
