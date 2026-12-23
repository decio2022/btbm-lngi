<script setup lang="ts" vapor>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { ZERO_TEXT, readingHtml } from './core/render';
import HtmlBlock from './components/HtmlBlock.vue';
import OrdinalBox from './components/OrdinalBox.vue';
import {
    DISPLAY_MODES,
    START_MS,
    lngiLevels,
    lngiStep,
    milestoneRows,
    type MilestoneRow,
    ordinalAtValue,
    remarkableValue,
    renderOrdinal,
    searchOrdinal,
    timeAtValue,
    type DisplayMode,
} from './core/wasm';
import {
    PRE_START_MS,
    SPEED_MAX,
    formatDuration,
    formatDurationShort,
    formatMoment,
    useClock,
} from './composables/useClock';
import { translate } from './core/i18n';
import { DESC_ZH } from './core/descriptions.zh';
import { MIN_PANEL_HEIGHT, useSettings, type CaptionMode, type View } from './composables/useSettings';

/** `import.meta` is not usable in the template, so pull it out in the script. */
const isDev = import.meta.env.DEV;

// Running fast from the past stops on arrival at the live moment; the
// developer build runs straight through it.
const clock = useClock({ stopAtLive: !isDev, persist: true });
const settings = useSettings();

const started = computed(() => clock.elapsedMs.value >= 0);

/** The computed ordinal (canonical plain form) plus progress. Mode-independent. */
const step = computed(() => lngiStep(clock.elapsedMs.value));

/** Column cap, clamped to a non-negative integer (`0` = no cap). */
const maxColumns = computed(() => Math.max(0, Math.floor(settings.maxColumns.value) || 0));

/**
 * The typography the ordinal boxes draw with.
 *
 * It is passed down as a string so a painter only re-reads the computed style
 * when the font actually changes, instead of on every frame.
 */
const styleKey = computed(() => `${settings.fontFamily.value}|${settings.fontSize.value}`);

/** Progress through the current level, for the bar under the hero. */
const main = computed(() => ({ percent: step.value.percent }));

/**
 * Copy the ordinal as the core spells it, not as it is drawn.
 *
 * The drawn form depends on the panel's notation; the plain form is the one
 * that can be pasted back into the search field or another implementation.
 */
const copiedId = ref<string | null>(null);
let copyTimer: number | undefined;

async function copyOrdinal(id: string): Promise<void> {
    const text = step.value.ordinal;
    try {
        await navigator.clipboard.writeText(text);
    } catch {
        // `clipboard` needs a secure context; the dev server is not always one.
        const area = document.createElement('textarea');
        area.value = text;
        area.style.position = 'fixed';
        area.style.opacity = '0';
        document.body.appendChild(area);
        area.select();
        document.execCommand('copy');
        area.remove();
    }
    copiedId.value = id;
    clearTimeout(copyTimer);
    copyTimer = window.setTimeout(() => (copiedId.value = null), 1200);
}

/**
 * Level bars: one row per level the walk is currently nested in, outermost
 * first. The top row counts toward the next family term, the bottom one is the
 * same progress the main bar shows.
 *
 * They are redrawn on a short timer rather than every frame. The labels only
 * change when the walk crosses a level boundary, while the widths move by a
 * fraction of a percent per frame, and building the stack means walking the
 * whole descent in the core — too much to pay for on every frame.
 */
interface LevelBar {
    /**
     * The level's own term. Rows are keyed by it so a completed level is
     * replaced instead of reused: with an index key the new level inherits the
     * finished row's width and the CSS transition animates the fill backwards,
     * which at speed is the only thing you ever see.
     */
    key: string;
    percent: number;
    /** Elapsed milliseconds at which the level completes. */
    atMs: number;
    left: string;
}

const levelBars = ref<LevelBar[]>([]);
/** Rows per page. The walk descends past thirty levels, so the stack is paged. */
const LEVEL_BAR_PAGE = 10;
const levelBarPage = ref(0);
const levelBarPages = computed(() => Math.max(1, Math.ceil(levelBars.value.length / LEVEL_BAR_PAGE)));
/**
 * The walk's depth drifts, so the page the reader picked can end up past the
 * last one. It stays there and simply renders nothing — snapping back to the
 * last populated page would yank the stack out from under them.
 */
const visibleLevelBars = computed(() =>
    levelBars.value.slice(
        levelBarPage.value * LEVEL_BAR_PAGE,
        (levelBarPage.value + 1) * LEVEL_BAR_PAGE,
    ),
);
/** `3/4` normally; just `3` when the page sits past the last populated one. */
const levelBarPageLabel = computed(() =>
    levelBarPage.value + 1 <= levelBarPages.value
        ? `${levelBarPage.value + 1}/${levelBarPages.value}`
        : `${levelBarPage.value + 1}`,
);
/**
 * Labels repeat heavily as the walk moves inside one level, so memoize them.
 */
const levelBarHtml = new Map<string, string>();
/**
 * Redraw cadence of the stack, in ms. Building the levels walks the whole
 * descent in the core, so it is not something to do on every frame; at 20 Hz
 * the widths still move by a fraction of a percent per update.
 */
const LEVEL_BAR_INTERVAL = 50;
let levelBarStamp = 0;

/**
 * The level's term in the hero's current structure.
 *
 * The stack belongs to the hero, so it has to follow the same mode: switching
 * the hero between Layer, Index and Annotated switches these labels too.
 * Reading the mode here (rather than when the rows are built) is also what
 * makes the labels re-render the moment the setting changes.
 */
function levelBarLabel(plain: string): string {
    const mode = heroMode.value;
    const key = mode + '|' + plain;
    const hit = levelBarHtml.get(key);
    if (hit !== undefined) return hit;
    const html = renderOrdinal(plain, mode, false, 0);
    if (levelBarHtml.size > 1024) levelBarHtml.clear();
    levelBarHtml.set(key, html);
    return html;
}

/** A span, switching to scientific notation once years stop being readable. */
function formatSpan(ms: number): string {
    if (!Number.isFinite(ms)) return '∞';
    const years = ms / (365 * 86_400_000);
    if (years >= 1e5) {
        const unit = settings.lang.value === 'zh' ? '年' : 'y';
        return `${years.toExponential(1).replace('e+', 'e')}${unit}`;
    }
    return formatDurationShort(ms, settings.lang.value);
}

watch(
    step,
    () => {
        const now = Date.now();
        if (now - levelBarStamp < LEVEL_BAR_INTERVAL) return;
        levelBarStamp = now;
        const elapsed = clock.elapsedMs.value;
        levelBars.value = lngiLevels(elapsed).map((l) => ({
            key: l.ordinal,
            percent: l.percent,
            atMs: l.atMs,
            left: formatSpan(l.atMs - elapsed),
        }));
    },
    { immediate: true },
);

/** Before the start point the ordinal is pinned to (0); only show the remaining time here. */
const elapsedText = computed(() =>
    started.value
        ? formatDuration(clock.elapsedMs.value, settings.lang.value)
        : `${formatDuration(-clock.elapsedMs.value, settings.lang.value)} ${t('until start')}`,
);

/**
 * The time is set as a distance from now, on a stack of sliders, one per
 * granularity — the way an odometer reads. Each level carries only its own
 * digit, so "3 days 7 hours" is set on two independent tracks instead of one
 * hair-trigger control. The distance runs into the past or into the future;
 * [`reelFuture`] says which.
 *
 * Levels are chosen by the user: the largest selected one is unbounded (up to
 * the available range), the rest wrap at their natural base.
 */
const REWIND_UNITS = [
    { id: 'millennium', label: 'millennia', ms: 1000 * 365 * 86_400_000, base: Number.POSITIVE_INFINITY },
    { id: 'century', label: 'centuries', ms: 100 * 365 * 86_400_000, base: 10 },
    { id: 'decade', label: 'decades', ms: 10 * 365 * 86_400_000, base: 10 },
    { id: 'year', label: 'years', ms: 365 * 86_400_000, base: 10 },
    { id: 'day', label: 'days', ms: 86_400_000, base: 365 },
    { id: 'hour', label: 'hours', ms: 3_600_000, base: 24 },
    { id: 'minute', label: 'minutes', ms: 60_000, base: 60 },
    { id: 'second', label: 'seconds', ms: 1000, base: 60 },
] as const;

/** Selected levels, largest first. */
const activeUnits = computed(() =>
    REWIND_UNITS.filter((u) => settings.rewindUnits.value.includes(u.id)),
);

function isUnitActive(id: string) {
    return settings.rewindUnits.value.includes(id);
}

function toggleUnit(id: string) {
    const current = settings.rewindUnits.value;
    const next = current.includes(id)
        ? current.filter((u) => u !== id)
        : [...current, id];
    // At least one level has to remain, otherwise there is no control at all.
    if (next.length === 0) return;
    settings.rewindUnits.value = next;
}

