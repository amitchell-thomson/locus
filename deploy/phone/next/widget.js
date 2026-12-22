// Next block: what is on now or next in kairos (a learning session, a work block, an event), with a live countdown and what comes after.
{ const call = connector.call, json = t => { try { const x = typeof t === "string" ? JSON.parse(t) : t; return typeof x === "object" ? x : null; } catch {} }, inner = d => (d && Object.keys(d).join() === "result" ? json(d.result) : null); connector.call = async (tool, input) => { const r = await call(tool, input), d = inner(r.data) ?? json(r.text) ?? (r.text[0] === "{" ? json("[" + r.text.replace(/\}\s*\n\{/g, "},{") + "]") : null) ?? r.data; return { text: r.text, data: d?.result === null && Object.keys(d).length === 1 ? null : inner(d) ?? d }; }; }

const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const LEFT = { maxWidth: "infinity", frameAlign: "leading" };
const GROUND = "#121214", WELL = "#232326", INK = "#FFFFFF", GRAY = "#FFFFFFB3", MUTED = "#FFFFFF8C", BLUE = "#89B4FA";
const MIN = 60000, TEN = 10 * MIN, HOUR = 60 * MIN, AHEAD = 12;   // the strip shows AHEAD hours
const GOALS = { "cpp-oxdaq": "C++", "interview-prep": "Interview prep", quast: "Quast" };

// from start.js, as they are
const DAY = 86400000;
const dayAt = (year, month, day) => Date.UTC(year, month - 1, day) / DAY;                                           // month: 1 to 12. dayAt(2026, 11, 31) is Dec 1
const FORMATS = new Map(), formatOf = (locale, options) => { const key = locale + JSON.stringify(options); if (!FORMATS.has(key)) FORMATS.set(key, new Intl.DateTimeFormat(locale, options)); return FORMATS.get(key); };   // each format is made 1 time: to make one is slow
const dayOf = (when, zone) => {   // NaN when there is no date: null, "", a text that is no date. Guard it, and show a dash
  if (typeof when === "string" && /^\d{4}-\d{2}-\d{2}([T ][\d:.]+)?$/.test(when)) return dayAt(+when.slice(0, 4), +when.slice(5, 7), +when.slice(8, 10));
  if (typeof when === "number" && Math.abs(when) < 1e7) return when;   // a day already
  const date = new Date(typeof when === "number" && when >= 1e9 && when < 4e9 ? when * 1000 : when ?? NaN), p = {};   // 1e9 to 4e9 are the seconds of 2001 to 2096. As ms they would be 5 weeks of 1970
  if (isNaN(date)) return NaN;
  for (const { type, value } of formatOf("en-US", { timeZone: zone, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(date)) p[type] = +value;
  return dayAt(p.year, p.month, p.day);
};
const sayDay = (day, locale, options = { weekday: "short", month: "short", day: "numeric" }) => formatOf(locale, { ...options, timeZone: "UTC" }).format(new Date(day * DAY));   // the weekday and the date from 1 number: "Sat, Nov 14"

const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: INK, lineLimit: 1, ...o });
const second = (s, font = 13, o = {}) => t(s, font, "regular", { color: GRAY, ...o });
const root = { containerBackground: GROUND, tint: BLUE, color: INK, padding: 4, design: "rounded", ...FULL };

const read = async (ctx, tool, input) => { const s = ctx.state; if (s.byTap && !ctx.isTap) return null; if (s.tapUntil > ctx.now) input = s.tapInput; try { const r = await connector.call(tool, input); if (s.tapInput && !s.tapUntil) s.byTap = s.tapInput = null; s.tapUntil = 0; return s.byTap && !r.text && !r.data ? null : r; } catch (e) { if (e.confirm) { s.tapUntil = ctx.now + 20000; s.tapInput = input; } else if (!e.message.endsWith("only in an action, after a tap")) throw e; s.byTap = true; return null; } };

// The one under way stays; the next takes its place 10 min before it begins, unless the one under way has only just begun.
const ahead = (s, now) => (s.items || []).filter(e => e.b > now);
const pick = (s, now) => { const l = ahead(s, now), on = l.find(e => e.a <= now), next = l.find(e => e.a > now); return on && !(next && next.a - now <= TEN && now - on.a >= TEN) ? on : next ?? on ?? null; };
const what = e => (e.k === "learning" ? e.g || "Learning" : e.k === "block" ? "Work block" : "Event");

