// Monochrome line icons for the media centre: 24×24, 1.6 stroke,
// currentColor, so they take the text colour and stay crisp at any size.

const P: Record<string, string> = {
  home: "M3 11.5 12 4l9 7.5M5.5 10v9.5h4.5v-5.5h4v5.5h4.5V10",
  genres: "M4 4.5h9v6a4.5 4.5 0 0 1-9 0zM7 8h.01M10 8h.01M6.5 11.5c1 1 3 1 4 0M13 9.5h7v5.5a4.5 4.5 0 0 1-8.6 1.8M15.5 12.5h.01M18.5 12.5h.01M15.5 16.5c.8-.6 2.2-.6 3 0",
  az: "M4 18 7 6l3 12M5 14h4M14 6h6l-6 12h6",
  year: "M4 6.5h16v13H4zM4 10.5h16M8 4v4M16 4v4M9 14.5h2v2.5M13 14.5h2.5l-2 3",
  unwatched: "M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM4 4l16 16",
  recent: "M12 3.5l1.9 5.6 5.6 1.9-5.6 1.9L12 18.5l-1.9-5.6L4.5 11l5.6-1.9zM18.5 3.5v3M17 5h3",
  nextup: "M6 5v14l8.5-7zM17 5v14",
  shows: "M3.5 6.5h17v11h-17zM8.5 20.5h7M9 3l3 3.5 3-3.5",
  albums: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
  artists: "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z",
  film: "M4 4.5h16v15H4zM8 4.5v15M16 4.5v15M4 8.5h4M4 12h4M4 15.5h4M16 8.5h4M16 12h4M16 15.5h4",
  tv: "M3.5 6.5h17v11h-17zM8.5 20.5h7",
  music: "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z",
  clips: "M3.5 6.5h12v11h-12zM15.5 10.5l5-3v9l-5-3",
  book: "M12 6v14M3 5c4-1 6-1 9 1 3-2 5-2 9-1v14c-4-1-6-1-9 1-3-2-5-2-9-1z",
  gamepad: "M6 8h12a4 4 0 0 1 3.8 5.3l-1.1 3.5a2 2 0 0 1-3.4.8l-2.1-2.1H8.8l-2.1 2.1a2 2 0 0 1-3.4-.8l-1.1-3.5A4 4 0 0 1 6 8ZM7 10v4M5 12h4M16 11h.01M18 13h.01",
  search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  download: "M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14",
  sources: "M4 6.5h10M18 6.5h2M4 12h2M10 12h10M4 17.5h7M15 17.5h5M14 4.5v4M6 10v4M11 15.5v4",
  rescan: "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4",
  tvmode: "M4 9V4.5h4.5M15.5 4.5H20V9M20 15v4.5h-4.5M8.5 19.5H4V15",
  files: "M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z",
  back: "M19 12H5M11 6l-6 6 6 6",
  arrowRight: "M5 12h14M13 6l6 6-6 6",
  close: "M6 6l12 12M18 6 6 18",
  play: "M7 4.5v15l12-7.5z",
  pause: "M8 5v14M16 5v14",
  prev: "M18 5v14l-9-7zM6 5v14",
  next: "M6 5v14l9-7zM18 5v14",
  shuffle: "M3.5 7h3.5c4 0 6 10 10 10h3.5M17.5 14l3 3-3 3M3.5 17h3.5c1.4 0 2.5-1.2 3.4-2.8M13.6 9.8c.9-1.6 2-2.8 3.4-2.8h3.5M17.5 4l3 3-3 3",
  repeat: "M4 11V9.5A2.5 2.5 0 0 1 6.5 7H20M17 4l3 3-3 3M20 13v1.5a2.5 2.5 0 0 1-2.5 2.5H4M7 20l-3-3 3-3",
  queue: "M4 6.5h16M4 12h16M4 17.5h10",
  check: "M5 12.5 10 17.5 19.5 7",
  up: "M12 19V5M6 11l6-6 6 6",
  down: "M12 5v14M6 13l6 6 6-6",
  star: "M12 4l2.5 5.2 5.5.8-4 3.9 1 5.6-5-2.7-5 2.7 1-5.6-4-3.9 5.5-.8z",
  note: "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z",
  restart: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4.5v4h4",
  volume: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
  mute: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5",
  cc: "M3.5 6h17v12h-17zM10.5 10.2a2.2 2.2 0 1 0 0 3.6M17 10.2a2.2 2.2 0 1 0 0 3.6",
  audio: "M3 12h3l2-5 4 10 4-12 2 7h3",
  fullscreen: "M4 9V4.5h4.5M15.5 4.5H20V9M20 15v4.5h-4.5M8.5 19.5H4V15",
  windowed: "M8.5 4.5V8.5H4.5M15.5 4.5v4h4M19.5 15.5h-4v4M4.5 15.5h4v4",
  pip: "M3.5 5.5h17v13h-17zM12.5 12h6v4.5h-6",
  speed: "M4.5 16.5a8 8 0 1 1 15 0M12 13l4-4.5M12 14.2a1.2 1.2 0 1 0 0-2.4 1.2 1.2 0 0 0 0 2.4z",
  back10: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4.5v4h4M10 10v5M13 10h2v5h-2z",
  fwd10: "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4M10 10v5M13 10h2v5h-2z",
  lyrics: "M4 6h11M4 10h11M4 14h7M17.5 18V8.5l3-1M17.5 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
  server: "M4 5h16v6H4zM4 13h16v6H4zM7 8h.01M7 16h.01",
  galleries: "M7 5V4h13v12h-1M4 7.5h13v12H4zM9 10.5l4 3-4 3z",
  stack: "M8 4.5h11.5V16M4.5 8h11.5v11.5H4.5z",
  addto: "M4 6.5h11M4 12h11M4 17.5h7M17.5 14v7M14 17.5h7",
  lock: "M6.5 10.5h11v9.5h-11zM8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5",
  people: "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM3.5 19.5a5.5 5.5 0 0 1 11 0M16 5.5a3 3 0 0 1 0 5.5M17.5 14.5a5.5 5.5 0 0 1 3 5",
  trash: "M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5",
  grip: "M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01",
  edit: "M4.5 19.5h4l10-10-4-4-10 10zM13 7l4 4",
  image: "M4 5.5h16v13H4zM4 15.5l4.5-4.5 4 4 2.5-2.5 5 5M15.5 9.5h.01",
  pin: "M12 21s-6.5-6.2-6.5-11a6.5 6.5 0 0 1 13 0c0 4.8-6.5 11-6.5 11zM12 7.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
  info: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM12 11v5.5M12 8h.01",
  zoomin: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20M10.5 8v5M8 10.5h5",
  zoomout: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20M8 10.5h5",
  select: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM8 12.2l2.8 2.8L16.2 9.5",
  slideshow: "M3.5 5.5h17v11h-17zM10 8.5v5l4-2.5zM8 20h8",
  folder: "M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
};

export type IconName = keyof typeof P;

export function Icon(p: { name: IconName; size?: number; class?: string; title?: string }) {
  const s = p.size ?? 22;
  return (
    <svg
      class={["mc-svg", p.class]}
      width={s}
      height={s}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.6"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden={p.title ? undefined : "true"}
      role={p.title ? "img" : undefined}
    >
      {p.title ? <title>{p.title}</title> : null}
      <path d={P[p.name]} />
    </svg>
  );
}