/**
 * Which side of now the reels measure. It follows the view whenever the view
 * is off the live moment; on it there is no side to follow, so the last one
 * stands and decides where the next drag goes.
 */
const reelFuture = ref(false);

watch(
    () => (clock.atLive.value ? 0 : Math.sign(clock.offsetMs.value)),
    (side) => {
        if (side !== 0) reelFuture.value = side > 0;
    },
    { immediate: true },
);

/**
 * Pick the side. A view that is already off the live moment is mirrored
 * across it — three days ago becomes three days ahead — so the reels keep
 * reading what is on screen.
 */
function setReelSide(future: boolean) {
    reelFuture.value = future;
    if (clock.atLive.value) return;
    clock.setOffset((future ? 1 : -1) * Math.abs(clock.offsetMs.value));
}

/**
 * How far the reels reach. The past ends where the clock says it does; the
 * future has no end of its own, so it is given the same run as the stretch
 * before the start.
 */
const reelSpanMs = computed(() => (reelFuture.value ? PRE_START_MS : clock.maxRewindMs.value));

/** The distance from now, split into one digit per active level. */
const rewindDigits = computed(() => {
    let rest = clock.atLive.value ? 0 : Math.abs(clock.offsetMs.value);
    const out: Record<string, number> = {};
    for (const unit of activeUnits.value) {
        const digit = Math.floor(rest / unit.ms);
        out[unit.id] = digit;
        rest -= digit * unit.ms;
    }
    return out;
});

/** Range of a level: the largest one is limited only by the available range. */
function maxFor(index: number): number {
    const unit = activeUnits.value[index];
    if (index === 0) {
        return Math.max(0, Math.floor(reelSpanMs.value / unit.ms));
    }
    return Math.min(unit.base, Math.floor(reelSpanMs.value / unit.ms));
}

/**
 * A reel's digit as text. A jump to a far landmark leaves the view aeons from
 * now, and the top reel then holds a number too long for its column.
 */
function reelText(digit: number): string {
    return digit < 1e7 ? String(digit) : digit.toExponential(1).replace('e+', 'e');
}

/** Track fill for a reel, as a CSS custom property the slider's track reads. */
function fillStyle(index: number): Record<string, string> {
    const max = maxFor(index);
    const value = rewindDigits.value[activeUnits.value[index].id] ?? 0;
    const pct = max > 0 ? Math.round(Math.min(1, value / max) * 100) : 0;
    return { '--fill': `${pct}%` };
}

function onReel(index: number, event: Event) {
    const digit = Number((event.target as HTMLInputElement).value);
    let total = 0;
    activeUnits.value.forEach((u, i) => {
        total += (i === index ? digit : rewindDigits.value[u.id]) * u.ms;
    });
    clock.setOffset(reelFuture.value ? total : -total);
}

const rewinding = computed(() => clock.rewindMs.value > 0);

/**
 * In live mode the set time is off screen but still running; say where it has
 * got to, so that leaving live mode is not a leap in the dark.
 */
const heldText = computed(() => {
    const mine = clock.heldTime.value;
    if (!mine) return '';
    const lang = settings.lang.value;
    const speed = mine.speed === 1 ? '' : ` · ${speedNumber(mine.speed)}×`;
    const paused = mine.paused ? ` · ${t('paused')}` : '';
    return `${t('your set time:')} ${formatMoment(START_MS + mine.elapsedMs, lang)}${speed}${paused}`;
});

/**
 * The jump field is a plain text input — a native `datetime-local` brings the
 * browser's own widget and look, which does not match the rest of the card.
 * The stamp is `YYYY-MM-DD HH:mm:ss` in local time.
 */
function formatStamp(ms: number): string {
    const d = new Date(ms);
    // Past what a `Date` can hold there is no stamp to write; the field falls
    // back to its placeholder.
    if (Number.isNaN(d.getTime())) return '';
    const p = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/**
 * The inverse of [`formatStamp`], deliberately loose: it takes the first
 * date-like run anywhere in the text, so `公元前209年7月，大泽乡起义` parses just
 * as well as a bare timestamp. Years may be BC (`公元前`, `BC`, or a leading
 * `-`), and the time of day, month and day are all optional.
 */
function parseStamp(text: string): number | null {
    // Chinese keyboards produce full-width digits, dashes, colons and spaces.
    const s = text
        .replace(/[０-９]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0))
        .replace(/[：]/g, ':')
        .replace(/[－—–]/g, '-')
        .replace(/[／]/g, '/')
        .replace(/[．]/g, '.')
        .replace(/[\u3000]/g, ' ');

    const build = (
        era: string | undefined,
        y: number,
        mo: number,
        d: number,
        h = 0,
        mi = 0,
        sec = 0,
    ): number | null => {
        if (!(mo >= 1 && mo <= 12 && d >= 1 && d <= 31 && h <= 23 && mi <= 59 && sec <= 59)) {
            return null;
        }
        // `公元前209年` is astronomical year -208.
        const year = era === '公元前' || era === 'BC' ? -(y - 1) : y;
        // The constructor maps years 0-99 to the 1900s, so set the year after.
        const date = new Date(2000, 0, 1, 0, 0, 0, 0);
        date.setFullYear(year, mo - 1, d);
        date.setHours(h, mi, sec, 0);
        const t = date.getTime();
        return Number.isFinite(t) ? t : null;
    };
    const time = String.raw`(?:\s*[T,，]?\s*(\d{1,2}):(\d{2})(?::(\d{2}))?)?`;

    // 公元前209年7月1日 12:30
    const zh = new RegExp(
        `(公元前|公元)?\\s*(\\d{1,7})\\s*年(?:\\s*(\\d{1,2})\\s*月)?(?:\\s*(\\d{1,2})\\s*[日号])?` + time,
    ).exec(s);
    if (zh) {
        return build(zh[1], +zh[2], zh[3] ? +zh[3] : 1, zh[4] ? +zh[4] : 1, +(zh[5] ?? 0), +(zh[6] ?? 0), +(zh[7] ?? 0));
    }

    // 2026-10-31 20:13:33, -0209-07-01, 2026/10/31
    const iso = new RegExp(
        `(公元前|公元|BC|AD)?\\s*(-?\\d{1,7})\\s*[-/.]\\s*(\\d{1,2})\\s*[-/.]\\s*(\\d{1,2})` + time,
    ).exec(s);
    if (iso) {
        return build(iso[1], +iso[2], +iso[3], +iso[4], +(iso[5] ?? 0), +(iso[6] ?? 0), +(iso[7] ?? 0));
    }

    // 2026-10
    const ym = /^\s*(公元前|公元|BC|AD)?\s*(-?\d{1,7})\s*[-/.]\s*(\d{1,2})\s*$/.exec(s);
    if (ym) return build(ym[1], +ym[2], +ym[3], 1);

    // A bare year.
    const y = /^\s*(公元前|公元|BC|AD)?\s*(-?\d{1,7})\s*年?\s*$/.exec(s);
    if (y) return build(y[1], +y[2], 1, 1);

    return null;
}

/**
 * Draft while the field is being edited; `null` means "follow the view". The
 * field would otherwise be rewritten every second and eat the user's typing.
 */
const jumpDraft = ref<string | null>(null);
const jumpValue = computed(() =>
    jumpDraft.value ?? formatStamp(START_MS + clock.elapsedMs.value),
);

function onJumpFocus() {
    jumpDraft.value = jumpValue.value;
}

function onJumpInput(event: Event) {
    jumpDraft.value = (event.target as HTMLInputElement).value;
}

/**
 * Set the time to the moment in the field. A date before now looks back at
 * it; a date after now goes there just the same, and the walk is shown as far
 * along as it will be by then.
 */
function onJumpCommit() {
    const text = jumpDraft.value;
    jumpDraft.value = null;
    if (!text) return;
    const target = parseStamp(text);
    if (target === null) return;
    clock.seek(target - START_MS);
}
/**
 * The speed slider is signed and logarithmic throughout. A single log scale
 * squeezes `0×…2×` into a couple of pixels of a phone-width track, which makes
 * slow speeds — and slowing down from a fast one — almost impossible to land
 * on, so the track is split into four: a hair of linear core so `0×` stays
 * reachable, then three logarithmic runs. `0.01×…2×` gets the widest, since
 * that is the range slow motion and gentle rewind live in.
 *
 * These are the slider units per segment, and the speed at the end of each;
 * the far end of the last one is the clock's own `SPEED_MAX`.
 */