const refresh = (s, now) => (s.tapUntil > now ? Button({ action: "refresh" }, Text("Tap again", { font: 13, weight: "semibold", color: INK, padding: { horizontal: 10 }, height: 32, background: WELL, clip: "capsule" }))
  : Button({ action: "refresh" }, Icon("arrow-clockwise", { font: 17, color: GRAY, width: 32, height: 32, label: "Refresh" })));
const loadBtn = (s, now) => Button({ action: "refresh", maxWidth: "infinity" }, Text(s.tapUntil > now ? "Tap again" : "Load", { font: 15, weight: "semibold", color: GROUND, maxWidth: "infinity", height: 36, background: BLUE, clip: "capsule" }));
const needLoad = s => !s.at && s.byTap;

function clock(ctx) {
  const f = formatOf(ctx.locale, { hour: "numeric", minute: "2-digit", hour12: ctx.units.hours === 12, timeZone: ctx.timeZone });
  const today = dayOf(ctx.now, ctx.timeZone);
  return x => { const d = dayOf(x, ctx.timeZone); return (d === today ? "" : d === today + 1 ? "Tomorrow " : sayDay(d, ctx.locale, { weekday: "short" }) + " ") + f.format(new Date(x)); };
}

const timeOf = (ctx, x) => formatOf(ctx.locale, { hour: "numeric", minute: "2-digit", hour12: ctx.units.hours === 12, timeZone: ctx.timeZone }).format(new Date(x));
const dayWord = (ctx, x) => { const d = dayOf(x, ctx.timeZone), today = dayOf(ctx.now, ctx.timeZone); return d === today ? "" : d === today + 1 ? "Tomorrow" : sayDay(d, ctx.locale, { weekday: "long" }); };
// The hero: time left in the one under way, or when the next begins.
function hero(ctx, e, font) {
  const now = ctx.now, on = e.a <= now;
  if (on) { const big = e.b - now >= HOUR;   // h:mm:ss needs a smaller size than mm:ss in the same column
    return VStack({ align: "leading", spacing: 2, ...LEFT }, second("Now", 13),
      Text({ timerInterval: [e.a, e.b], countsDown: true }, { font: big ? 20 : font, weight: "bold", color: BLUE, lineLimit: 1, monospacedDigit: true, accentable: true, width: 108, frameAlign: "leading", height: Math.round(font * 1.2) }),
      second("until " + timeOf(ctx, e.b), 13)); }
  const p = formatOf(ctx.locale, { hour: "numeric", minute: "2-digit", hour12: ctx.units.hours === 12, timeZone: ctx.timeZone }).formatToParts(new Date(e.a));
  const main = p.filter(x => x.type !== "dayPeriod").map(x => x.value).join("").trim(), half = p.find(x => x.type === "dayPeriod")?.value ?? "";
  return VStack({ align: "leading", spacing: 2 }, second(dayWord(ctx, e.a) || "Next", 13),
    HStack({ spacing: 4, align: "baseline", height: Math.round(font * 1.2) }, t(main, font, "bold", { color: BLUE, accentable: true }), half ? second(half, 15) : null),
    e.a - now <= HOUR ? HStack({ spacing: 0, ...LEFT }, Text({ date: e.a, style: "relative" }, { font: 13, color: GRAY, lineLimit: 1 })) : second(Math.round((e.b - e.a) / MIN) + " min", 13));
}

