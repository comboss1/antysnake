/** Website catalog for profile tags (mainWebsite) and import host mapping. */
export interface SiteItem {
  id: string;
  label: string;
}

export const MAIN_SITE_GROUPS: { group: string; items: SiteItem[] }[] = [
  {
    group: "General",
    items: [
      { id: "none", label: "None" },
      { id: "all", label: "All profiles" },
    ],
  },
  {
    group: "Social",
    items: [
      { id: "facebook", label: "Facebook" },
      { id: "google", label: "Google" },
      { id: "x", label: "X / Twitter" },
      { id: "instagram", label: "Instagram" },
      { id: "tiktok", label: "TikTok" },
      { id: "vk", label: "VK" },
      { id: "linkedin", label: "LinkedIn" },
      { id: "reddit", label: "Reddit" },
      { id: "youtube", label: "YouTube" },
      { id: "telegram", label: "Telegram" },
      { id: "discord", label: "Discord" },
      { id: "twitch", label: "Twitch" },
    ],
  },
  {
    group: "Crypto exchanges",
    items: [
      { id: "crypto", label: "Crypto.com" },
      { id: "binance", label: "Binance" },
      { id: "coinbase", label: "Coinbase" },
      { id: "kraken", label: "Kraken" },
      { id: "bybit", label: "Bybit" },
      { id: "okx", label: "OKX" },
      { id: "kucoin", label: "KuCoin" },
      { id: "gate", label: "Gate.io" },
      { id: "bitget", label: "Bitget" },
      { id: "mexc", label: "MEXC" },
      { id: "htx", label: "HTX" },
      { id: "bitstamp", label: "Bitstamp" },
      { id: "gemini", label: "Gemini" },
      { id: "phemex", label: "Phemex" },
      { id: "bingx", label: "BingX" },
      { id: "bitfinex", label: "Bitfinex" },
    ],
  },
];

export const MAIN_SITE_IDS: string[] = MAIN_SITE_GROUPS.flatMap((g) => g.items.map((i) => i.id));

export function siteLabel(id: string): string {
  for (const g of MAIN_SITE_GROUPS) {
    const hit = g.items.find((i) => i.id === id);
    if (hit) return hit.label;
  }
  return id;
}

/** Guess a catalog id from a homepage URL, for imports. */
export function siteFromUrl(url: string): string {
  const host = (() => {
    try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return ""; }
  })();
  if (!host) return "none";
  const map: [RegExp, string][] = [
    [/crypto\.com$/, "crypto"], [/(^|\.)binance\./, "binance"], [/coinbase\./, "coinbase"],
    [/kraken\./, "kraken"], [/bybit\./, "bybit"], [/okx\./, "okx"], [/kucoin\./, "kucoin"],
    [/gate\.(io|com)$/, "gate"], [/bitget\./, "bitget"], [/mexc\./, "mexc"], [/htx\.|huobi\./, "htx"],
    [/bitstamp\./, "bitstamp"], [/gemini\./, "gemini"], [/phemex\./, "phemex"], [/bingx\./, "bingx"],
    [/bitfinex\./, "bitfinex"],
    [/facebook\./, "facebook"], [/google\./, "google"], [/(^|\.)x\.com$|twitter\./, "x"],
    [/instagram\./, "instagram"], [/tiktok\./, "tiktok"], [/vk\./, "vk"], [/linkedin\./, "linkedin"],
    [/reddit\./, "reddit"], [/youtube\.|youtu\.be$/, "youtube"], [/t\.me$|telegram\./, "telegram"],
    [/discord\./, "discord"], [/twitch\./, "twitch"],
  ];
  for (const [re, id] of map) if (re.test(host)) return id;
  return "none";
}