const SPEED_CORE = 0.3;
const SPEED_CORE_MAX = 0.01;
const SPEED_BAND = 3;
const SPEED_BAND_MAX = 2;
const SPEED_MID = 5;
const SPEED_MID_MAX = 100;
const SPEED_RANGE = 8;

/** Position of `a` (a magnitude) inside `[from, to]`, log-spaced. */
function logPos(a: number, from: number, to: number, v0: number, v1: number): number {
    return v0 + ((v1 - v0) * Math.log10(a / from)) / Math.log10(to / from);
}

/** The inverse of [`logPos`]. */
function logSpeed(v: number, from: number, to: number, v0: number, v1: number): number {
    return from * (to / from) ** ((v - v0) / (v1 - v0));
}

function speedToExp(s: number): number {
    const a = Math.abs(s);
    if (a === 0) return 0;
    let pos: number;
    if (a <= SPEED_CORE_MAX) {
        pos = (a / SPEED_CORE_MAX) * SPEED_CORE;
    } else if (a <= SPEED_BAND_MAX) {
        pos = logPos(a, SPEED_CORE_MAX, SPEED_BAND_MAX, SPEED_CORE, SPEED_BAND);
    } else if (a <= SPEED_MID_MAX) {
        pos = logPos(a, SPEED_BAND_MAX, SPEED_MID_MAX, SPEED_BAND, SPEED_MID);
    } else {
        pos = logPos(a, SPEED_MID_MAX, SPEED_MAX, SPEED_MID, SPEED_RANGE);
    }
    return Math.sign(s) * pos;
}

function expToSpeed(v: number): number {
    const a = Math.abs(v);
    let mag: number;
    if (a <= SPEED_CORE) {
        mag = (a / SPEED_CORE) * SPEED_CORE_MAX;
    } else if (a <= SPEED_BAND) {
        mag = logSpeed(a, SPEED_CORE_MAX, SPEED_BAND_MAX, SPEED_CORE, SPEED_BAND);
    } else if (a <= SPEED_MID) {
        mag = logSpeed(a, SPEED_BAND_MAX, SPEED_MID_MAX, SPEED_BAND, SPEED_MID);
    } else {
        mag = logSpeed(a, SPEED_MID_MAX, SPEED_MAX, SPEED_MID, SPEED_RANGE);
    }
    return Math.sign(v) * mag;
}

/** Set the speed, capped to the range. */
function applySpeed(next: number) {
    if (!Number.isFinite(next)) return;
    clock.timeSpeed.value = Math.sign(next) * Math.min(SPEED_MAX, Math.abs(next));
}

const speedExp = computed(() => speedToExp(clock.timeSpeed.value));

function setSpeedExp(event: Event) {
    applySpeed(expToSpeed(Number((event.target as HTMLInputElement).value)));
}

/** The bare number in the speed box — no `×`, so it can be typed back in. */
function speedNumber(s: number): string {
    if (Math.abs(s) < 1e-9) return '0';
    const a = Math.abs(s);
    const n =
        a < 1e6 ? String(Number(a.toPrecision(6))) : a.toExponential(1).replace('e+', 'e');
    return `${s < 0 ? '-' : ''}${n}`;
}

const speedField = ref(speedNumber(clock.timeSpeed.value));
/** While the box has focus its text belongs to the reader, not the clock. */
const speedFieldActive = ref(false);

watch(
    () => clock.timeSpeed.value,
    (s) => {
        if (!speedFieldActive.value) speedField.value = speedNumber(s);
    },
    { immediate: true },
);

function commitSpeed() {
    // A pasted or IME-typed minus may be the typographic one.
    const raw = String(speedField.value).trim().replace('−', '-');
    const n = Number(raw);
    if (raw !== '' && Number.isFinite(n)) applySpeed(n);
    speedField.value = speedNumber(clock.timeSpeed.value);
}

function editSpeed(event: Event) {
    speedField.value = (event.target as HTMLInputElement).value;
}

function beginSpeedEdit() {
    speedFieldActive.value = true;
}

function endSpeedEdit() {
    speedFieldActive.value = false;
    commitSpeed();
}

/**
 * Outside dev, a clock frozen or reversed all the way into the earliest
 * reachable moment stops there and goes back to 1×. (Catching up with the live
 * moment is the clock's own business: see `stopAtLive`.)
 */
watch(clock.elapsedMs, () => {
    if (isDev) return;
    if (clock.timeSpeed.value !== 1 && clock.rewindMs.value >= clock.maxRewindMs.value) {
        clock.timeSpeed.value = 1;
        clock.setOffset(-clock.maxRewindMs.value);
    }
});

/** Where the set time sits relative to now: `3 days ago`, `1 year ahead`, `live`. */
const whereText = computed(() => {
    const lang = settings.lang.value;
    // A landmark jump can land aeons out, where spelled-out years stop being
    // readable.
    const span = (ms: number) =>
        ms / (365 * 86_400_000) >= 1e5 ? formatSpan(ms) : formatDuration(ms, lang);
    if (rewinding.value) return `${span(clock.rewindMs.value)} ${t('ago')}`;
    const ahead = clock.aheadMs.value;
    return ahead > 0 ? `${span(ahead)} ${t('ahead')}` : t('live');
});

/**
 * The same, for the card's heading. A paused clock says so as well — it slips
 * into the past at exactly the pace the number is counting, which is otherwise
 * a puzzling thing to watch.
 */
const rewindText = computed(() => {
    const where = whereText.value;
    return clock.paused.value ? `${where} · ${t('paused')}` : where;
});


/** Landmarks, in order; generated at build time. */
const milestones = milestoneRows();
// Descriptions are authored in `milestones.rs` and shipped inside the wasm, so
// the markup they carry is ours, not user input — `v-html` is safe there.

/**
 * Their arrival times, formatted once. `toLocaleString` is not cheap, and the
 * list re-renders every frame — recomputing 133 of them per frame would cost
 * more than the ordinal itself.
 */
const milestoneDates = computed(() =>
    milestones.map((m) => formatMoment(START_MS + m.atMs, settings.lang.value)),
);

/**
 * True when the time is not a real date — `LIMIT` says "never", and the far
 * end of the chain is aeons out — so the cell reads as a phrase, not a moment.
 */
const isRelative = (atMs: number) =>
    !Number.isFinite(atMs) || Math.abs(START_MS + atMs) > 8.64e15;

/**
 * SHO arrives at a fixed moment; Auto switches structure there — Layer is the
 * compact form below it, Index stays readable above.
 */
const SHO_MS =
    milestones.find((m) => m.ordinal === '(0)(1^(2))')?.atMs ?? Number.POSITIVE_INFINITY;

/**
 * The structure a moment is read in.
 *
 * Auto is the only mode that varies: it picks Layer below SHO and Index at or
 * above it. Resolving it per moment, rather than once per view, is what keeps
 * the hero, the level bars and the landmark table in agreement.
 */
function modeAt(atMs: number): DisplayMode {
    const setting = settings.defaultMode.value;
    if (setting !== 'auto') return setting;
    return atMs < SHO_MS ? 'layer' : 'index';
}

/** The hero's structure: the one the moment it shows is read in. */
const heroMode = computed<DisplayMode>(() => modeAt(clock.elapsedMs.value));

/**
 * The landmark's term as HTML, so the caret form the table is written in
 * (`(0)(1^(2))`) shows up as superscripts instead of literal `^` and `(…)`.
 * Zero is the empty matrix — the table stores it as an empty string — so it is
 * spelled out here. Entries that are not matrices (`LIMIT`) stay as text.
 */
function termHtml(ordinal: string, mode: DisplayMode): string {
    if (!ordinal) return ZERO_TEXT;
    try {
        // The table stores the walk's own spelling; mode is how it is drawn.
        return renderOrdinal(ordinal, mode, false, 0);
    } catch {
        return ordinal.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    }
}

/**
 * Each landmark in the structure its own moment is read in, so the whole card
 * follows the setting instead of always showing the Layer form.
 */
const milestoneTerms = computed(() =>
    milestones.map((m) => termHtml(m.ordinal, modeAt(m.atMs))),
);

/**
 * Whether the landmark is behind the walk.
 *
 * Zero is special: it is before every moment, so its landmark is always done —
 * even while the walk is still counting down to the start.
 */
const reached = (m: MilestoneRow) => m.ordinal === '' || m.atMs <= clock.elapsedMs.value;

/** The first landmark not yet reached at the *viewed* time. */
const nextMilestone = computed(() => milestones.find((m) => !reached(m)) ?? null);

/**
 * The first landmark the walk has not reached *now*. Rewinding moves
 * `nextMilestone` with the view but leaves this one where live time is, so the
 * list can show both: where you are looking, and where the walk actually is.
 */
const liveNext = computed(() => milestones.find((m) => m.atMs > clock.liveMs.value) ?? null);

