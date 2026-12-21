<script lang="ts" module>
  const paths = {
    logo: "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM4 11h16M13 4v7M10 11v9",
    search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14ZM20 20l-4-4",
    gear: "M4 7h9M17 7h3M4 17h3M11 17h9M15 9.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5ZM9 19.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5Z",
    back: "M15 5l-7 7 7 7", forward: "M9 5l7 7-7 7",
    bookmark: "M7 4h10v16l-5-4-5 4Z",
    list: "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01",
    single: "M7 4h10v16H7Z", double: "M3 5h9v14H3ZM12 5h9v14h-9Z",
    scroll: "M7 3v5h10V3M7 21v-5h10v5M12 10v4M10.500 12.500l1.500 1.500 1.500-1.500",
    guided: "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M8 9h8v6H8Z",
    full: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
    fitwidth: "M3 5v14M21 5v14M7 12h10M9.500 9.500L7 12l2.500 2.500M14.500 9.500L17 12l-2.500 2.500",
    plus: "M12 5v14M5 12h14", minus: "M5 12h14", close: "M6 6l12 12M18 6L6 18",
    play: "M8 5l11 7-11 7Z", pause: "M8 5v14M16 5v14", more: "M5 12h.01M12 12h.01M19 12h.01",
    folder: "M3 6h6l2 2h10v11H3Z", check: "M5 12.500l4.500 4.500L19 7.500", swap: "M4 8h15M16 5l3 3-3 3M20 16H5M8 13l-3 3 3 3",
    sun: "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.500 1.500M17.500 17.500L19 19M19 5l-1.500 1.500M6.500 17.500L5 19",
    min: "M6 12h12", max: "M7 7h10v10H7Z",
  };
  export type IconName = keyof typeof paths;
</script>
<script lang="ts">
  let { name, size = 20, fill = false }: { name: IconName; size?: number; fill?: boolean } = $props();
</script>
<svg width={size} height={size} viewBox="0 0 24 24" fill={fill ? "currentColor" : "none"} stroke="currentColor" stroke-width={name === "more" || name === "list" ? 2 : 1.6}
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>
