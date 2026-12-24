// Tonight's read: the evening brief on the reMarkable and where to carry on in his book (spec A), from locus.
{ const call = connector.call, json = t => { try { const x = typeof t === "string" ? JSON.parse(t) : t; return typeof x === "object" ? x : null; } catch {} }, inner = d => (d && Object.keys(d).join() === "result" ? json(d.result) : null); connector.call = async (tool, input) => { const r = await call(tool, input), d = inner(r.data) ?? json(r.text) ?? (r.text[0] === "{" ? json("[" + r.text.replace(/\}\s*\n\{/g, "},{") + "]") : null) ?? r.data; return { text: r.text, data: d?.result === null && Object.keys(d).length === 1 ? null : inner(d) ?? d }; }; }

// from parts.js, as it is
const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const system = ({ ground = { light: "#FFFFFF", dark: "#1F1F1F" }, well = { light: "#F4F4F4", dark: "#2C2C2C" }, ink = { light: "#1A1A1A", dark: "#EFEFEF" }, gray = { light: "#1A1A1AB3", dark: "#EFEFEFB3" }, accent = ink, muted = { light: "#1A1A1A9E", dark: "#EFEFEF8C" } } = {}) => {
  const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: ink, lineLimit: 1, ...o }), pill = (label, color, { icon, font = 15, ...o }) => HStack({ spacing: 6, clip: "capsule", ...o }, icon ? Icon(icon, { font: 17, weight: "semibold", color }) : null, t(label, font, "semibold", { color, padding: { trailing: icon ? 4 : 0 } }));
  return { ground, well, ink, gray, accent, muted, t, second: (s, font = 15, o = {}) => t(s, font, "regular", { color: gray, ...o }),
    main: (label, action, args, o) => Button({ action, args, hidden: o?.hidden }, pill(label, ground, { height: 40, padding: { horizontal: 16 }, background: ink, ...o, hidden: undefined })),
    quiet: (label, action, args, o) => Button({ action, args, hidden: o?.hidden }, pill(label, ink, { height: 32, padding: { horizontal: 12 }, border: { color: { color: ink, opacity: 0.2 }, width: 1 }, ...o, hidden: undefined })),
    round: (icon, label, action, args, o) => Button({ action, args, hidden: o?.hidden }, Icon(icon, { label, font: 17, color: gray, width: 32, height: 32, ...o, hidden: undefined })),
    tile: (name, o = {}) => Icon(name, { font: 20, color: accent, width: 36, height: 36, background: well, cornerRadius: 12, ...o }),
    hero: (label, value, font = 34, o = {}) => VStack({ align: "leading", spacing: 2 }, t(label, 15, "regular", { color: gray }), t(value, font, "bold", { contentTransition: "numericText", accentable: true, ...o })),
    pair: (title, line, font = 15, o = {}) => VStack({ align: "leading", spacing: font > 13 ? 6 : 4, maxWidth: "infinity", frameAlign: "leading" }, t(title, font, "semibold", o), line ? t(line, font, "regular", { color: gray, ...o }) : null),
    chip: (value, font = 15, o = {}) => t(value, font, "bold", { color: ground, background: accent, cornerRadius: 10, height: 36, padding: { horizontal: 8 }, ...o }),
    box: (o, ...kids) => VStack({ align: "leading", spacing: 6, padding: 12, background: well, cornerRadius: 16, ...o }, kids),
    root: { containerBackground: { linear: [ground, ground] }, tint: accent, color: ink, lineGap: 3, padding: 4, ...FULL } }; };
const count = (n, one, many = one + "s") => n + " " + (+n === 1 ? one : many);

const BLUE = "#89B4FA";
const { t, second, main, quiet, round, tile, muted, root } = system({ ground: "#121214", well: "#232326", ink: "#FFFFFF", gray: "#FFFFFFB3", muted: "#FFFFFF8C", accent: BLUE });
const LEFT = { maxWidth: "infinity", frameAlign: "leading" }, P = { privacy: true };
const OWN = "From Claude (not from your sources):";
const str = v => (typeof v === "string" ? v.trim() : "");

const read = async (ctx, tool, input) => { const s = ctx.state; if (s.byTap && !ctx.isTap) return null; if (s.tapUntil > ctx.now) input = s.tapInput; try { const r = await connector.call(tool, input); if (s.tapInput && !s.tapUntil) s.byTap = s.tapInput = null; s.tapUntil = 0; return s.byTap && !r.text && !r.data ? null : r; } catch (e) { if (e.confirm) { s.tapUntil = ctx.now + 20000; s.tapInput = input; } else if (!e.message.endsWith("only in an action, after a tap")) throw e; s.byTap = true; return null; } };