const reachedCount = computed(() => milestones.filter(reached).length);

/** `LIMIT` has no arrival time; everything else does. */
const reachable = (atMs: number) => Number.isFinite(atMs);

/** Which landmark the card is showing: the live one, or a clicked one. */
const focused = ref<number | null>(null);

/** Index of the next landmark (the last one once everything is reached). */
const nextIndex = computed(() => {
    const next = nextMilestone.value;
    return next ? milestones.indexOf(next) : milestones.length - 1;
});

const shownIndex = computed(() => focused.value ?? nextIndex.value);
const shown = computed(() => milestones[shownIndex.value] ?? null);
const shownTerm = computed(() => milestoneTerms.value[shownIndex.value] ?? '');
const shownDate = computed(() =>
    shown.value ? formatMoment(START_MS + shown.value.atMs, settings.lang.value) : '',
);

/** The description in the chosen language, falling back to the English one. */
const shownDesc = computed(() => {
    const m = shown.value;
    if (!m) return '';
    return settings.lang.value === 'zh' ? (DESC_ZH[m.ordinal] ?? m.desc) : m.desc;
});

/**
 * The landmark read in the weaker notations.
 *
 * The readings are baked into the milestone table by its generator — converting
 * a long ordinal costs milliseconds, and doing it for every row at startup
 * would be far worse than the table itself.
 */
const shownReadings = computed(() => shown.value?.readings ?? []);

/** A signed distance in the chosen language: `3 years away` / `3 years ago`. */
function away(deltaMs: number): string {
    const d = formatDuration(Math.abs(deltaMs), settings.lang.value);
    if (deltaMs < 0) return `${d} ${t('ago')}`;
    return settings.lang.value === 'zh' ? `还有 ${d}` : `${d} away`;
}

/** Distance to the shown landmark, in the chosen language. */
const awayText = computed(() => {
    const m = shown.value;
    return m ? away(m.atMs - clock.elapsedMs.value) : '';
});

/**
 * When the walk reaches the next ordinal: the end of the innermost level it is
 * nested in. This is the moment the bar above is counting toward — not the next
 * landmark, which sits further out.
 */
const nextOrdinalAt = computed(() => {
    const stack = levelBars.value;
    return stack.length ? stack[stack.length - 1].atMs : null;
});

/**
 * A short distance to a moment ahead: `3.2s away`.
 *
 * Never past tense. The level stack is sampled at 20 Hz, and the innermost
 * level of a deep descent ends in well under that, so by the time its end is
 * read it is already behind the clock. That means "now", not "ago".
 */
function awayShort(deltaMs: number): string {
    const ahead = Math.max(0, deltaMs);
    // The last levels of the descent end in a fraction of a millisecond;
    // `formatDurationShort` keeps the exponent there instead of rounding to
    // `0.00s`, which would read as "already there".
    const text = formatDurationShort(ahead, settings.lang.value);
    return settings.lang.value === 'zh' ? `还有 ${text}` : `${text} away`;
}

const nextOrdinalAway = computed(() =>
    nextOrdinalAt.value === null ? '' : awayShort(nextOrdinalAt.value - clock.elapsedMs.value),
);

/** Position between the previous landmark and the next one, 0..1. */
const nextMilestonePercent = computed(() => {
    const next = nextMilestone.value;
    if (!next) return 1;
    const index = milestones.indexOf(next);
    const from = index > 0 ? milestones[index - 1].atMs : 0;
    const span = next.atMs - from;
    if (!(span > 0)) return 1;
    return Math.min(1, Math.max(0, (clock.elapsedMs.value - from) / span));
});

/** The three readings the caption toggles through, in order. */
const CAPTION_MODES: CaptionMode[] = ['ordinal', 'milestone', 'elapsed'];

/**
 * The hero caption: one line, one reading at a time. The percentage and the
 * time always describe the same thing — the ordinal the bar is counting to,
 * the next landmark, or the time since the start.
 */
const caption = computed(() => {
    const mode = settings.captionMode.value;
    if (mode === 'milestone') {
        const next = nextMilestone.value;
        return {
            percent: nextMilestonePercent.value,
            digits: 2,
            label: 'to next milestone',
            time: next ? away(next.atMs - clock.elapsedMs.value) : elapsedText.value,
        };
    }
    return {
        percent: main.value.percent,
        digits: 3,
        label: 'to next ordinal',
        time: mode === 'ordinal' ? nextOrdinalAway.value || elapsedText.value : elapsedText.value,
    };
});

function cycleCaption() {
    const i = CAPTION_MODES.indexOf(settings.captionMode.value);
    settings.captionMode.value = CAPTION_MODES[(i + 1) % CAPTION_MODES.length];
}

/**
 * Position between the landmark before the shown one and the shown one, 0..1.
 * A reached landmark sits at 1; `LIMIT` has no stretch to measure.
 */
const shownProgress = computed(() => {
    const m = shown.value;
    if (!m || reached(m)) return 1;
    const index = shownIndex.value;
    const from = index > 0 ? milestones[index - 1].atMs : 0;
    const span = m.atMs - from;
    if (!(span > 0)) return 1;
    const ratio = (clock.elapsedMs.value - from) / span;
    return Math.min(1, Math.max(0, ratio));
});

const listEl = ref<HTMLElement | null>(null);

/**
 * Centre a row inside the list. Done by hand rather than with `scrollIntoView`,
 * which would also scroll the page — the card often sits below the fold, and
 * jumping there on load would be hostile.
 */
function scrollToIndex(index: number) {
    const list = listEl.value;
    const row = list?.children[index] as HTMLElement | undefined;
    if (!list || !row) return;
    const box = list.getBoundingClientRect();
    const cell = row.getBoundingClientRect();
    list.scrollTop += cell.top - box.top - (box.height - cell.height) / 2;
}

/** Clicking a row looks at it; clicking it again leaves the list where it is. */
function focusRow(index: number) {
    focused.value = focused.value === index ? null : index;
}

/** Drop the focus and jump the list back to where the walk actually is. */
function goLive() {
    focused.value = null;
    scrollToIndex(nextIndex.value);
}

/**
 * Landing this long before a landmark means its arrival can be watched — ten
 * seconds of *real* time, so the lead is scaled by the current speed. At 1×
 * that is the same ten virtual seconds; at 0.001× it is ten milliseconds,
 * which is the point: otherwise the arrival you came to watch is hours away.
 */
const JUMP_LEAD_MS = 10_000;

/** The lead in the walk's own time; frozen time falls back to 1×. */
function jumpLeadMs(): number {
    return JUMP_LEAD_MS * (Math.abs(clock.timeSpeed.value) || 1);
}

/**
 * Whether a landmark can be jumped to: any that has a moment at all, behind
 * the walk or ahead of it. `LIMIT` has none, so no button is offered there.
 */
function canJump(atMs: number): boolean {
    return Number.isFinite(atMs);
}

function jumpTo(atMs: number) {
    if (!canJump(atMs)) return;
    clock.seek(atMs - jumpLeadMs());
}

// Start at the last landmark already passed rather than at the first ordinal:
// the interesting part of a 133-entry list is where the walk actually is.
onMounted(() => scrollToIndex(Math.max(0, nextIndex.value - 1)));

// The list is destroyed while the bars are showing, so put it back where the
// walk is when the list returns instead of leaving it at the top.
watch(
    () => settings.view.value,
    (view) => {
        if (view !== 'list') return;
        nextTick(() => scrollToIndex(Math.max(0, nextIndex.value - 1)));
    },
);

/** UI text in the chosen language; notation names pass through unchanged. */
const t = (text: string) => translate(settings.lang.value, text);

const modeLabel = (id: DisplayMode | 'auto') => {
    if (id === 'auto') return t('Auto');
    const mode = DISPLAY_MODES.find((m) => m.id === id);
    if (!mode) return id;
    return settings.lang.value === 'zh' ? (mode.labelZh ?? mode.label) : mode.label;
};

/** What the hero's corner says: the resolved structure, with Auto called out. */
const heroModeLabel = computed(() =>
    settings.defaultMode.value === 'auto'
        ? `${t('Auto')} · ${modeLabel(heroMode.value)}`
        : modeLabel(heroMode.value),
);

/**
 * The milestone card holds two views: the upcoming bars and the full list.
 * They are two ways of reading the same table, so they share the header and
 * the detail block above, and only the body switches.
 */
const VIEWS: { id: View; label: string }[] = [
    { id: 'progress', label: 'Progress' },
    { id: 'list', label: 'List' },
];

/**
 * Upcoming landmarks as stacked bars — the "progress" view.
 *
 * Each bar covers one stretch (from the previous landmark to its own), so its
 * fill says how far into that level the walk is, not how far along the whole
 * timeline. Only the next few are drawn: the rest are centuries away, and the
 * list below already covers them.
 */