// The next AHEAD hours as a track, each item a bar on it: blue for learning, white for the rest.
function strip(ctx, w) {
  const now = ctx.now, from = now, span = AHEAD * HOUR, x = v => Math.max(0, Math.min(w, ((v - from) / span) * w));
  const bars = ahead(ctx.state, now).filter(e => e.a < from + span).map(e => {
    const a = x(e.a), b = x(e.b);
    return Capsule({ fill: e.k === "learning" ? BLUE : { color: INK, opacity: 0.7 }, width: Math.max(6, b - a - 2), height: 10, offset: { x: a, y: 0 } });
  });
  const hm = formatOf(ctx.locale, { hour: "numeric", hour12: ctx.units.hours === 12, timeZone: ctx.timeZone });
  const marks = [0, 4, 8, 12].map((h, i) => [i ? Spacer({ minLength: 0 }) : null, second(h ? hm.format(new Date(from + h * HOUR)) : "Now", 13, { width: 48, frameAlign: i === 3 ? "trailing" : i ? "center" : "leading" })]);
  return VStack({ align: "leading", spacing: 4, label: "The next 12 hours: learning in blue, other blocks in white" },
    ZStack({ align: "topLeading", width: w, height: 10 }, Capsule({ fill: { color: INK, opacity: 0.16 }, width: w, height: 10 }), bars),
    HStack({ spacing: 0, width: w, height: 16 }, marks));
}

const row = (ctx, e, h) => VStack({ align: "leading", spacing: 4, height: h, padding: { vertical: 4 }, maxWidth: "infinity", frameAlign: "leading" },
  t(e.t, 13, "semibold", { lineLimit: 2, ...LEFT }), t(clock(ctx)(e.a) + " · " + what(e), 13, "regular", { color: e.k === "learning" ? BLUE : GRAY, ...LEFT }));

const titled = (e, lines) => VStack({ align: "leading", spacing: 8, ...LEFT }, t(e.t, 17, "semibold", { lineLimit: lines, ...LEFT }), t(what(e), 15, "regular", { color: e.k === "learning" ? BLUE : GRAY }));
const empty = (ctx, font) => VStack({ align: "leading", spacing: 4, ...LEFT }, t("All clear", font, "semibold"), second("Nothing in the next 36 h", 13, { lineLimit: 2 }));