const KIND = { answers: "your questions answered", research: "a paper", connection: "a connection", claude: "from Claude", ideas: "your ideas again" };
const hourOf = ctx => +formatOf(ctx.locale, { hour: "numeric", hour12: false, timeZone: ctx.timeZone }).format(new Date(ctx.now)) % 24;
const FORMATS = new Map(), formatOf = (locale, options) => { const key = locale + JSON.stringify(options); if (!FORMATS.has(key)) FORMATS.set(key, new Intl.DateTimeFormat(locale, options)); return FORMATS.get(key); };

widget = {
  layout: 2,
  initialState: { brief: null, book: null, open: 0, at: 0, byTap: null, tapUntil: 0, tapInput: null },
  refreshMinutes: 30,
  async load(ctx) {
    const r = await read(ctx, "tonight", {});
    if (!r) return;
    const d = r.data, s = ctx.state;
    if (!d || typeof d !== "object" || !("brief" in d) || !("book" in d)) throw new Error("locus sent no reading");
    const b = d.brief, k = d.book;
    s.brief = b && typeof b === "object" ? { today: !!b.today, pages: +b.pages || 0,
      lead: str((Array.isArray(b.parts) ? b.parts : []).find(p => p?.kind === "research")?.heading).slice(0, 160),
      inside: (Array.isArray(b.parts) ? b.parts : []).map(p => KIND[p?.kind] + (p?.count ? " (" + p.count + ")" : "")).filter(x => x && !x.startsWith("undefined")).join(", ") } : null;
    s.book = k && typeof k === "object" ? { title: str(k.title) || "Your book", chapter: str(k.chapter), page: +k.page || 0, pages: +k.pages || 0, next: str(k.next_chapter), nextPage: +k.next_chapter_page || 0 } : null;
    s.open = +d.answers_open || 0;
    s.at = ctx.now;
  },
  timeline(ctx) { return ctx.state.tapUntil > ctx.now ? [{ at: ctx.state.tapUntil, state: { tapUntil: 0 } }] : []; },
  actions: { refresh(ctx) { ctx.isTap = true; return widget.load(ctx); } },
  leftOut: { small: ["refresh"] },
  render(ctx) {
    const s = ctx.state, f = ctx.family, now = ctx.now, small = f === "small", b = s.brief, k = s.book;
    const again = o => s.tapUntil > now ? Button({ action: "refresh" }, t("Tap again", 13, "semibold", { padding: { horizontal: 10 }, height: 32, background: "#232326", clip: "capsule" }))
      : round("arrow-clockwise", "Refresh", "refresh", {}, o);
    if ((!s.at && s.byTap) || s.tapUntil > now)
      return VStack({ ...root, spacing: 8, align: "leading" }, t("Tonight's read", 17, "semibold", LEFT), second("Brief and book", 13, LEFT), Spacer(),
        Button({ action: "refresh", maxWidth: "infinity" }, t(s.tapUntil > now ? "Tap again" : "Load", 15, "semibold", { color: "#121214", maxWidth: "infinity", height: 36, background: BLUE, clip: "capsule" })));
    const ready = b && b.today, state = ready ? "Brief ready" : hourOf(ctx) < 16 ? "Brief after 3 pm" : "No brief today";
    const pagesLine = ready ? (b.pages ? count(b.pages, "page") + " in Reading/Digest" : "In Reading/Digest") : "Written each afternoon";
    // The motif: the whole book as a bar, a blue bookmark where he is.
    const bar = w => { const share = k && k.pages ? Math.min(1, k.page / k.pages) : 0;
      return ZStack({ align: "leading", width: w, height: 14, label: "Where you are in the book" },
        Capsule({ fill: { color: "#FFFFFF", opacity: 0.16 }, width: w, height: 8 }),
        Capsule({ fill: BLUE, width: Math.max(8, share * w), height: 8, privacy: true }),
        RoundedRectangle({ radius: 2, fill: BLUE, width: 6, height: 14, offset: { x: Math.max(0, share * w - 6), y: 0 }, privacy: true })); };
    const page = (font) => VStack({ align: "leading", spacing: 2 }, second(k ? "Carry on from" : "Your book", 15), t(k ? "p. " + k.page : "None", font, "bold", { color: BLUE, accentable: true, contentTransition: "numericText" }));
    const bookLines = lines => k ? VStack({ align: "leading", spacing: 6, ...LEFT }, t(k.title, 15, "semibold", { ...P, lineLimit: lines, ...LEFT }), second(k.chapter || "", 13, { ...P, lineLimit: 2, ...LEFT })) : second("Put a book in Reading/In-Progress", 13, { lineLimit: 2, ...LEFT });
    const briefBlock = (lines) => VStack({ align: "leading", spacing: 8, ...LEFT },
      HStack({ spacing: 6 }, Icon(ready ? "book-open" : "clock", { font: 17, color: ready ? BLUE : undefined, label: ready ? "Ready" : "Not yet" }), t(state, 15, "semibold")),
      second(pagesLine, 13, LEFT),
      ready && b.lead && lines ? t(b.lead, 15, "regular", { ...P, lineLimit: lines, ...LEFT }) : null,
      ready && b.inside && lines > 2 ? second("With " + b.inside, 13, { ...P, lineLimit: 4, ...LEFT }) : null);
    const answers = second(s.open ? count(s.open, "answer") + " waiting for you" : "No answers waiting", 15, LEFT);

    if (small)
      return VStack({ ...root, spacing: 4, align: "leading" }, HStack({ align: "top", spacing: 0 }, t(ready ? "Brief ready" : "Tonight", 15, "semibold", { color: ready ? BLUE : undefined, ...LEFT }), s.byTap ? again() : null),
        Spacer({ minLength: 0 }), page(28), bar(122), s.byTap ? null : second(k ? k.title : "No book yet", 13, { ...P, lineLimit: 2, ...LEFT }));
    if (f === "medium")
      return VStack({ ...root, spacing: 8, align: "leading" },
        HStack({ spacing: 16, align: "top", maxHeight: "infinity" }, VStack({ align: "leading", spacing: 6, width: 120 }, page(34), bar(120)),
          VStack({ align: "leading", spacing: 4, ...LEFT }, HStack({ align: "top", spacing: 4 }, t(state, 15, "semibold", { color: ready ? BLUE : undefined, ...LEFT }), HStack({ margin: { top: -8, trailing: -8 } }, again())),
            second(pagesLine, 13, { lineLimit: 2, ...LEFT }), k && k.chapter ? second(k.chapter, 13, { ...P, lineLimit: 2, ...LEFT }) : null)));
    const top = HStack({ spacing: 8, align: "top" }, page(48), Spacer(), f === "extraWide" ? null : again({ frameAlign: "topTrailing" }));
    const nextCh = k && k.next ? second("Then " + k.next + (k.nextPage ? ", p. " + k.nextPage : ""), 13, { ...P, lineLimit: 2, ...LEFT }) : null;
    if (f === "extraWide")
      return HStack({ ...root, spacing: 32, align: "top" },
        VStack({ spacing: 14, ...FULL, frameAlign: "topLeading" }, top, bar(ctx.width / 2 - 56), bookLines(2), nextCh, Spacer({ minLength: 0 }), answers),
        VStack({ spacing: 12, ...FULL, frameAlign: "topLeading" }, HStack({ align: "top", spacing: 0 }, briefBlock(0), again({ frameAlign: "topTrailing" })), ready && b.lead ? t(b.lead, 17, "regular", { ...P, lineLimit: 5, ...LEFT }) : null, Spacer({ minLength: 0 }), ready && b.inside ? second("With " + b.inside, 15, { ...P, lineLimit: 4, ...LEFT }) : null));
    if (f === "extraLarge")
      return VStack({ ...root, spacing: 16, align: "leading" }, top, bar(ctx.width - 40), bookLines(2), nextCh, Divider(), briefBlock(4), Spacer({ minLength: 0 }), answers);
    return VStack({ ...root, spacing: 12, align: "leading" }, top, bar(ctx.width - 40), bookLines(1), Spacer({ minLength: 0 }), briefBlock(2), answers);
  },
  extraWide: ctx => widget.render(ctx),
  lockScreen: {
    circular: ctx => { const k = ctx.state.book; return k && k.pages ? Gauge({ value: Math.min(k.page, k.pages), max: k.pages, valueLabel: String(k.page), label: "Page", style: "circularCapacity" }) : VStack({ spacing: 0 }, Icon("book-open", { font: 17, label: "Book" }), Text("–", { font: 15, weight: "bold" })); },
    rectangular: ctx => { const s = ctx.state, k = s.book, ready = s.brief && s.brief.today; return VStack({ align: "leading", spacing: 0, maxWidth: "infinity", frameAlign: "leading" },
      Text(ready ? "Brief ready" : "Tonight's read", { font: 15, weight: "semibold", lineLimit: 1, minScale: 0.6 }),
      Text(k ? k.title : "No book yet", { font: 15, lineLimit: 1, minScale: 0.6 }),
      Text(k ? "From p. " + k.page : "Reading/In-Progress", { font: 15, lineLimit: 1, minScale: 0.6, color: "secondary" })); },
    inline: ctx => { const s = ctx.state, k = s.book; return Text(s.brief && s.brief.today ? "Brief ready" + (k ? ", p. " + k.page : "") : k ? "Read from p. " + k.page : "Tonight's read"); },
  },
};