const BAR_ROWS = 16;

const barRows = computed(() => {
    const first = Math.max(0, nextIndex.value);
    const now = clock.elapsedMs.value;
    const out: { key: number; term: string; pct: number; left: string; hue: number }[] = [];
    for (let i = first; i < Math.min(milestones.length, first + BAR_ROWS); i++) {
        const m = milestones[i];
        const from = i > 0 ? milestones[i - 1].atMs : 0;
        const span = m.atMs - from;
        const ratio = Number.isFinite(span) && span > 0 ? (now - from) / span : 1;
        out.push({
            key: i,
            term: milestoneTerms.value[i],
            pct: Number.isFinite(ratio) ? Math.min(1, Math.max(0, ratio)) : 1,
            left: Number.isFinite(m.atMs)
                ? formatDurationShort(m.atMs - now, settings.lang.value)
                : t('never'),
            hue: (i * 37) % 360,
        });
    }
    return out;
});

/**
 * Ordinal -> moment.
 *
 * The walk is monotone in the value, so one lookup settles the arrival time.
 * The lookup bisects the curve, which is too costly for every keystroke, so
 * the field is debounced instead of searched on each `input` event.
 */
const searchText = ref('');
const searchQuery = ref('');
let searchTimer: ReturnType<typeof setTimeout> | undefined;

function onSearchInput(event: Event) {
    searchText.value = (event.target as HTMLInputElement).value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
        searchQuery.value = searchText.value;
    }, 250);
}

const search = computed(() => {
    const text = searchQuery.value.trim();
    if (!text) return { state: 'idle' as const, atMs: 0 };
    const value = searchOrdinal(text, settings.searchLayer.value);
    if (value === null) return { state: 'missing' as const, atMs: 0 };
    return { state: 'found' as const, atMs: timeAtValue(value) };
});

const searchAt = computed(() =>
    search.value.state === 'found'
        ? formatMoment(START_MS + search.value.atMs, settings.lang.value)
        : '',
);

const searchAway = computed(() =>
    search.value.state === 'found' ? away(search.value.atMs - clock.elapsedMs.value) : '',
);

/**
 * Date browser: the roundest ordinal inside a day, a month or a year.
 *
 * "Round" is measured by the value's denominator, so the answer is a landmark
 * (a level boundary of the walk) rather than whichever term happens to be
 * current at noon.
 */
type BrowseUnit = 'hour' | 'day' | 'month' | 'year';

const BROWSE_UNITS: { id: BrowseUnit; label: string; prompt: string }[] = [
    { id: 'hour', label: 'hour', prompt: 'the most remarkable ordinal in this hour' },
    { id: 'day', label: 'day', prompt: 'the most remarkable ordinal in this day' },
    { id: 'month', label: 'month', prompt: 'the most remarkable ordinal in this month' },
    { id: 'year', label: 'year', prompt: 'the most remarkable ordinal in this year' },
];

const BROWSE_STEPS = [-100, -10, -1, 1, 10, 100];

const browseUnit = ref<BrowseUnit>('day');
const browseText = ref(formatStamp(Date.now()));

const browseMs = computed(() => parseStamp(browseText.value));

/** The window the browser looks at: the whole hour / day / month / year around `ms`. */
function windowOf(ms: number, unit: BrowseUnit): [number, number] {
    const start = new Date(ms);
    if (unit === 'hour') {
        start.setMinutes(0, 0, 0);
        const end = new Date(start);
        end.setHours(end.getHours() + 1);
        return [start.getTime(), end.getTime()];
    }
    start.setHours(0, 0, 0, 0);
    if (unit !== 'day') start.setDate(1);
    if (unit === 'year') start.setMonth(0);
    const end = new Date(start);
    if (unit === 'day') end.setDate(end.getDate() + 1);
    else if (unit === 'month') end.setMonth(end.getMonth() + 1);
    else end.setFullYear(end.getFullYear() + 1);
    return [start.getTime(), end.getTime()];
}

function onBrowseInput(event: Event) {
    browseText.value = (event.target as HTMLInputElement).value;
}

/** Move the browsed date by `step` units (an hour, a day, a month or a year). */
function stepBrowse(step: number) {
    const ms = browseMs.value;
    if (ms === null) return;
    const d = new Date(ms);
    if (browseUnit.value === 'hour') {
        d.setHours(d.getHours() + step);
    } else if (browseUnit.value === 'day') {
        d.setDate(d.getDate() + step);
    } else if (browseUnit.value === 'month') {
        // Land on the first of the month first: stepping from the 31st would
        // otherwise skip a month whose length falls short.
        d.setDate(1);
        d.setMonth(d.getMonth() + step);
    } else {
        d.setDate(1);
        d.setMonth(0);
        d.setFullYear(d.getFullYear() + step);
    }
    browseText.value = formatStamp(d.getTime());
}

/**
 * Hold-to-repeat for the date steppers: one step on press, then a steady
 * stream after a short delay. Releasing, leaving the button or scrolling the
 * page stops it.
 */
let holdDelay: ReturnType<typeof setTimeout> | undefined;
let holdRepeat: ReturnType<typeof setInterval> | undefined;

function stopHold() {
    clearTimeout(holdDelay);
    clearInterval(holdRepeat);
    holdDelay = undefined;
    holdRepeat = undefined;
}

function startHold(step: number) {
    stopHold();
    stepBrowse(step);
    holdDelay = setTimeout(() => {
        holdRepeat = setInterval(() => stepBrowse(step), 60);
    }, 400);
}

onUnmounted(stopHold);

const browse = computed(() => {
    const ms = browseMs.value;
    if (ms === null) return { state: 'idle' as const, ordinal: '', atMs: 0 };
    const [from, to] = windowOf(ms, browseUnit.value);
    const end = to - START_MS;
    if (end <= 0) return { state: 'empty' as const, ordinal: '', atMs: 0 };
    const value = remarkableValue(Math.max(0, from - START_MS), end);
    if (value === null) return { state: 'empty' as const, ordinal: '', atMs: 0 };
    return { state: 'found' as const, ordinal: ordinalAtValue(value), atMs: timeAtValue(value) };
});

const browsePrompt = computed(
    () => t(BROWSE_UNITS.find((u) => u.id === browseUnit.value)!.prompt),
);

const browseTerm = computed(() =>
    browse.value.state === 'found'
        ? termHtml(browse.value.ordinal, modeAt(browse.value.atMs))
        : '',
);

const browseAt = computed(() =>
    browse.value.state === 'found'
        ? formatMoment(START_MS + browse.value.atMs, settings.lang.value)
        : '',
);

/**
 * Dropdowns are hand-built: a native `<select>` popup is drawn by the platform
 * and cannot be styled, so the list would not match the rest of the UI.
 * `openSelect` holds the id of the open dropdown (a panel id, or the constant
 * below for the settings modal), so only one can be open at a time.
 */
const SETTINGS_SELECT = 'settings';
const openSelect = ref<string | null>(null);

function toggleSelect(id: string) {
    openSelect.value = openSelect.value === id ? null : id;
}

function pickPanelMode(panel: { mode: DisplayMode }, mode: DisplayMode) {
    panel.mode = mode;
    openSelect.value = null;
}

function pickDefaultMode(mode: DisplayMode | 'auto') {
    settings.defaultMode.value = mode;
    openSelect.value = null;
}

/** Close the open dropdown when the click lands outside any `.select`. */
function closeOnOutside(e: PointerEvent) {
    if (!(e.target instanceof Element) || !e.target.closest('.select')) openSelect.value = null;
}

function closeOnEscape(e: KeyboardEvent) {
    if (e.key === 'Escape') openSelect.value = null;
}

onMounted(() => {
    window.addEventListener('pointerdown', closeOnOutside);
    window.addEventListener('keydown', closeOnEscape);
});
onUnmounted(() => {
    window.removeEventListener('pointerdown', closeOnOutside);
    window.removeEventListener('keydown', closeOnEscape);
});

/** Any box with a writable `height` (panels, the hero ordinal box). */
interface Resizable {
    height: number;
}

/** The hero ordinal box: wrap the `heroHeight` ref into the shape `startResize` wants. */
const heroBox: Resizable = {
    get height() {
        return settings.heroHeight.value;
    },
    set height(v: number) {
        settings.heroHeight.value = v;
    },
};

/** Drag the handle at the bottom of a box to resize it (mirrors `makeResizable`, `ui.js:36`). */
function startResize(box: Resizable, e: PointerEvent) {
    e.preventDefault();
    const startY = e.clientY;
    const startHeight = box.height;
    let frame = 0;

    const move = (ev: PointerEvent) => {
        if (frame) return; // throttle with rAF so we don't write reactive state every pixel
        frame = requestAnimationFrame(() => {
            box.height = Math.max(MIN_PANEL_HEIGHT, startHeight + ev.clientY - startY);
            frame = 0;
        });
    };
    const up = () => {
        if (frame) cancelAnimationFrame(frame);
        frame = 0;
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
    };

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
}