widget = {
  layout: 2,
  initialState: { items: [], at: 0, byTap: null, tapUntil: 0, tapInput: null },
  refreshMinutes: 30,
  async load(ctx) {
    const r = await read(ctx, "next_up", { hours: 36 });
    if (!r) return;
    const d = r.data;
    if (!d || typeof d !== "object" || !Array.isArray(d.items)) throw new Error("locus sent no calendar");
    ctx.state.items = d.items.map(e => ({ t: String(e.title || "Busy"), a: Date.parse(e.start), b: Date.parse(e.end), k: String(e.kind || "event"), g: GOALS[e.goal] || (e.goal_title ? String(e.goal_title) : "") }))
      .filter(e => e.b > e.a).sort((x, y) => x.a - y.a).slice(0, 8);
    ctx.state.at = ctx.now;
  },
  timeline(ctx) {
    const at = ahead(ctx.state, ctx.now).flatMap(e => [e.a - TEN, e.a - HOUR, e.a, e.b - HOUR, e.b]);
    if (ctx.state.tapUntil > ctx.now) at.push(ctx.state.tapUntil);
    return [...new Set(at)].filter(x => x > ctx.now).sort((x, y) => x - y).slice(0, 40).map(x => ({ at: x, state: x === ctx.state.tapUntil ? { tapUntil: 0 } : {} }));
  },
  relevantNow(ctx) { return ahead(ctx.state, ctx.now).some(e => ctx.now >= e.a - TEN && ctx.now < e.a + TEN); },
  actions: { refresh(ctx) { ctx.isTap = true; return widget.load(ctx); } },
  leftOut: { small: ["refresh"] },
  render(ctx) {
    const s = ctx.state, f = ctx.family, now = ctx.now, e = pick(s, now);
    const later = e ? ahead(s, now).filter(x => x !== e && x.a >= e.a) : [];
    // While a load waits for its second tap, or before the first, the whole widget is that one button.
    if (needLoad(s) || s.tapUntil > now) return VStack({ ...root, spacing: 8, align: "leading" }, t("Next block", 17, "semibold", LEFT), e && f !== "small" ? t(e.t, 15, "regular", { lineLimit: 2, ...LEFT, color: GRAY }) : null, Spacer(), loadBtn(s, now));
    const corner = HStack({ margin: { top: -6, trailing: -6 } }, refresh(s, now));
    if (f === "small") {
      if (!e) return VStack({ ...root, spacing: 8, align: "leading" }, HStack({ align: "top" }, Icon("calendar-check", { font: 28, color: BLUE, label: "Nothing planned" }), Spacer({ minLength: 0 }), s.byTap ? corner : null), Spacer(), empty(ctx, 15));
      return VStack({ ...root, spacing: 6, align: "leading" }, hero(ctx, e, 28),
        Spacer({ minLength: 0 }), HStack({ spacing: 4, align: "bottom" }, t(e.t, 15, "semibold", { lineLimit: 2, ...LEFT }), s.byTap ? HStack({ margin: { trailing: -6, bottom: -6 } }, refresh(s, now)) : null));
    }
    if (f === "medium") {
      const foot = HStack({ spacing: 8, align: "bottom", height: 32 }, strip(ctx, ctx.width - 40 - 40), HStack({ margin: { trailing: -6, bottom: -6 } }, refresh(s, now)));
      if (!e) return VStack({ ...root, spacing: 8 }, empty(ctx, 20), Spacer(), foot);
      return VStack({ ...root, spacing: 8 }, HStack({ spacing: 14, align: "top", maxHeight: "infinity" },
        VStack({ align: "leading", spacing: 0, width: 112 }, hero(ctx, e, 28)), titled(e, 2)), foot);
    }
    const head = HStack({ spacing: 12, align: "top", height: 72 }, VStack({ align: "leading", spacing: 0, width: 112 }, e ? hero(ctx, e, 28) : empty(ctx, 17)),
      e ? titled(e, 2) : Spacer(), corner);
    const list = room => { const n = Math.max(1, Math.floor((room - 32) / 60)), h = Math.floor((room - 32) / n);
      return later.length ? List({ id: "later", spacing: 0 }, Header({ height: 32 }, t("After that", 15, "semibold", { ...LEFT, minScale: 0.8 })), later.map(x => row(ctx, x, h)))
        : VStack({ ...FULL, frameAlign: "topLeading" }, second("Nothing else in the next day and a half", 15, { lineLimit: 2 })); };
    if (f === "extraWide") {
      const colW = (ctx.width - 40 - 32) / 2;
      return HStack({ ...root, spacing: 32, align: "top" }, VStack({ spacing: 0, ...FULL }, head, Spacer({ minLength: 16 }), strip(ctx, colW)), VStack({ spacing: 0, ...FULL }, list(ctx.height - 40)));
    }
    if (f === "extraLarge") return VStack({ ...root, spacing: 0 }, head, Spacer({ minLength: 16 }), strip(ctx, ctx.width - 40), Spacer({ minLength: 16 }), list(ctx.height - 40 - 72 - 16 - 30 - 16));
    return VStack({ ...root, spacing: 0 }, head, Spacer({ minLength: 12 }), list(ctx.height - 40 - 72 - 12));
  },
  extraWide: ctx => widget.render(ctx),
  lockScreen: {
    circular: ctx => { const e = pick(ctx.state, ctx.now); return e && e.a <= ctx.now ? Gauge({ value: Math.min(1, (ctx.now - e.a) / (e.b - e.a)), min: 0, max: 1, valueLabel: String(Math.ceil((e.b - ctx.now) / MIN)), label: "Min", style: "circularCapacity" })
      : VStack({ spacing: 0 }, Icon("calendar", { font: 17, label: "Next block" }), Text(e ? formatOf(ctx.locale, { hour: "numeric", minute: "2-digit", hour12: ctx.units.hours === 12, timeZone: ctx.timeZone }).format(new Date(e.a)) : "–", { font: 15, weight: "bold", lineLimit: 1, minScale: 0.6 })); },
    rectangular: ctx => { const e = pick(ctx.state, ctx.now); return VStack({ align: "leading", spacing: 0, maxWidth: "infinity", frameAlign: "leading" },
      Text(e ? (e.a <= ctx.now ? "Now · " : clock(ctx)(e.a) + " · ") + what(e) : "Next block", { font: 15, weight: "semibold", lineLimit: 1, minScale: 0.6 }),
      Text(e ? e.t : "Nothing planned", { font: 15, lineLimit: 2, minScale: 0.6 })); },
    inline: ctx => { const e = pick(ctx.state, ctx.now); return Text(e ? clock(ctx)(e.a) + " " + e.t : "Nothing planned"); },
  },
};