/** The narrowest a panel may be dragged: below this an ordinal has no room. */
const MIN_PANEL_WIDTH = 20;

/**
 * Drag the right edge of a panel to set its width.
 *
 * The value is stored as a percentage of the row, so the layout survives a
 * window resize. Panels wrap, so two at 50% sit side by side.
 */
function startResizeWidth(panel: { width: number }, e: PointerEvent) {
    e.preventDefault();
    const row = (e.currentTarget as HTMLElement).closest('.panels');
    const total = row?.getBoundingClientRect().width ?? 0;
    if (!total) return;

    const startX = e.clientX;
    const startWidth = panel.width;
    let frame = 0;

    const move = (ev: PointerEvent) => {
        if (frame) return;
        frame = requestAnimationFrame(() => {
            const delta = ((ev.clientX - startX) / total) * 100;
            panel.width = Math.min(100, Math.max(MIN_PANEL_WIDTH, Math.round(startWidth + delta)));
            frame = 0;
        });
    };
    const up = () => {
        if (frame) cancelAnimationFrame(frame);
        frame = 0;
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
    };

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
}
</script>

<template>
    <div class="app" :style="{ fontFamily: settings.fontFamily.value, fontSize: settings.fontSize.value + 'px' }">
        <header class="topbar">
            <div class="brand">
                <h1>BTBMS LNGI</h1>
                <span class="tag" :class="{ past: !clock.atLive.value }">{{
                    t(
                        clock.paused.value
                            ? 'paused'
                            : rewinding
                              ? 'reviewing'
                              : clock.aheadMs.value > 0
                                ? 'ahead'
                                : 'live',
                    )
                }}</span>
            </div>
            <div class="top-actions">
                <a v-if="isDev" class="ghost" href="/dev.html">{{ t('Milestones (dev)') }}</a>
                <button class="ghost" @click="settings.showSettings.value = true">{{ t('Settings') }}</button>
            </div>
        </header>

        <section class="hero">
            <div class="hero-label">
                <span>{{ t('Current ordinal') }}</span>
                <span class="hero-label-end">
                    <span>{{ heroModeLabel }}</span>
                    <button class="ghost" @click="copyOrdinal('hero')">
                        {{ copiedId === 'hero' ? t('Copied') : t('Copy') }}
                    </button>
                    <button
                        v-if="settings.heroScale.value !== 1"
                        class="ghost"
                        :title="t('Back to the original size')"
                        @click="settings.setHeroScale(1)"
                    >
                        1×
                    </button>
                </span>
            </div>
            <OrdinalBox
                class="hero-ordinal"
                :mode="heroMode"
                :plain="step.ordinal"
                :value="step.value"
                :cols="maxColumns"
                :started="started"
                :height="settings.heroHeight.value"
                :scale="settings.heroScale.value"
                :style-key="styleKey"
                @scale="settings.setHeroScale"
            />
            <div
                class="resize-handle"
                :title="t('Drag to resize')"
                @pointerdown="startResize(heroBox, $event)"
            />

            <div class="progress">
                <div class="bar"><div class="fill" :style="{ width: main.percent * 100 + '%' }" /></div>
                <div class="caption">
                    <span><b>{{ (caption.percent * 100).toFixed(caption.digits) }}%</b> {{ t(caption.label) }}</span>
                    <button
                        class="caption-toggle"
                        :title="t('Switch between next ordinal, next milestone and elapsed time')"
                        @click="cycleCaption"
                    >
                        {{ caption.time }}
                    </button>
                </div>
            </div>

            <div v-if="levelBars.length > 1" class="level-bars">
                <div class="level-bars-head">
                    <button
                        class="fold"
                        :title="t(settings.collapsedCards.value.includes('levelBars') ? 'Expand' : 'Collapse')"
                        @click="settings.toggleCard('levelBars')"
                    >
                        {{ settings.collapsedCards.value.includes('levelBars') ? '▶' : '▼' }}
                    </button>
                    <span>{{ t('Level bars') }}</span>
                    <div
                        v-if="!settings.collapsedCards.value.includes('levelBars')"
                        class="level-bar-pager"
                    >
                        <button
                            :title="t('Previous page')"
                            :disabled="levelBarPage === 0"
                            @click="levelBarPage -= 1"
                        >
                            ‹
                        </button>
                        <span>{{ levelBarPageLabel }}</span>
                        <button
                            :title="t('Next page')"
                            @click="levelBarPage += 1"
                        >
                            ›
                        </button>
                    </div>
                </div>
                <template v-if="!settings.collapsedCards.value.includes('levelBars')">
                    <div class="level-bar-rows">
                        <div
                            v-for="(row, i) in visibleLevelBars"
                            :key="row.key"
                            class="level-bar-row"
                            :style="{ '--level-bar-fill': row.percent * 100 + '%', '--level-bar-hue': 200 + (levelBarPage * LEVEL_BAR_PAGE + i) * 7 }"
                        >
                            <div class="level-bar-fill" />
                            <HtmlBlock class="level-bar-term" :html="levelBarLabel(row.key)" />
                            <span class="level-bar-meta">
                                {{ (row.percent * 100).toFixed(2) }}% · {{ row.left }}
                            </span>
                        </div>
                    </div>
                </template>
            </div>

        </section>

        <!-- Always there: the time can be set from any moment, and hiding the card
             would also hide the only way back to live. -->
        <section
            class="rewind-card"
            :class="{ collapsed: settings.collapsedCards.value.includes('rewind') }"
        >
            <div class="section-head">
                <h2>
                    <button
                        class="fold"
                        :title="t(settings.collapsedCards.value.includes('rewind') ? 'Expand' : 'Collapse')"
                        @click="settings.toggleCard('rewind')"
                    >
                        {{ settings.collapsedCards.value.includes('rewind') ? '▶' : '▼' }}
                    </button>
                    {{ t('Set time') }}
                </h2>
                <span class="rewind-value">{{ rewindText }}</span>
            </div>
            <template v-if="!settings.collapsedCards.value.includes('rewind')">
            <div class="rewind-side">
                <span>{{ t('mode') }}</span>
                <button
                    class="ghost chip"
                    :class="{ on: clock.liveMode.value }"
                    :title="t('Follow the real clock. Your set time is kept and keeps running.')"
                    @click="clock.setLiveMode(true)"
                >
                    {{ t('live') }}
                </button>
                <button
                    class="ghost chip"
                    :class="{ on: !clock.liveMode.value }"
                    :title="t('Show the time you set')"
                    @click="clock.setLiveMode(false)"
                >
                    {{ t('set time') }}
                </button>
                <span v-if="heldText" class="rewind-held">{{ heldText }}</span>
            </div>
            <div class="rewind-jump">
                <input
                    type="text"
                    class="jump-field"
                    spellcheck="false"
                    autocomplete="off"
                    placeholder="YYYY-MM-DD HH:mm:ss"
                    :value="jumpValue"
                    @focus="onJumpFocus"
                    @input="onJumpInput"
                    @change="onJumpCommit"
                    @blur="onJumpCommit"
                />
                <span>{{ t('set a moment, past or future') }}</span>
            </div>
            <div class="rewind-levels">
                <button
                    v-for="unit in REWIND_UNITS"
                    :key="unit.id"
                    class="ghost chip"
                    :class="{ on: isUnitActive(unit.id) }"
                    @click="toggleUnit(unit.id)"
                >
                    {{ t(unit.label) }}
                </button>
                <button class="ghost" :disabled="clock.atLive.value" @click="clock.goLive()">
                    {{ t('Reset time') }}
                </button>
            </div>
            <div class="rewind-side">
                <span>{{ t('distance from now, into the') }}</span>
                <button
                    class="ghost chip"
                    :class="{ on: !reelFuture }"
                    @click="setReelSide(false)"
                >
                    {{ t('past') }}
                </button>
                <button
                    class="ghost chip"
                    :class="{ on: reelFuture }"
                    @click="setReelSide(true)"
                >
                    {{ t('future') }}
                </button>
            </div>
            <div class="rewind-reels">
                <label v-for="(unit, index) in activeUnits" :key="unit.id" class="reel">
                    <span class="reel-label">{{ t(unit.label) }}</span>
                    <input
                        type="range"
                        min="0"
                        :max="maxFor(index)"
                        :value="rewindDigits[unit.id]"
                        :style="fillStyle(index)"
                        @input="onReel(index, $event)"
                    />
                    <span class="reel-value">{{ reelText(rewindDigits[unit.id]) }}</span>
                </label>
            </div>
            <div class="rewind-row">
                <span>{{ t('Each slider is one digit; pick the granularities you want above.') }}</span>
            </div>
            <div class="rewind-speed" :title="t('0× freezes time; negative runs it backwards')">
                <button
                    class="ghost pause"
                    :class="{ on: clock.paused.value }"
                    :aria-pressed="clock.paused.value"
                    :title="t(clock.paused.value ? 'Resume at the speed shown' : 'Stop the clock; the speed is kept')"
                    @click="clock.paused.value = !clock.paused.value"
                >
                    <span class="pause-icon" :class="{ play: clock.paused.value }" aria-hidden="true" />
                    {{ t(clock.paused.value ? 'Resume' : 'Pause') }}
                </button>
                <span>{{ t('speed') }}</span>
                <input
                    type="range"
                    :min="-SPEED_RANGE"
                    :max="SPEED_RANGE"
                    step="0.05"
                    :value="speedExp"
                    @input="setSpeedExp"
                />
                <input
                    :value="speedField"
                    class="speed-input"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    spellcheck="false"
                    :title="t('Type a speed, e.g. 2.5 or -3')"
                    @input="editSpeed"
                    @focus="beginSpeedEdit"
                    @blur="endSpeedEdit"
                    @keydown.enter="($event.target as HTMLInputElement).blur()"
                />
            </div>

            <div v-if="isDev" class="rewind-dev">
                <span class="rewind-dev-tag">{{ t('dev') }}</span>
                <label>
                    {{ t('offset (s)') }}
                    <input
                        type="number"
                        step="1"
                        :value="clock.timeOffsetMs.value / 1000"
                        @input="clock.timeOffsetMs.value = Number(($event.target as HTMLInputElement).value) * 1000"
                    />
                </label>
                <button class="ghost" @click="clock.reset()">{{ t('Reset clock') }}</button>
            </div>
            </template>
        </section>

        <section
            v-if="milestones.length"
            class="milestone-card"
            :class="{ collapsed: settings.collapsedCards.value.includes('milestones') }"
        >
            <div class="section-head">
                <h2>
                    <button
                        class="fold"
                        :title="t(settings.collapsedCards.value.includes('milestones') ? 'Expand' : 'Collapse')"
                        @click="settings.toggleCard('milestones')"
                    >
                        {{ settings.collapsedCards.value.includes('milestones') ? '▶' : '▼' }}
                    </button>
                    {{ t('Milestones') }}
                </h2>
                <span class="rewind-value">{{ reachedCount }} / {{ milestones.length }}</span>
            </div>
            <template v-if="!settings.collapsedCards.value.includes('milestones')">
            <div v-if="shown" class="milestone-next">
                <HtmlBlock class="milestone-term" :html="shownTerm" />
                <div class="milestone-side">
                    <span v-if="shown.title" class="milestone-title">{{ shown.title }}</span>
                    <span
                        class="milestone-when"
                        :class="{ relative: shown && isRelative(shown.atMs) }"
                    >{{ shownDate }}</span>
                    <button
                        v-if="focused !== null"
                        class="ghost milestone-live"
                        :title="t('Back to where the walk is')"
                        @click="goLive"
                    >
                        {{ t('live') }}
                    </button>
                </div>
            </div>
            <div v-if="focused !== null && canJump(shown.atMs)" class="milestone-actions">
                <button class="ghost" @click="jumpTo(shown.atMs)">
                    {{ t('jump to 10 real seconds before this landmark') }}
                </button>
            </div>
            <HtmlBlock v-if="shownDesc" class="milestone-desc" :html="shownDesc" />
            <div v-if="shownReadings.length" class="milestone-translations">
                <span
                    v-for="reading in shownReadings"
                    :key="reading.label"
                    class="milestone-translation"
                >
                    <span class="milestone-notation">{{ reading.label }}</span>
                    <HtmlBlock :html="readingHtml(reading)" />
                </span>
            </div>
            <div class="bar"><div class="fill" :style="{ width: shownProgress * 100 + '%' }" /></div>
            <div class="milestone-foot">
                <template v-if="focused === null && !nextMilestone">
                    <span>{{ t('Every landmark reached. The sequence keeps going.') }}</span>
                </template>
                <template v-else-if="shown && !reachable(shown.atMs)">
                    <span>{{ t('unreachable — the walk never gets there') }}</span>
                </template>
                <template v-else-if="shown">
                    <span>{{ awayText }}</span>
                    <span>{{ (shownProgress * 100).toFixed(2) }}% {{ t('of this stretch') }}</span>
                </template>
            </div>

            <nav class="views">
                <button
                    v-for="tab in VIEWS"
                    :key="tab.id"
                    class="view-tab"
                    :class="{ on: settings.view.value === tab.id }"
                    @click="settings.view.value = tab.id"
                >
                    {{ t(tab.label) }}
                </button>
            </nav>

            <div v-if="settings.view.value === 'progress'" class="mbar-list">
                <div
                    v-for="row in barRows"
                    :key="row.key"
                    class="mbar"
                    :style="{ '--hue': row.hue }"
                >
                    <span class="mbar-fill" :style="{ width: row.pct * 100 + '%' }" />
                    <HtmlBlock class="mbar-term" :html="row.term" />
                    <span class="mbar-meta">{{ Math.round(row.pct * 100) }}% · {{ row.left }}</span>
                </div>
            </div>

            <ol v-else ref="listEl" class="milestone-list">
                <li
                    v-for="(m, index) in milestones"
                    :key="m.ordinal"
                    class="milestone-row"
                    :class="{
                        reached: reached(m),
                        next: m === nextMilestone,
                        'live-next': m === liveNext,
                        focused: focused === index,
                    }"
                    :title="t(focused === index ? 'Click to follow the walk again' : 'Click to look at this landmark')"
                    @click="focusRow(index)"
                >
                    <span class="milestone-index">{{ index + 1 }}</span>
                    <span class="milestone-row-term">
                        <HtmlBlock :html="milestoneTerms[index]" />
                        <span v-if="m.title" class="milestone-row-title">{{ m.title }}</span>
                    </span>
                    <span v-if="m.readings.length" class="milestone-row-readings">
                        <span
                            v-for="reading in m.readings"
                            :key="reading.label"
                            class="milestone-reading"
                        >
                            <span class="milestone-notation">{{ reading.label }}</span>
                            <HtmlBlock :html="readingHtml(reading)" />
                        </span>
                    </span>
                    <span
                        class="milestone-row-date"
                        :class="{ relative: isRelative(m.atMs) }"
                        >{{ milestoneDates[index] }}</span
                    >
                    <span class="milestone-row-mark">{{ reached(m) ? '✓' : '' }}</span>
                </li>
            </ol>
            </template>
        </section>

        <section
            class="search-card"
            :class="{ collapsed: settings.collapsedCards.value.includes('search') }"
        >
            <div class="section-head">
                <h2>
                    <button
                        class="fold"
                        :title="t(settings.collapsedCards.value.includes('search') ? 'Expand' : 'Collapse')"
                        @click="settings.toggleCard('search')"
                    >
                        {{ settings.collapsedCards.value.includes('search') ? '▶' : '▼' }}
                    </button>
                    {{ t('Search') }}
                </h2>
            </div>
            <template v-if="!settings.collapsedCards.value.includes('search')">
                <div class="search-block">
                    <div class="search-row">
                        <input
                            class="search-field"
                            type="text"
                            spellcheck="false"
                            autocomplete="off"
                            :placeholder="t('e.g. (0)(1)(1)')"
                            :value="searchText"
                            @input="onSearchInput"
                        />
                        <div class="search-units">
                            <button
                                class="ghost chip"
                                :class="{ on: settings.searchLayer.value }"
                                :title="t('read each entry as its column\'s level')"
                                @click="settings.searchLayer.value = true"
                            >
                                {{ t('Marked level') }}
                            </button>
                            <button
                                class="ghost chip"
                                :class="{ on: !settings.searchLayer.value }"
                                :title="t('read each entry as its parent column')"
                                @click="settings.searchLayer.value = false"
                            >
                                {{ t('Marked parent') }}
                            </button>
                        </div>
                        <span class="search-label">{{ t('when is this ordinal reached?') }}</span>
                    </div>
                    <div class="search-result">
                        <span v-if="search.state === 'idle'">
                            {{ t('Type an ordinal to find its moment.') }}
                        </span>
                        <span v-else-if="search.state === 'missing'">
                            {{ t('not a standard ordinal — the walk never reaches it') }}
                        </span>
                        <template v-else>
                            <span class="search-when">{{ searchAt }}</span>
                            <span>{{ searchAway }}</span>
                            <button
                                v-if="canJump(search.atMs)"
                                class="ghost"
                                @click="jumpTo(search.atMs)"
                            >
                                {{ t('jump to 10 real seconds before this landmark') }}
                            </button>
                        </template>
                    </div>
                </div>

                <div class="search-block">
                    <div class="search-row">
                        <input
                            class="search-field"
                            type="text"
                            spellcheck="false"
                            autocomplete="off"
                            placeholder="YYYY-MM-DD HH:MM"
                            :value="browseText"
                            @input="onBrowseInput"
                        />
                        <div class="search-units">
                            <button
                                v-for="u in BROWSE_UNITS"
                                :key="u.id"
                                class="ghost chip"
                                :class="{ on: browseUnit === u.id }"
                                @click="browseUnit = u.id"
                            >
                                {{ t(u.label) }}
                            </button>
                        </div>
                    </div>
                    <div class="search-steps">
                        <button
                            v-for="s in BROWSE_STEPS"
                            :key="s"
                            class="ghost chip"
                            @pointerdown.prevent="startHold(s)"
                            @pointerup="stopHold"
                            @pointerleave="stopHold"
                            @pointercancel="stopHold"
                            @keydown.enter="stepBrowse(s)"
                        >
                            {{ s > 0 ? '+' + s : s }}
                        </button>
                    </div>
                    <div class="search-result">
                        <span v-if="browse.state === 'idle'">
                            {{ t('Type a date to look around it.') }}
                        </span>
                        <span v-else-if="browse.state === 'empty'">
                            {{ t('no ordinal in this window') }}
                        </span>
                        <template v-else>
                            <span>{{ browsePrompt }}</span>
                            <span class="search-when" v-html="browseTerm" />
                            <span>{{ browseAt }}</span>
                        </template>
                    </div>
                </div>
            </template>
        </section>

        <section class="stats">
            <div v-if="isDev" class="stat">
                <div class="label">{{ t('Value') }}</div>
                <div class="value">{{ step.value.toFixed(6) }}</div>
            </div>
            <div class="stat">
                <div class="label">{{ t('Running at') }}</div>
                <div class="value">{{ clock.tps.value.toFixed(1) }} tps</div>
            </div>
        </section>

        <section>
            <div class="section-head">
                <h2>{{ t('Panels') }}</h2>
                <button class="ghost" @click="settings.addPanel(heroMode)">{{ t('+ Add panel') }}</button>
            </div>
            <div class="panels">
                <div
                    v-for="panel in settings.panels.value"
                    :key="panel.id"
                    class="panel"
                    :style="{
                        flexBasis: `calc(${panel.width}% - ${((100 - panel.width) / 100) * 12}px)`,
                        '--hue': panel.hue,
                    }"
                >
                    <div class="panel-head">
                        <button
                            class="fold"
                            :title="t(panel.collapsed ? 'Expand' : 'Collapse')"
                            @click="settings.togglePanel(panel.id)"
                        >
                            {{ panel.collapsed ? '▶' : '▼' }}
                        </button>
                        <div class="select">
                            <button
                                type="button"
                                class="select-trigger"
                                :aria-expanded="openSelect === panel.id"
                                @click="toggleSelect(panel.id)"
                            >
                                <span class="select-value">{{ modeLabel(panel.mode) }}</span>
                            </button>
                            <ul v-if="openSelect === panel.id" class="select-menu">
                                <li v-for="m in DISPLAY_MODES" :key="m.id">
                                    <button
                                        type="button"
                                        class="select-option"
                                        :class="{ selected: m.id === panel.mode }"
                                        @click="pickPanelMode(panel, m.id)"
                                    >
                                        {{ modeLabel(m.id) }}
                                    </button>
                                </li>
                            </ul>
                        </div>
                        <button class="ghost" @click="copyOrdinal(panel.id)">
                            {{ copiedId === panel.id ? t('Copied') : t('Copy') }}
                        </button>
                        <button
                            v-if="panel.scale !== 1"
                            class="ghost"
                            :title="t('Back to the original size')"
                            @click="settings.setPanelScale(panel.id, 1)"
                        >
                            1×
                        </button>
                        <button class="ghost" @click="settings.removePanel(panel.id)">{{ t('Remove') }}</button>
                    </div>
                    <OrdinalBox
                        v-if="!panel.collapsed"
                        class="panel-body"
                        :mode="panel.mode"
                        :plain="step.ordinal"
                        :value="step.value"
                        :cols="maxColumns"
                        :started="started"
                        :height="panel.height"
                        :scale="panel.scale"
                        :style-key="styleKey"
                        @scale="settings.setPanelScale(panel.id, $event)"
                    />
                    <div
                        v-if="!panel.collapsed"
                        class="resize-handle"
                        :title="t('Drag to resize')"
                        @pointerdown="startResize(panel, $event)"
                    />
                    <div
                        class="panel-width"
                        :title="t('Drag to resize')"
                        @pointerdown="startResizeWidth(panel, $event)"
                    />
                </div>
            </div>
        </section>

        <footer class="credits">
            <h2>{{ t('Credits') }}</h2>
            <div class="credit-groups">
                <section class="credit-group">
                    <h3>{{ t('The coders') }}</h3>
                    <ul>
                        <li>
                            <b>0i00000000a7</b>
                        </li>
                    </ul>
                </section>
                <section class="credit-group">
                    <h3>{{ t('The notation') }}</h3>
                    <ul>
                        <li>
                            <b>Bubby3</b>
                            <span>{{ t('the idea') }}</span>
                        </li>
                        <li>
                            <b>Smilelee-lyx</b>
                            <span>{{ t('the definition and the expander') }}</span>
                        </li>
                    </ul>
                </section>
                <section class="credit-group">
                    <h3>{{ t('The inspiration') }}</h3>
                    <ul>
                        <li>
                            <b>Termiunsfinity</b>
                            <span>
                                <a
                                    href="https://mrredsharkfan.github.io/w-Y-global-lngi/main.html"
                                    target="_blank"
                                    rel="noreferrer noopener"
                                    >ω-Y LNGI</a
                                >
                            </span>
                        </li>
                    </ul>
                </section>
            </div>
        </footer>

        <div v-if="settings.showSettings.value" class="modal-backdrop" @click.self="settings.showSettings.value = false">
            <div class="modal">
                <h3>{{ t('Settings') }}</h3>
                <label>
                    {{ t('Font family') }}
                    <input v-model="settings.fontFamily.value" />
                </label>
                <label>
                    {{ t('Font size') }}
                    <input type="number" min="8" max="48" v-model.number="settings.fontSize.value" />
                </label>
                <label>
                    {{ t('Language') }}
                    <div class="lang-row">
                        <button
                            type="button"
                            class="ghost chip"
                            :class="{ on: settings.lang.value === 'en' }"
                            @click="settings.lang.value = 'en'"
                        >
                            English
                        </button>
                        <button
                            type="button"
                            class="ghost chip"
                            :class="{ on: settings.lang.value === 'zh' }"
                            @click="settings.lang.value = 'zh'"
                        >
                            中文
                        </button>
                    </div>
                </label>
                <label>
                    {{ t('Default display mode') }}
                    <div class="select">
                        <button
                            type="button"
                            class="select-trigger"
                            :aria-expanded="openSelect === SETTINGS_SELECT"
                            @click="toggleSelect(SETTINGS_SELECT)"
                        >
                            <span class="select-value">{{ modeLabel(settings.defaultMode.value) }}</span>
                        </button>
                        <ul v-if="openSelect === SETTINGS_SELECT" class="select-menu">
                            <li>
                                <button
                                    type="button"
                                    class="select-option"
                                    :class="{ selected: settings.defaultMode.value === 'auto' }"
                                    @click="pickDefaultMode('auto')"
                                >
                                    {{ t('Auto') }}
                                </button>
                            </li>
                            <li v-for="m in DISPLAY_MODES" :key="m.id">
                                <button
                                    type="button"
                                    class="select-option"
                                    :class="{ selected: m.id === settings.defaultMode.value }"
                                    @click="pickDefaultMode(m.id)"
                                >
                                    {{ modeLabel(m.id) }}
                                </button>
                            </li>
                        </ul>
                    </div>
                </label>

                <label>
                    {{ t('Columns shown (0 = no limit)') }}
                    <input type="number" min="0" step="1" v-model.number="settings.maxColumns.value" />
                </label>
                <p class="hint">
                    {{ t('Extra columns are replaced by an ellipsis. Rendering cost grows with the column count, so a cap keeps the frame rate steady.') }}
                </p>


                <button class="primary" @click="settings.showSettings.value = false">{{ t('Close') }}</button>
            </div>
        </div>
    </div>
</template>
